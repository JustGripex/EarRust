//! Plain data types the engine hands out. None of them holds a COM object, so
//! they can move freely between threads.

use std::path::PathBuf;

use windows::Win32::Media::Audio::{
    DigitalAudioDisplayDevice, EndpointFormFactor, Handset, Headphones, Headset, LineLevel, Microphone,
    RemoteNetworkDevice, SPDIF, Speakers, UnknownDigitalPassthrough,
};

/// The direction audio takes through a device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Flow {
    /// Playback: speakers, headphones, monitors.
    #[default]
    Output,
    /// Recording: microphones, line inputs.
    Input,
}

/// A point-in-time view of every active device and the apps on it. In both
/// lists the default device comes first and the rest are sorted by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// Playback devices.
    pub devices: Vec<DeviceInfo>,
    /// Recording devices.
    pub inputs: Vec<DeviceInfo>,
}

impl Snapshot {
    /// The default playback device.
    pub fn default_device(&self) -> Option<&DeviceInfo> {
        self.devices.iter().find(|d| d.is_default)
    }

    /// The default recording device.
    pub fn default_input(&self) -> Option<&DeviceInfo> {
        self.inputs.iter().find(|d| d.is_default)
    }

    /// Finds a playback or recording device; ids are unique across both.
    pub fn device(&self, id: &str) -> Option<&DeviceInfo> {
        self.devices.iter().chain(&self.inputs).find(|d| d.id == id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    /// Windows endpoint id (`{0.0.0.00000000}.{guid}`).
    pub id: String,
    pub name: String,
    /// Linear scalar master volume: 0.0–1.0, or up to
    /// [`MAX_BOOST`](crate::volume::MAX_BOOST) on a playback device while
    /// [boost](crate::AudioEngine::set_boost) is on. Above 1.0 the endpoint
    /// is at 1.0 and the rest is added to its apps by a booster.
    pub volume: f32,
    pub muted: bool,
    pub flow: Flow,
    /// Default for ordinary audio (the multimedia role) among devices of its flow.
    pub is_default: bool,
    /// Default for calls (the communications role) among devices of its flow.
    pub is_default_communications: bool,
    pub form_factor: FormFactor,
    /// Apps playing on an output, or recording from an input, except for the
    /// process that hosts the engine.
    pub apps: Vec<AppInfo>,
}

/// The kind of hardware behind a device, as its driver reports it. Virtual
/// devices report whatever their driver chose, usually `Speakers`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormFactor {
    #[default]
    Unknown,
    Speakers,
    Headphones,
    Headset,
    Handset,
    /// A display reached over HDMI or DisplayPort.
    Monitor,
    LineLevel,
    /// S/PDIF or another digital passthrough connector.
    Spdif,
    Microphone,
    Other,
}

impl FormFactor {
    #[allow(non_upper_case_globals)]
    pub(crate) fn from_endpoint(value: EndpointFormFactor) -> Self {
        match value {
            Speakers => Self::Speakers,
            Headphones => Self::Headphones,
            Headset => Self::Headset,
            Handset => Self::Handset,
            DigitalAudioDisplayDevice => Self::Monitor,
            LineLevel => Self::LineLevel,
            SPDIF | UnknownDigitalPassthrough => Self::Spdif,
            Microphone => Self::Microphone,
            RemoteNetworkDevice => Self::Other,
            _ => Self::Unknown,
        }
    }
}

/// An app playing or recording audio on a device. Multiple audio sessions of the same app
/// (e.g. browser tabs) are merged into one entry.
#[derive(Clone, Debug, PartialEq)]
pub struct AppInfo {
    /// Grouping key, stable within a device; commands address apps by it.
    pub key: String,
    pub display_name: String,
    pub exe_path: Option<PathBuf>,
    pub pids: Vec<u32>,
    /// Linear scalar volume of the loudest session, 0.0–1.0. On a playback
    /// device it can be up to [`MAX_BOOST`](crate::volume::MAX_BOOST) while
    /// [boost](crate::AudioEngine::set_boost) is on: then the loudest session
    /// counts as 1.0 and a booster adds the rest.
    pub volume: f32,
    /// `true` only when every session of the app is muted.
    pub muted: bool,
    /// `Active` when at least one session is.
    pub state: SessionState,
    /// Set for the Windows system sounds entry, whose `display_name` may be the
    /// English "System Sounds" when Windows supplies none; localize by this flag.
    pub is_system_sounds: bool,
    pub session_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    /// Audio is streaming right now.
    Active,
    /// The session is open but silent.
    Inactive,
}

/// Changes the engine reports to the UI. Call `snapshot()` for the details.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioEvent {
    /// A device was added, removed or renamed, or another device became the
    /// default for communications.
    DevicesChanged,
    /// The default device of a flow (multimedia role) is now a different one.
    DefaultDeviceChanged { flow: Flow, device_id: Option<String> },
    /// `volume` is what [`DeviceInfo::volume`] is now, so it can be above 1.0.
    DeviceVolumeChanged { device_id: String, volume: f32, muted: bool },
    /// The app list of a device, or the level/state of one of its apps, changed.
    AppsChanged { device_id: String },
}

/// Current peak values (left, right) of a device and its apps, 0.0–1.0.
#[derive(Clone, Debug, PartialEq)]
pub struct DevicePeak {
    pub device_id: String,
    pub left: f32,
    pub right: f32,
    pub apps: Vec<AppPeak>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppPeak {
    pub key: String,
    pub left: f32,
    pub right: f32,
}

#[cfg(test)]
mod tests {
    use windows::Win32::Media::Audio::UnknownFormFactor;

    use super::*;

    #[test]
    fn form_factors_map_to_their_counterparts() {
        let cases = [
            (RemoteNetworkDevice, FormFactor::Other),
            (Speakers, FormFactor::Speakers),
            (LineLevel, FormFactor::LineLevel),
            (Headphones, FormFactor::Headphones),
            (Microphone, FormFactor::Microphone),
            (Headset, FormFactor::Headset),
            (Handset, FormFactor::Handset),
            (UnknownDigitalPassthrough, FormFactor::Spdif),
            (SPDIF, FormFactor::Spdif),
            (DigitalAudioDisplayDevice, FormFactor::Monitor),
            (UnknownFormFactor, FormFactor::Unknown),
        ];
        for (raw, expected) in cases {
            assert_eq!(FormFactor::from_endpoint(raw), expected, "{raw:?}");
        }
    }

    #[test]
    fn unrecognized_form_factors_are_unknown() {
        assert_eq!(FormFactor::from_endpoint(EndpointFormFactor(-1)), FormFactor::Unknown);
        assert_eq!(FormFactor::from_endpoint(EndpointFormFactor(99)), FormFactor::Unknown);
    }

    fn device(id: &str, flow: Flow, is_default: bool) -> DeviceInfo {
        DeviceInfo {
            id: id.into(),
            name: id.into(),
            volume: 1.0,
            muted: false,
            flow,
            is_default,
            is_default_communications: false,
            form_factor: FormFactor::Unknown,
            apps: Vec::new(),
        }
    }

    #[test]
    fn snapshot_lookups_keep_the_flows_apart() {
        let snapshot = Snapshot {
            devices: vec![device("out", Flow::Output, true)],
            inputs: vec![device("mic", Flow::Input, false), device("line", Flow::Input, true)],
        };
        assert_eq!(snapshot.default_device().map(|d| d.id.as_str()), Some("out"));
        assert_eq!(snapshot.default_input().map(|d| d.id.as_str()), Some("line"));
        assert_eq!(snapshot.device("mic").map(|d| d.flow), Some(Flow::Input));
        assert_eq!(snapshot.device("out").map(|d| d.flow), Some(Flow::Output));
        assert!(snapshot.device("nope").is_none());

        let inputs_only = Snapshot { devices: Vec::new(), ..snapshot };
        assert!(inputs_only.default_device().is_none());
    }
}
