//! COM callback objects.
//!
//! Windows invokes these on its own threads. They never touch engine state;
//! each one only forwards a message to the engine thread, which is the single
//! place where state is read or changed.

#![allow(non_snake_case)]

use std::sync::mpsc::Sender;

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Devices::FunctionDiscovery::{PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, AudioSessionDisconnectReason, AudioSessionState, DEVICE_STATE,
    DEVICE_STATE_ACTIVE, EDataFlow, ERole, IAudioSessionControl, IAudioSessionEvents, IAudioSessionEvents_Impl,
    IAudioSessionNotification, IAudioSessionNotification_Impl, IMMNotificationClient, IMMNotificationClient_Impl,
    eCommunications, eMultimedia,
};
use windows::core::{AgileReference, BOOL, GUID, PCWSTR, Ref, Result, implement};

use crate::com::copy_pcwstr;
use crate::engine::Msg;

/// Identifies volume changes made by one engine. Windows hands the GUID passed
/// to a `Set*` call back in the resulting notification.
#[derive(Clone, Copy)]
pub(crate) struct EventContext(GUID);

impl EventContext {
    pub(crate) fn new() -> Result<Self> {
        GUID::new().map(Self)
    }

    pub(crate) fn guid(&self) -> &GUID {
        &self.0
    }

    /// Whether a notification with this context echoes one of our own changes.
    /// Callers that pass no context yield `None` or an all-zero GUID.
    pub(crate) fn is_own(&self, notified: Option<GUID>) -> bool {
        notified == Some(self.0)
    }
}

/// Device topology changes: endpoints appearing, disappearing, default changing.
#[implement(IMMNotificationClient)]
pub(crate) struct DeviceNotifier {
    pub(crate) tx: Sender<Msg>,
}

impl IMMNotificationClient_Impl for DeviceNotifier_Impl {
    fn OnDeviceStateChanged(&self, device_id: &PCWSTR, new_state: DEVICE_STATE) -> Result<()> {
        if let Some(id) = unsafe { copy_pcwstr(device_id) } {
            let msg = if new_state == DEVICE_STATE_ACTIVE { Msg::DeviceAdded(id) } else { Msg::DeviceRemoved(id) };
            let _ = self.tx.send(msg);
        }
        Ok(())
    }

    fn OnDeviceAdded(&self, device_id: &PCWSTR) -> Result<()> {
        if let Some(id) = unsafe { copy_pcwstr(device_id) } {
            let _ = self.tx.send(Msg::DeviceAdded(id));
        }
        Ok(())
    }

    fn OnDeviceRemoved(&self, device_id: &PCWSTR) -> Result<()> {
        if let Some(id) = unsafe { copy_pcwstr(device_id) } {
            let _ = self.tx.send(Msg::DeviceRemoved(id));
        }
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, role: ERole, _device_id: &PCWSTR) -> Result<()> {
        // Windows reports each role separately; the snapshot does not include the
        // console role.
        if role == eMultimedia || role == eCommunications {
            let _ = self.tx.send(Msg::DefaultDeviceChanged);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, device_id: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        // The friendly name is composed from the description, which is the part
        // the user edits in the sound settings.
        if (*key == PKEY_Device_FriendlyName || *key == PKEY_Device_DeviceDesc)
            && let Some(id) = unsafe { copy_pcwstr(device_id) }
        {
            let _ = self.tx.send(Msg::DeviceRenamed(id));
        }
        Ok(())
    }
}

/// Master volume / mute changes of one endpoint.
#[implement(IAudioEndpointVolumeCallback)]
pub(crate) struct EndpointVolumeNotifier {
    pub(crate) tx: Sender<Msg>,
    pub(crate) device_id: String,
}

impl IAudioEndpointVolumeCallback_Impl for EndpointVolumeNotifier_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(data) = unsafe { data.as_ref() } {
            let _ = self.tx.send(Msg::DeviceVolumeChanged {
                device_id: self.device_id.clone(),
                context: Some(data.guidEventContext),
            });
        }
        Ok(())
    }
}

/// A new audio session was created on one endpoint.
#[implement(IAudioSessionNotification)]
pub(crate) struct SessionCreatedNotifier {
    pub(crate) tx: Sender<Msg>,
    pub(crate) device_id: String,
}

impl IAudioSessionNotification_Impl for SessionCreatedNotifier_Impl {
    fn OnSessionCreated(&self, new_session: Ref<IAudioSessionControl>) -> Result<()> {
        // The session pointer is only valid during this call; an agile reference
        // lets the engine thread pick it up safely.
        let session = AgileReference::new(new_session.ok()?)?;
        let _ = self.tx.send(Msg::SessionCreated { device_id: self.device_id.clone(), session });
        Ok(())
    }
}

/// Changes of a single audio session.
#[implement(IAudioSessionEvents)]
pub(crate) struct SessionNotifier {
    pub(crate) tx: Sender<Msg>,
    pub(crate) device_id: String,
    pub(crate) token: u64,
}

impl SessionNotifier_Impl {
    fn send(&self, change: SessionChange) {
        let _ = self.tx.send(Msg::SessionChanged {
            device_id: self.device_id.clone(),
            token: self.token,
            change,
        });
    }
}

pub(crate) enum SessionChange {
    /// Volume or mute changed; carries the context of whoever changed it.
    Volume(Option<GUID>),
    State(AudioSessionState),
    DisplayName(String),
    Disconnected,
}

impl IAudioSessionEvents_Impl for SessionNotifier_Impl {
    fn OnDisplayNameChanged(&self, new_display_name: &PCWSTR, _context: *const GUID) -> Result<()> {
        if let Some(name) = unsafe { copy_pcwstr(new_display_name) } {
            self.send(SessionChange::DisplayName(name));
        }
        Ok(())
    }

    fn OnIconPathChanged(&self, _new_icon_path: &PCWSTR, _context: *const GUID) -> Result<()> {
        Ok(())
    }

    fn OnSimpleVolumeChanged(&self, _new_volume: f32, _new_mute: BOOL, context: *const GUID) -> Result<()> {
        // Null when the caller supplied no context.
        self.send(SessionChange::Volume(unsafe { context.as_ref() }.copied()));
        Ok(())
    }

    fn OnChannelVolumeChanged(
        &self,
        _channel_count: u32,
        _new_channel_volumes: *const f32,
        _changed_channel: u32,
        _context: *const GUID,
    ) -> Result<()> {
        Ok(())
    }

    fn OnGroupingParamChanged(&self, _new_grouping_param: *const GUID, _context: *const GUID) -> Result<()> {
        Ok(())
    }

    fn OnStateChanged(&self, new_state: AudioSessionState) -> Result<()> {
        self.send(SessionChange::State(new_state));
        Ok(())
    }

    fn OnSessionDisconnected(&self, _reason: AudioSessionDisconnectReason) -> Result<()> {
        self.send(SessionChange::Disconnected);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_engines_own_context_is_an_echo() {
        let own = EventContext::new().unwrap();
        let other = EventContext::new().unwrap();
        assert!(own.is_own(Some(*own.guid())));
        assert!(!own.is_own(Some(*other.guid())));
        assert!(!own.is_own(Some(GUID::zeroed())));
        assert!(!own.is_own(None));
    }
}
