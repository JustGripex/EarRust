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
    /// Opens the list of outputs for an app. {} is its name.
    pub app_output: &'static str,
    /// The first entry of that list: wherever the default output is.
    pub follow_default: &'static str,
    /// Windows did not send the app where the user wanted it.
    pub route_rejected: &'static str,
    pub system_sounds: &'static str,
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
    pub updates: &'static str,
    pub check_now: &'static str,
    pub checking: &'static str,
    /// {} is a version in this and the texts below.
    pub installed_version: &'static str,
    pub up_to_date: &'static str,
    pub update_available: &'static str,
    /// {} is an amount of data.
    pub download_size: &'static str,
    pub download: &'static str,
    /// For a copy that cannot update itself.
    pub get_from_page: &'static str,
    pub open_page: &'static str,
    pub downloading: &'static str,
    pub cancel: &'static str,
    pub update_ready: &'static str,
    pub restart_hint: &'static str,
    pub restart: &'static str,
    pub restarting: &'static str,
    pub update_failed: &'static str,
    pub check_failed: &'static str,
    pub try_again: &'static str,
    /// Reasons for a failed update.
    pub offline: &'static str,
    pub try_later: &'static str,
    pub bad_release: &'static str,
    pub not_writable: &'static str,
    pub update_in_progress: &'static str,
    pub disk_error: &'static str,
    pub not_started: &'static str,
    pub not_put_back: &'static str,
    /// While that is tried again.
    pub restoring: &'static str,
    /// What to do by hand then, about the files `{backup}` and `{program}`. One
    /// step per line, so that no name is broken in two.
    pub show_backup: &'static str,
    /// Another copy of EarRust was faster.
    pub superseded: &'static str,
    pub superseded_hint: &'static str,
    pub whats_new: &'static str,
    pub release_page: &'static str,
    pub check_updates: &'static str,
    pub check_updates_hint: &'static str,
    /// The short form next to the version, and what a click on it does.
    pub pill_available: &'static str,
    pub pill_ready: &'static str,
    pub show_update: &'static str,
    /// Between the whole and the tenths of a number.
    pub decimal_mark: &'static str,
    /// {} is a number.
    pub percent: &'static str,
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
    app_output: "Output for {}",
    follow_default: "Follow the default",
    route_rejected: "Windows did not change the output",
    system_sounds: "System Sounds",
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
    updates: "Updates",
    check_now: "Check now",
    checking: "Checking…",
    installed_version: "Version {}",
    up_to_date: "{} is up to date",
    update_available: "Version {} is available",
    download_size: "Download size: {}",
    download: "Download",
    get_from_page: "Get it from the release page",
    open_page: "Open page",
    downloading: "Downloading {}",
    cancel: "Cancel",
    update_ready: "Version {} is ready",
    restart_hint: "EarRust restarts briefly",
    restart: "Restart now",
    restarting: "Restarting…",
    update_failed: "The update failed",
    check_failed: "The check failed",
    try_again: "Try again",
    offline: "GitHub cannot be reached",
    try_later: "Too many requests, try later",
    bad_release: "Could not verify the release",
    not_writable: "The folder is not writable",
    update_in_progress: "Another update is running",
    disk_error: "Could not save the file",
    not_started: "New version did not start",
    not_put_back: "Old version was not restored",
    restoring: "Restoring the old version…",
    show_backup: "Show the file: delete {program} if present,\nthen rename {backup} to {program}",
    superseded: "A newer version is installed",
    superseded_hint: "Quit EarRust and start it again",
    whats_new: "What's new",
    release_page: "Open the release page",
    check_updates: "Check automatically",
    check_updates_hint: "Once a day",
    pill_available: "v{} available",
    pill_ready: "v{} ready",
    show_update: "Show the update in the settings",
    decimal_mark: ".",
    percent: "{}%",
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
    app_output: "{} için çıkış",
    follow_default: "Varsayılanı izle",
    route_rejected: "Windows çıkışı değiştirmedi",
    system_sounds: "Sistem Sesleri",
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
    updates: "Güncellemeler",
    check_now: "Şimdi denetle",
    checking: "Denetleniyor…",
    installed_version: "Sürüm {}",
    up_to_date: "Sürüm {} güncel",
    update_available: "Yeni sürüm: {}",
    download_size: "İndirme boyutu: {}",
    download: "İndir",
    get_from_page: "Sürüm sayfasından indirin",
    open_page: "Sayfayı aç",
    downloading: "{} indiriliyor",
    cancel: "İptal",
    update_ready: "Sürüm {} hazır",
    restart_hint: "EarRust kapanıp açılır",
    restart: "Yeniden başlat",
    restarting: "Yeniden başlatılıyor…",
    update_failed: "Güncelleme yapılamadı",
    check_failed: "Denetleme yapılamadı",
    try_again: "Yeniden dene",
    offline: "GitHub'a ulaşılamıyor",
    try_later: "Bir süre sonra deneyin",
    bad_release: "Sürüm doğrulanamadı",
    not_writable: "Klasöre yazma izni yok",
    update_in_progress: "Güncelleme zaten sürüyor",
    disk_error: "Dosya kaydedilemedi",
    not_started: "Yeni sürüm başlatılamadı",
    not_put_back: "Eski sürüm geri konamadı",
    restoring: "Eski sürüm geri konuyor…",
    show_backup: "Dosyayı göster: {program} varsa silin,\nsonra {backup} adını {program} yapın",
    superseded: "Yeni sürüm zaten kurulu",
    superseded_hint: "EarRust'tan çıkıp yeniden açın",
    whats_new: "Yenilikler",
    release_page: "Sürüm sayfasını aç",
    check_updates: "Otomatik denetle",
    check_updates_hint: "Günde bir kez",
    pill_available: "v{} çıktı",
    pill_ready: "v{} hazır",
    show_update: "Güncellemeyi ayarlarda göster",
    decimal_mark: ",",
    percent: "%{}",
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

/// Puts `value` into the place that a text has for it.
pub fn fill(text: &str, value: &str) -> String {
    text.replace("{}", value)
}

impl Strings {
    pub fn english() -> &'static Self {
        &ENGLISH
    }

    pub fn turkish() -> &'static Self {
        &TURKISH
    }

    /// How to put the old version back by hand.
    pub fn rename_backup(&self, backup: &str, program: &str) -> String {
        self.show_backup
            .replace("{backup}", backup)
            .replace("{program}", program)
    }

    /// An amount of data the way Explorer counts it, for instance `5.2 MB`.
    pub fn data_size(&self, bytes: u64) -> String {
        const KIB: u64 = 1024;
        const MIB: u64 = KIB * KIB;
        if bytes < MIB {
            return format!("{} KB", bytes.div_ceil(KIB));
        }
        let tenths = (bytes / (MIB / 10)).max(10);
        format!("{}{}{} MB", tenths / 10, self.decimal_mark, tenths % 10)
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
    fn amounts_of_data_follow_the_language() {
        const MIB: u64 = 1024 * 1024;
        for (bytes, english, turkish) in [
            (0, "0 KB", "0 KB"),
            (1, "1 KB", "1 KB"),
            (300 * 1024, "300 KB", "300 KB"),
            (MIB, "1.0 MB", "1,0 MB"),
            (MIB * 21 / 4, "5.2 MB", "5,2 MB"),
            (MIB * 105, "105.0 MB", "105,0 MB"),
        ] {
            assert_eq!(ENGLISH.data_size(bytes), english);
            assert_eq!(TURKISH.data_size(bytes), turkish);
        }
    }

    #[test]
    fn picks_the_table_from_a_tag() {
        assert_eq!(Strings::for_tag("tr-TR"), Some(&TURKISH));
        assert_eq!(Strings::for_tag("EN"), Some(&ENGLISH));
        assert_eq!(Strings::for_tag("fr"), None);
        assert_eq!(Strings::for_tag(""), None);
    }
}
