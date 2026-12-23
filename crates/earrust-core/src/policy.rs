//! Undocumented Windows audio policy interfaces.
//!
//! Windows exposes no public API for changing the default device or for routing
//! a single app to a device. Like EarTrumpet, we call the private interfaces the
//! Settings app itself uses. The vtable layouts below mirror EarTrumpet's interop
//! declarations; slots we never call are declared only to keep the offsets right.

#![allow(non_snake_case)]

use std::ffi::c_void;

use windows::Win32::Media::Audio::{EDataFlow, ERole, eCommunications, eConsole, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, PCWSTR, h, interface};

use crate::com::to_wide;
use crate::error::{Error, Result};

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// `IPolicyConfig` as shipped since Windows 7 (and again from Windows 10 RS1 on).
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self) -> HRESULT;
    fn GetDeviceFormat(&self) -> HRESULT;
    fn ResetDeviceFormat(&self) -> HRESULT;
    fn SetDeviceFormat(&self) -> HRESULT;
    fn GetProcessingPeriod(&self) -> HRESULT;
    fn SetProcessingPeriod(&self) -> HRESULT;
    fn GetShareMode(&self) -> HRESULT;
    fn SetShareMode(&self) -> HRESULT;
    fn GetPropertyValue(&self) -> HRESULT;
    fn SetPropertyValue(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, device_id: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self) -> HRESULT;
}

/// What a default device is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultUse {
    /// Ordinary audio, everything but calls.
    General,
    /// Calls. Users often keep a separate device for these, so it only ever
    /// changes on its own.
    Communications,
}

impl DefaultUse {
    /// The Windows roles to assign. The Windows sound flyout also sets the first
    /// two together.
    fn roles(self) -> &'static [ERole] {
        match self {
            Self::General => &[eConsole, eMultimedia],
            Self::Communications => &[eCommunications],
        }
    }
}

/// Makes `device_id` the system default of its own flow for the given use.
pub(crate) fn set_default_endpoint(device_id: &str, default_use: DefaultUse) -> Result<()> {
    let wide = to_wide(device_id);
    unsafe {
        let config: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
        for &role in default_use.roles() {
            config.SetDefaultEndpoint(PCWSTR(wide.as_ptr()), role).ok()?;
        }
    }
    Ok(())
}

/// Declares the `Windows.Media.Internal.AudioPolicyConfig` activation factory.
/// It is an `IInspectable`; the first three placeholder slots stand in for the
/// `IInspectable` methods and the next nineteen for members we do not use.
macro_rules! audio_policy_config_factory {
    ($name:ident, $iid:literal) => {
        #[interface($iid)]
        unsafe trait $name: IUnknown {
            fn GetIids(&self) -> HRESULT;
            fn GetRuntimeClassName(&self) -> HRESULT;
            fn GetTrustLevel(&self) -> HRESULT;
            fn add_CtxVolumeChange(&self) -> HRESULT;
            fn remove_CtxVolumeChanged(&self) -> HRESULT;
            fn add_RingerVibrateStateChanged(&self) -> HRESULT;
            fn remove_RingerVibrateStateChange(&self) -> HRESULT;
            fn SetVolumeGroupGainForId(&self) -> HRESULT;
            fn GetVolumeGroupGainForId(&self) -> HRESULT;
            fn GetActiveVolumeGroupForEndpointId(&self) -> HRESULT;
            fn GetVolumeGroupsForEndpoint(&self) -> HRESULT;
            fn GetCurrentVolumeContext(&self) -> HRESULT;
            fn SetVolumeGroupMuteForId(&self) -> HRESULT;
            fn GetVolumeGroupMuteForId(&self) -> HRESULT;
            fn SetRingerVibrateState(&self) -> HRESULT;
            fn GetRingerVibrateState(&self) -> HRESULT;
            fn SetPreferredChatApplication(&self) -> HRESULT;
            fn ResetPreferredChatApplication(&self) -> HRESULT;
            fn GetPreferredChatApplication(&self) -> HRESULT;
            fn GetCurrentChatApplications(&self) -> HRESULT;
            fn add_ChatContextChanged(&self) -> HRESULT;
            fn remove_ChatContextChanged(&self) -> HRESULT;
            fn SetPersistedDefaultAudioEndpoint(
                &self,
                process_id: u32,
                flow: EDataFlow,
                role: ERole,
                device_id: *mut c_void,
            ) -> HRESULT;
            fn GetPersistedDefaultAudioEndpoint(
                &self,
                process_id: u32,
                flow: EDataFlow,
                role: ERole,
                device_id: *mut HSTRING,
            ) -> HRESULT;
            fn ClearAllPersistedApplicationDefaultEndpoints(&self) -> HRESULT;
        }
    };
}

audio_policy_config_factory!(IAudioPolicyConfigFactory21H2, "ab3d4648-e242-459f-b02f-541c70306324");
audio_policy_config_factory!(IAudioPolicyConfigFactoryDownlevel, "2a59116d-6c4f-45e0-a74f-707e3fef9258");

const MMDEVAPI_TOKEN: &str = r"\\?\SWD#MMDEVAPI#";
const DEVINTERFACE_AUDIO_RENDER: &str = "#{e6327cad-dcec-4949-ae8a-991e976a79d2}";

/// Wraps an endpoint id in the device-interface path the policy service expects.
fn pack_device_id(device_id: &str) -> String {
    format!("{MMDEVAPI_TOKEN}{device_id}{DEVINTERFACE_AUDIO_RENDER}")
}

/// Inverse of [`pack_device_id`]; unknown shapes are returned unchanged.
fn unpack_device_id(packed: &str) -> &str {
    let id = packed.strip_prefix(MMDEVAPI_TOKEN).unwrap_or(packed);
    id.strip_suffix(DEVINTERFACE_AUDIO_RENDER).unwrap_or(id)
}

/// Per-app playback routing ("move this app to that device").
pub(crate) struct AppRouting(Factory);

enum Factory {
    Modern(IAudioPolicyConfigFactory21H2),
    Downlevel(IAudioPolicyConfigFactoryDownlevel),
}

impl AppRouting {
    /// The factory's IID changed in Windows 10 21H2, so try the current one first.
    pub(crate) fn new() -> Result<Self> {
        let class = h!("Windows.Media.Internal.AudioPolicyConfig");
        unsafe {
            if let Ok(factory) = RoGetActivationFactory::<IAudioPolicyConfigFactory21H2>(class) {
                return Ok(Self(Factory::Modern(factory)));
            }
            RoGetActivationFactory::<IAudioPolicyConfigFactoryDownlevel>(class)
                .map(|factory| Self(Factory::Downlevel(factory)))
                .map_err(|_| Error::RoutingUnavailable)
        }
    }

    /// Routes `pid` to `device_id`, or back to the system default when `None`.
    pub(crate) fn set(&self, pid: u32, device_id: Option<&str>) -> Result<()> {
        // A null HSTRING clears the persisted endpoint.
        let packed = device_id.map(|id| HSTRING::from(pack_device_id(id))).unwrap_or_default();
        // An HSTRING is a single pointer; this borrows it for the duration of the calls.
        let raw: *mut c_void = unsafe { std::mem::transmute_copy(&packed) };
        for role in [eMultimedia, eConsole] {
            unsafe {
                match &self.0 {
                    Factory::Modern(f) => f.SetPersistedDefaultAudioEndpoint(pid, eRender, role, raw),
                    Factory::Downlevel(f) => f.SetPersistedDefaultAudioEndpoint(pid, eRender, role, raw),
                }
                .ok()?;
            }
        }
        Ok(())
    }

    /// The endpoint id `pid` is pinned to, or `None` when it follows the default.
    pub(crate) fn get(&self, pid: u32) -> Result<Option<String>> {
        let mut packed = HSTRING::new();
        unsafe {
            match &self.0 {
                Factory::Modern(f) => f.GetPersistedDefaultAudioEndpoint(pid, eRender, eMultimedia, &mut packed),
                Factory::Downlevel(f) => f.GetPersistedDefaultAudioEndpoint(pid, eRender, eMultimedia, &mut packed),
            }
            .ok()?;
        }
        let packed = packed.to_string_lossy();
        let id = unpack_device_id(&packed);
        Ok((!id.is_empty()).then(|| id.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_and_communications_defaults_share_no_role() {
        assert_eq!(DefaultUse::General.roles(), [eConsole, eMultimedia]);
        assert_eq!(DefaultUse::Communications.roles(), [eCommunications]);
    }

    #[test]
    fn device_id_packing_round_trips() {
        let id = "{0.0.0.00000000}.{1d4b3a0e-5c3f-4f0a-9a57-0c1f5d3e2b11}";
        let packed = pack_device_id(id);
        assert!(packed.starts_with(r"\\?\SWD#MMDEVAPI#{0.0.0"));
        assert_eq!(unpack_device_id(&packed), id);
    }

    #[test]
    fn unpack_leaves_bare_ids_alone() {
        assert_eq!(unpack_device_id("{0.0.0.00000000}.{abc}"), "{0.0.0.00000000}.{abc}");
        assert_eq!(unpack_device_id(""), "");
    }
}
