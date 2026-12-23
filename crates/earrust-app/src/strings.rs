//! All user-visible text. One table per language, picked from the Windows
//! display language; English is the fallback.

#[derive(Debug, PartialEq, Eq)]
pub struct Strings {
    pub apps: &'static str,
    pub output: &'static str,
    pub input: &'static str,
    /// Actions that open the lists of devices.
    pub choose_output: &'static str,
    pub choose_input: &'static str,
    /// Marks the default device for calls.
    pub calls: &'static str,
    pub use_for_calls: &'static str,
    pub used_for_calls: &'static str,
    /// Opens volume and further options of a device in a list.
    pub adjust: &'static str,
    /// Follows the names of the apps that record.
    pub recording: &'static str,
    pub no_input: &'static str,
    pub mute: &'static str,
    pub unmute: &'static str,
    pub volume: &'static str,
    pub open_sound_settings: &'static str,
    pub settings: &'static str,
    pub back: &'static str,
    pub animations: &'static str,
    pub animations_hint: &'static str,
    pub language: &'static str,
    pub language_system: &'static str,
    pub autostart: &'static str,
    pub autostart_hint: &'static str,
    pub sound_settings: &'static str,
    pub about: &'static str,
    pub quit: &'static str,
    pub no_devices: &'static str,
    pub no_devices_hint: &'static str,
    pub no_apps: &'static str,
    pub no_apps_hint: &'static str,
    pub starting: &'static str,
    pub unavailable: &'static str,
    pub unavailable_hint: &'static str,
}

static ENGLISH: Strings = Strings {
    apps: "Apps",
    output: "Output",
    input: "Input",
    choose_output: "Choose output device",
    choose_input: "Choose input device",
    calls: "Calls",
    use_for_calls: "Use for calls too",
    used_for_calls: "Used for calls",
    adjust: "Volume and options",
    recording: "is recording",
    no_input: "No input device",
    mute: "Mute",
    unmute: "Unmute",
    volume: "Volume",
    open_sound_settings: "Open Windows sound settings",
    settings: "Settings",
    back: "Back",
    animations: "Animations",
    animations_hint: "Transitions and motion in EarRust",
    language: "Language",
    language_system: "System",
    autostart: "Start with Windows",
    autostart_hint: "Waits in the notification area",
    sound_settings: "Windows sound settings",
    about: "Volume mixer for every app",
    quit: "Quit EarRust",
    no_devices: "No playback devices",
    no_devices_hint: "Connect speakers or headphones and they will show up here.",
    no_apps: "Nothing is using this device",
    no_apps_hint: "Apps appear here as soon as they play sound.",
    starting: "Looking for playback devices",
    unavailable: "Windows audio is not responding",
    unavailable_hint: "EarRust keeps trying to reach it.",
};

static TURKISH: Strings = Strings {
    apps: "Uygulamalar",
    output: "Çıkış",
    input: "Giriş",
    choose_output: "Çıkış aygıtını seç",
    choose_input: "Giriş aygıtını seç",
    calls: "Aramalar",
    use_for_calls: "Aramalarda da kullan",
    used_for_calls: "Aramalarda kullanılıyor",
    adjust: "Ses düzeyi ve seçenekler",
    recording: "kayıt yapıyor",
    no_input: "Giriş aygıtı yok",
    mute: "Sesi kapat",
    unmute: "Sesi aç",
    volume: "Ses düzeyi",
    open_sound_settings: "Windows ses ayarlarını aç",
    settings: "Ayarlar",
    back: "Geri",
    animations: "Animasyonlar",
    animations_hint: "EarRust içindeki geçişler ve hareketler",
    language: "Dil",
    language_system: "Sistem",
    autostart: "Windows ile başlat",
    autostart_hint: "Bildirim alanında bekler",
    sound_settings: "Windows ses ayarları",
    about: "Her uygulama için ses düzeyi",
    quit: "EarRust'tan çık",
    no_devices: "Oynatma aygıtı yok",
    no_devices_hint: "Hoparlör veya kulaklık bağladığınızda burada görünür.",
    no_apps: "Bu aygıtı kullanan uygulama yok",
    no_apps_hint: "Uygulamalar ses çaldığı anda burada görünür.",
    starting: "Oynatma aygıtları aranıyor",
    unavailable: "Windows ses hizmeti yanıt vermiyor",
    unavailable_hint: "EarRust yeniden bağlanmayı deniyor.",
};

/// Primary language ids live in the low ten bits of a Windows LANGID.
const PRIMARY_LANGUAGE_MASK: u16 = 0x3ff;
const LANG_TURKISH: u16 = 0x1f;

impl Strings {
    pub fn english() -> &'static Self {
        &ENGLISH
    }

    pub fn turkish() -> &'static Self {
        &TURKISH
    }

    /// Table for a Windows language id.
    pub fn for_langid(langid: u16) -> &'static Self {
        match langid & PRIMARY_LANGUAGE_MASK {
            LANG_TURKISH => &TURKISH,
            _ => &ENGLISH,
        }
    }

    /// Table for a language tag such as `tr` or `en-US`.
    pub fn for_tag(tag: &str) -> Option<&'static Self> {
        match tag.split(['-', '_']).next()?.to_ascii_lowercase().as_str() {
            "en" => Some(&ENGLISH),
            "tr" => Some(&TURKISH),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_table_from_the_language_id() {
        assert_eq!(Strings::for_langid(0x041f), &TURKISH); // tr-TR
        assert_eq!(Strings::for_langid(0x0409), &ENGLISH); // en-US
        assert_eq!(Strings::for_langid(0x0809), &ENGLISH); // en-GB
        assert_eq!(Strings::for_langid(0x0407), &ENGLISH); // de-DE falls back
    }

    #[test]
    fn picks_the_table_from_a_tag() {
        assert_eq!(Strings::for_tag("tr-TR"), Some(&TURKISH));
        assert_eq!(Strings::for_tag("EN"), Some(&ENGLISH));
        assert_eq!(Strings::for_tag("fr"), None);
        assert_eq!(Strings::for_tag(""), None);
    }
}
