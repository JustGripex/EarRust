//! Global keyboard shortcut representation, parsing and Win32 conversion.

use std::fmt;

use gpui::Keystroke;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_ABNT_C2,
    VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END, VK_F1, VK_HOME, VK_INSERT, VK_LEFT, VK_NEXT, VK_NUMPAD0,
    VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA,
    VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RIGHT, VK_SPACE, VK_UP,
};

mod keyboard;

use keyboard::{InstalledKeyboard, Keyboard};

/// Modifier keys held together with a trigger key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Modifiers {
    #[cfg(test)]
    pub fn is_empty(self) -> bool {
        !self.ctrl && !self.alt && !self.shift && !self.win
    }

    pub fn has_non_shift(self) -> bool {
        self.ctrl || self.alt || self.win
    }

    /// Win32 flags for `RegisterHotKey`. Always includes `MOD_NOREPEAT` so
    /// holding the shortcut down does not rapidly toggle the flyout.
    pub fn to_win32(self) -> HOT_KEY_MODIFIERS {
        let mut flags = MOD_NOREPEAT;
        if self.ctrl {
            flags |= MOD_CONTROL;
        }
        if self.alt {
            flags |= MOD_ALT;
        }
        if self.shift {
            flags |= MOD_SHIFT;
        }
        if self.win {
            flags |= MOD_WIN;
        }
        flags
    }
}

/// Trigger key supported as part of a global shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Uppercase ASCII letter `b'A'..=b'Z'`.
    Letter(u8),
    /// ASCII digit `b'0'..=b'9'`.
    Digit(u8),
    /// Function key `1..=24`.
    Function(u8),
    Space,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    Backtick,
    Minus,
    Equals,
    LeftBracket,
    RightBracket,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,
}

impl Key {
    /// The keys whose character depends on the keyboard layout. They are
    /// named after what they type in the United States.
    const SYMBOLS: [Self; 11] = [
        Self::Backtick,
        Self::Minus,
        Self::Equals,
        Self::LeftBracket,
        Self::RightBracket,
        Self::Backslash,
        Self::Semicolon,
        Self::Quote,
        Self::Comma,
        Self::Period,
        Self::Slash,
    ];

    /// Win32 virtual-key code for `RegisterHotKey`.
    pub fn vk(self) -> u32 {
        match self {
            Self::Letter(ch) | Self::Digit(ch) => u32::from(ch),
            Self::Function(number) => u32::from(VK_F1.0) + u32::from(number - 1),
            Self::Space => u32::from(VK_SPACE.0),
            Self::Insert => u32::from(VK_INSERT.0),
            Self::Delete => u32::from(VK_DELETE.0),
            Self::Home => u32::from(VK_HOME.0),
            Self::End => u32::from(VK_END.0),
            Self::PageUp => u32::from(VK_PRIOR.0),
            Self::PageDown => u32::from(VK_NEXT.0),
            Self::Up => u32::from(VK_UP.0),
            Self::Down => u32::from(VK_DOWN.0),
            Self::Left => u32::from(VK_LEFT.0),
            Self::Right => u32::from(VK_RIGHT.0),
            Self::Backtick => u32::from(VK_OEM_3.0),
            Self::Minus => u32::from(VK_OEM_MINUS.0),
            Self::Equals => u32::from(VK_OEM_PLUS.0),
            Self::LeftBracket => u32::from(VK_OEM_4.0),
            Self::RightBracket => u32::from(VK_OEM_6.0),
            Self::Backslash => u32::from(VK_OEM_5.0),
            Self::Semicolon => u32::from(VK_OEM_1.0),
            Self::Quote => u32::from(VK_OEM_7.0),
            Self::Comma => u32::from(VK_OEM_COMMA.0),
            Self::Period => u32::from(VK_OEM_PERIOD.0),
            Self::Slash => u32::from(VK_OEM_2.0),
        }
    }

    /// Inverse of [`Self::vk`].
    pub fn from_vk(vk: u32) -> Option<Self> {
        let f1 = u32::from(VK_F1.0);
        if (u32::from(b'A')..=u32::from(b'Z')).contains(&vk) {
            return Some(Self::Letter(vk as u8));
        }
        if (u32::from(b'0')..=u32::from(b'9')).contains(&vk) {
            return Some(Self::Digit(vk as u8));
        }
        if (f1..f1 + 24).contains(&vk) {
            return Some(Self::Function((vk - f1 + 1) as u8));
        }
        match vk {
            v if v == u32::from(VK_SPACE.0) => Some(Self::Space),
            v if v == u32::from(VK_INSERT.0) => Some(Self::Insert),
            v if v == u32::from(VK_DELETE.0) => Some(Self::Delete),
            v if v == u32::from(VK_HOME.0) => Some(Self::Home),
            v if v == u32::from(VK_END.0) => Some(Self::End),
            v if v == u32::from(VK_PRIOR.0) => Some(Self::PageUp),
            v if v == u32::from(VK_NEXT.0) => Some(Self::PageDown),
            v if v == u32::from(VK_UP.0) => Some(Self::Up),
            v if v == u32::from(VK_DOWN.0) => Some(Self::Down),
            v if v == u32::from(VK_LEFT.0) => Some(Self::Left),
            v if v == u32::from(VK_RIGHT.0) => Some(Self::Right),
            v if v == u32::from(VK_OEM_3.0) => Some(Self::Backtick),
            v if v == u32::from(VK_OEM_MINUS.0) => Some(Self::Minus),
            v if v == u32::from(VK_OEM_PLUS.0) => Some(Self::Equals),
            v if v == u32::from(VK_OEM_4.0) => Some(Self::LeftBracket),
            v if v == u32::from(VK_OEM_6.0) => Some(Self::RightBracket),
            v if v == u32::from(VK_OEM_5.0) => Some(Self::Backslash),
            v if v == u32::from(VK_OEM_1.0) => Some(Self::Semicolon),
            v if v == u32::from(VK_OEM_7.0) => Some(Self::Quote),
            v if v == u32::from(VK_OEM_COMMA.0) => Some(Self::Comma),
            v if v == u32::from(VK_OEM_PERIOD.0) => Some(Self::Period),
            v if v == u32::from(VK_OEM_2.0) => Some(Self::Slash),
            _ => None,
        }
    }

    /// Only function keys may be registered without Ctrl, Alt or Win, so a
    /// shortcut never breaks normal typing.
    pub fn allows_bare(self) -> bool {
        matches!(self, Self::Function(_))
    }

    pub fn parse(token: &str) -> Option<Self> {
        let token = token.trim();
        if token.len() == 1 {
            let byte = token.as_bytes()[0];
            if byte.is_ascii_alphabetic() {
                return Some(Self::Letter(byte.to_ascii_uppercase()));
            }
            if byte.is_ascii_digit() {
                return Some(Self::Digit(byte));
            }
        }
        if let Some(rest) = token.strip_prefix(['f', 'F'])
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
            && !rest.starts_with('0')
            && let Ok(number) = rest.parse::<u8>()
            && (1..=24).contains(&number)
        {
            return Some(Self::Function(number));
        }
        match token.to_ascii_lowercase().as_str() {
            "space" => Some(Self::Space),
            "ins" | "insert" => Some(Self::Insert),
            "del" | "delete" => Some(Self::Delete),
            "home" => Some(Self::Home),
            "end" => Some(Self::End),
            "pgup" | "pageup" => Some(Self::PageUp),
            "pgdn" | "pagedown" => Some(Self::PageDown),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "`" | "backtick" | "backquote" => Some(Self::Backtick),
            "-" | "minus" => Some(Self::Minus),
            "=" | "equals" => Some(Self::Equals),
            "[" => Some(Self::LeftBracket),
            "]" => Some(Self::RightBracket),
            "\\" => Some(Self::Backslash),
            ";" => Some(Self::Semicolon),
            "'" => Some(Self::Quote),
            "," => Some(Self::Comma),
            "." => Some(Self::Period),
            "/" => Some(Self::Slash),
            _ => None,
        }
    }

    /// Whether the key with this name in gpui is held down on the number pad.
    /// The name does not tell: `5` and `/` are there and elsewhere, and for
    /// Windows those are different keys. Without Num Lock the pad has the
    /// arrows and their neighbors, which are the same ones as elsewhere.
    fn is_on_number_pad(name: &str, keyboard: &impl Keyboard) -> bool {
        // All in a row, except for the period of a Brazilian keyboard.
        let mut keys = (VK_NUMPAD0.0..=VK_DIVIDE.0).chain([VK_ABNT_C2.0]);
        keys.any(|vk| {
            let vk = u32::from(vk);
            // Somebody may be holding one of them next to the key that is meant.
            keyboard.is_down(vk) && (keyboard.character(vk)).is_some_and(|ch| name.chars().eq([ch]))
        })
    }

    /// The key behind gpui's name for a keystroke, and whether the name already
    /// contains Shift: with it, gpui names what the two type together.
    fn from_gpui_name(name: &str, keyboard: &impl Keyboard) -> Option<(Self, bool)> {
        let mut chars = name.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return Self::parse(name).map(|key| (key, false));
        };
        if let Some(key) = Self::typing(ch, keyboard) {
            return Some((key, false));
        }
        // Asking Windows for `İ` leads to another key, which types it too.
        let mut symbols = Self::SYMBOLS.into_iter();
        if let Some(key) = symbols.find(|key| key.capital(keyboard) == Some(ch)) {
            return Some((key, true));
        }
        // Digits as well: a French keyboard types them with Shift.
        if let Some((vk, shift)) = keyboard.scan(ch)
            && let Some(key) = Self::from_vk(vk)
        {
            return Some((key, shift));
        }
        Self::parse(name).map(|key| (key, false))
    }

    /// The key that types `ch` on its own. Two can have the same name: on a
    /// Turkish keyboard, gpui calls the keys of both `ı` and `i` "i", because
    /// Windows calls the first one `I`. The one that is held down is meant.
    fn typing(ch: char, keyboard: &impl Keyboard) -> Option<Self> {
        let letters = (b'A'..=b'Z').map(Self::Letter);
        let digits = (b'0'..=b'9').map(Self::Digit);
        let mut keys = (letters.chain(digits).chain(Self::SYMBOLS)).filter(|key| {
            let typed = keyboard.character(key.vk());
            typed.is_some_and(|typed| typed.to_ascii_lowercase() == ch)
        });
        let first = keys.next()?;
        if keyboard.is_down(first.vk()) {
            return Some(first);
        }
        keys.find(|key| keyboard.is_down(key.vk())).or(Some(first))
    }

    /// What is printed on one of [`Self::SYMBOLS`].
    fn capital(self, keyboard: &impl Keyboard) -> Option<char> {
        let ch = keyboard.character(self.vk())?;
        // The `I` that belongs to `ı` is a letter key. Where another one types
        // `i`, that is a letter of its own, with a dot on its capital as well.
        if ch == 'i' {
            return Some('İ');
        }
        let mut upper = ch.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(capital), None) => Some(capital),
            // Such as `ß`.
            _ => Some(ch),
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Letter(ch) | Self::Digit(ch) => write!(formatter, "{}", ch as char),
            Self::Function(number) => write!(formatter, "F{number}"),
            Self::Space => formatter.write_str("Space"),
            Self::Insert => formatter.write_str("Ins"),
            Self::Delete => formatter.write_str("Del"),
            Self::Home => formatter.write_str("Home"),
            Self::End => formatter.write_str("End"),
            Self::PageUp => formatter.write_str("PgUp"),
            Self::PageDown => formatter.write_str("PgDn"),
            Self::Up => formatter.write_str("Up"),
            Self::Down => formatter.write_str("Down"),
            Self::Left => formatter.write_str("Left"),
            Self::Right => formatter.write_str("Right"),
            Self::Backtick => formatter.write_str("`"),
            Self::Minus => formatter.write_str("-"),
            Self::Equals => formatter.write_str("="),
            Self::LeftBracket => formatter.write_str("["),
            Self::RightBracket => formatter.write_str("]"),
            Self::Backslash => formatter.write_str("\\"),
            Self::Semicolon => formatter.write_str(";"),
            Self::Quote => formatter.write_str("'"),
            Self::Comma => formatter.write_str(","),
            Self::Period => formatter.write_str("."),
            Self::Slash => formatter.write_str("/"),
        }
    }
}

/// Why pressed keys cannot become the shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// They could, together with Ctrl, Alt or Win.
    NeedsModifier,
    /// No shortcut can be made of them.
    Unusable,
}

/// A validated global keyboard shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Hotkey {
    /// Rejects bare non-function keys (including Shift-only) and combinations
    /// reserved by Windows for closing apps or opening the security screen.
    pub fn new(modifiers: Modifiers, key: Key) -> Option<Self> {
        if Self::needs_modifier(modifiers, key) {
            return None;
        }
        let is_alt_f4 = modifiers.alt
            && !modifiers.ctrl
            && !modifiers.shift
            && !modifiers.win
            && key == Key::Function(4);
        let is_ctrl_alt_del = modifiers.ctrl
            && modifiers.alt
            && !modifiers.shift
            && !modifiers.win
            && key == Key::Delete;
        if is_alt_f4 || is_ctrl_alt_del {
            return None;
        }
        Some(Self { modifiers, key })
    }

    fn needs_modifier(modifiers: Modifiers, key: Key) -> bool {
        !key.allows_bare() && !modifiers.has_non_shift()
    }

    /// Converts a gpui keystroke captured while recording a shortcut.
    pub fn from_keystroke(keystroke: &Keystroke) -> Result<Self, Refusal> {
        Self::from_keystroke_on(keystroke, &InstalledKeyboard::active())
    }

    fn from_keystroke_on(keystroke: &Keystroke, keyboard: &impl Keyboard) -> Result<Self, Refusal> {
        if matches!(
            keystroke.key.as_str(),
            "escape" | "tab" | "enter" | "backspace"
        ) {
            return Err(Refusal::Unusable);
        }
        // A shortcut there would do nothing without Num Lock, and the settings
        // file has no name for it.
        if Key::is_on_number_pad(&keystroke.key, keyboard) {
            return Err(Refusal::Unusable);
        }
        let (key, implies_shift) =
            Key::from_gpui_name(&keystroke.key, keyboard).ok_or(Refusal::Unusable)?;
        let modifiers = Modifiers {
            ctrl: keystroke.modifiers.control,
            alt: keystroke.modifiers.alt,
            shift: keystroke.modifiers.shift || implies_shift,
            win: keystroke.modifiers.platform,
        };
        if Self::needs_modifier(modifiers, key) {
            return Err(Refusal::NeedsModifier);
        }
        // Windows keeps it for debuggers and never gives it to anybody.
        if key == Key::Function(12) && modifiers == Modifiers::default() {
            return Err(Refusal::Unusable);
        }
        // AltGr is Ctrl and Alt for Windows, so the shortcut would take that
        // character away from everybody who types. Shift belongs to it: the
        // shortcut only answers to exactly its own modifiers, and AltGr types
        // something else, or nothing, together with Shift. With Win it never
        // types anything.
        if modifiers.ctrl
            && modifiers.alt
            && !modifiers.win
            && keyboard.types_with_alt_gr(key.vk(), modifiers.shift)
        {
            return Err(Refusal::Unusable);
        }
        Self::new(modifiers, key).ok_or(Refusal::Unusable)
    }

    /// How the shortcut is shown, with what is printed on the keys of the
    /// keyboard in use. The settings file keeps the names of [`fmt::Display`],
    /// which are the same everywhere.
    pub fn label(self) -> String {
        self.label_on(&InstalledKeyboard::active())
    }

    fn label_on(self, keyboard: &impl Keyboard) -> String {
        match self.key.capital(keyboard) {
            Some(capital) if Key::SYMBOLS.contains(&self.key) => {
                format!("{}{capital}", self.modifiers)
            }
            _ => self.to_string(),
        }
    }

    /// Parses a canonical or user-written shortcut such as `Ctrl+Alt+V`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let (text, trailing_plus) = match text.strip_suffix("++") {
            Some(rest) if !rest.is_empty() => (rest, true),
            _ => (text, false),
        };
        let mut modifiers = Modifiers::default();
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            if part.is_empty() {
                return None;
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => {
                    if modifiers.ctrl {
                        return None;
                    }
                    modifiers.ctrl = true;
                }
                "alt" => {
                    if modifiers.alt {
                        return None;
                    }
                    modifiers.alt = true;
                }
                "shift" => {
                    if modifiers.shift {
                        return None;
                    }
                    modifiers.shift = true;
                }
                "win" | "super" | "meta" => {
                    if modifiers.win {
                        return None;
                    }
                    modifiers.win = true;
                }
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(Key::parse(part)?);
                }
            }
        }
        if trailing_plus {
            if key.is_some() {
                return None;
            }
            key = Some(Key::Equals);
        }
        Self::new(modifiers, key?)
    }
}

/// What comes before the key.
impl fmt::Display for Modifiers {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.ctrl {
            formatter.write_str("Ctrl+")?;
        }
        if self.alt {
            formatter.write_str("Alt+")?;
        }
        if self.shift {
            formatter.write_str("Shift+")?;
        }
        if self.win {
            formatter.write_str("Win+")?;
        }
        Ok(())
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}{}", self.modifiers, self.key)
    }
}

#[cfg(test)]
mod tests {
    use gpui::Modifiers as GpuiModifiers;

    use super::keyboard::tests::installed_turkish_q;
    use super::*;

    /// A keyboard of which only the characters with Shift matter.
    impl<F: Fn(char) -> Option<(u32, bool)>> Keyboard for F {
        fn character(&self, _: u32) -> Option<char> {
            None
        }

        fn scan(&self, ch: char) -> Option<(u32, bool)> {
            self(ch)
        }

        fn types_with_alt_gr(&self, _: u32, _: bool) -> bool {
            false
        }

        fn is_down(&self, _: u32) -> bool {
            false
        }
    }

    fn keystroke(key: &str, ctrl: bool, alt: bool, shift: bool, win: bool) -> Keystroke {
        Keystroke {
            modifiers: GpuiModifiers {
                control: ctrl,
                alt,
                shift,
                platform: win,
                function: false,
            },
            key: key.to_owned(),
            key_char: None,
        }
    }

    #[test]
    fn round_trips_every_key_kind() {
        let all_modifiers = Modifiers {
            ctrl: true,
            alt: true,
            shift: true,
            win: true,
        };
        let keys = [
            Key::Letter(b'A'),
            Key::Letter(b'V'),
            Key::Letter(b'Z'),
            Key::Digit(b'0'),
            Key::Digit(b'9'),
            Key::Function(1),
            Key::Function(12),
            Key::Function(24),
            Key::Space,
            Key::Insert,
            Key::Delete,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::Backtick,
            Key::Minus,
            Key::Equals,
            Key::LeftBracket,
            Key::RightBracket,
            Key::Backslash,
            Key::Semicolon,
            Key::Quote,
            Key::Comma,
            Key::Period,
            Key::Slash,
        ];
        for key in keys {
            assert_eq!(Key::from_vk(key.vk()), Some(key), "{key}");
            let hotkey = Hotkey::new(all_modifiers, key).expect("valid");
            let text = hotkey.to_string();
            assert_eq!(Hotkey::parse(&text), Some(hotkey), "{text}");
            assert_eq!(
                Hotkey::parse(&text.to_ascii_lowercase()),
                Some(hotkey),
                "{text}"
            );
        }
    }

    #[test]
    fn accepts_aliases_and_normalizes_modifier_order() {
        let expected = Hotkey::new(
            Modifiers {
                ctrl: true,
                alt: true,
                shift: true,
                win: true,
            },
            Key::PageUp,
        )
        .expect("valid");
        assert_eq!(
            Hotkey::parse(" win + shift + control + alt + pageup "),
            Some(expected)
        );
        assert_eq!(expected.to_string(), "Ctrl+Alt+Shift+Win+PgUp");
        assert_eq!(
            Hotkey::parse("ctrl+backquote").map(|hk| hk.to_string()),
            Some("Ctrl+`".to_owned())
        );
        assert_eq!(
            Hotkey::parse("ctrl++").map(|hk| hk.to_string()),
            Some("Ctrl+=".to_owned())
        );
    }

    #[test]
    fn allows_bare_function_keys_and_rejects_unsafe_or_invalid_bindings() {
        for number in [1u32, 4, 12, 24] {
            let hotkey = Hotkey::parse(&format!("F{number}")).expect("function key");
            assert!(hotkey.modifiers.is_empty());
            assert_eq!(hotkey.key.vk(), u32::from(VK_F1.0) + (number - 1));
        }
        for rejected in [
            "",
            "   ",
            "V",
            "Shift+A",
            "Shift+Space",
            "Ctrl",
            "Ctrl+",
            "Ctrl+Ctrl+V",
            "Alt+F4",
            "Ctrl+Alt+Delete",
            "Ctrl+Alt+Del",
            "Ctrl+F0",
            "Ctrl+F01",
            "Ctrl+F25",
            "Ctrl+Escape",
            "Ctrl+Tab",
            "Ctrl+Enter",
            "Ctrl+Backspace",
            "Ctrl+V+M",
            "Ctrl+Unknown",
            "+",
            "++",
            "Ctrl++V",
        ] {
            assert_eq!(Hotkey::parse(rejected), None, "{rejected:?}");
        }
        assert!(Hotkey::parse("Ctrl+Alt+Shift+Delete").is_some());
        assert!(Hotkey::parse("Ctrl+Alt+F4").is_some());
    }

    #[test]
    fn converts_gpui_keystrokes_including_shifted_symbols() {
        let us_layout = |ch: char| match ch {
            '!' => Some((u32::from(b'1'), true)),
            '+' => Some((u32::from(VK_OEM_PLUS.0), true)),
            '~' => Some((u32::from(VK_OEM_3.0), true)),
            '(' => Some((u32::from(b'9'), true)),
            '/' => Some((u32::from(VK_OEM_2.0), false)),
            _ => None,
        };
        let tr_q_layout = |ch: char| match ch {
            '(' => Some((u32::from(b'8'), true)),
            ')' => Some((u32::from(b'9'), true)),
            '/' => Some((u32::from(b'7'), true)),
            '+' => Some((u32::from(b'4'), true)),
            _ => None,
        };
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("v", true, true, false, false), &us_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+Alt+V".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("!", true, false, false, false), &us_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+Shift+1".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("+", true, false, false, false), &us_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+Shift+=".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("~", false, true, false, false), &us_layout)
                .map(|hk| hk.to_string()),
            Ok("Alt+Shift+`".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("/", true, false, false, false), &us_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+/".to_owned())
        );
        // Turkish-Q: Shift+8 is '(', Shift+9 is ')', Shift+7 is '/', Shift+4 is '+'.
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("(", true, false, false, false), &tr_q_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+Shift+8".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke(")", true, false, false, false), &tr_q_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+Shift+9".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("/", true, false, false, false), &tr_q_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+Shift+7".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("+", true, false, false, false), &tr_q_layout)
                .map(|hk| hk.to_string()),
            Ok("Ctrl+Shift+4".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("f9", false, false, false, false), &us_layout)
                .map(|hk| hk.to_string()),
            Ok("F9".to_owned())
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("a", false, false, true, false), &us_layout),
            Err(Refusal::NeedsModifier)
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("escape", true, false, false, false), &us_layout),
            Err(Refusal::Unusable)
        );
        assert_eq!(
            Hotkey::from_keystroke_on(&keystroke("f4", false, true, false, false), &us_layout),
            Err(Refusal::Unusable)
        );
    }

    /// The digits of a French keyboard, which take Shift. Made after its
    /// description, not compared with a real one.
    struct French;

    impl French {
        const DIGITS: [(u8, char); 10] = [
            (b'1', '&'),
            (b'2', 'é'),
            (b'3', '"'),
            (b'4', '\''),
            (b'5', '('),
            (b'6', '-'),
            (b'7', 'è'),
            (b'8', '_'),
            (b'9', 'ç'),
            (b'0', 'à'),
        ];
    }

    impl Keyboard for French {
        fn character(&self, vk: u32) -> Option<char> {
            match Key::from_vk(vk)? {
                Key::Letter(ch) => Some(ch.into()),
                Key::Digit(digit) => {
                    let found = Self::DIGITS.into_iter().find(|(it, _)| *it == digit);
                    found.map(|(_, ch)| ch)
                }
                _ => None,
            }
        }

        fn scan(&self, ch: char) -> Option<(u32, bool)> {
            Self::DIGITS.into_iter().find_map(|(digit, alone)| {
                let shift = ch == char::from(digit);
                (shift || ch == alone).then_some((digit.into(), shift))
            })
        }

        fn types_with_alt_gr(&self, _: u32, _: bool) -> bool {
            false
        }

        fn is_down(&self, _: u32) -> bool {
            false
        }
    }

    #[test]
    fn a_digit_that_takes_shift_keeps_it() {
        for (digit, alone) in French::DIGITS {
            let digit = char::from(digit);
            // gpui takes Shift out of the modifiers when it names the digit.
            for (name, expected) in [
                (digit, format!("Ctrl+Shift+{digit}")),
                (alone, format!("Ctrl+{digit}")),
            ] {
                let pressed = keystroke(&name.to_string(), true, false, false, false);
                let found = Hotkey::from_keystroke_on(&pressed, &French);
                assert_eq!(found.map(|it| it.to_string()), Ok(expected), "{name}");
            }
        }
        // Shift stays in the modifiers next to a letter.
        let pressed = keystroke("a", true, false, true, false);
        let found = Hotkey::from_keystroke_on(&pressed, &French);
        assert_eq!(found.map(|it| it.to_string()), Ok("Ctrl+Shift+A".into()));
    }

    /// The keys of the number pad of a Turkish keyboard and what they type.
    const NUMBER_PAD: [(u32, char); 15] = [
        (0x60, '0'),
        (0x61, '1'),
        (0x62, '2'),
        (0x63, '3'),
        (0x64, '4'),
        (0x65, '5'),
        (0x66, '6'),
        (0x67, '7'),
        (0x68, '8'),
        (0x69, '9'),
        (0x6a, '*'),
        (0x6b, '+'),
        (0x6d, '-'),
        (0x6e, ','),
        (0x6f, '/'),
    ];

    /// The keys of a Turkish Q keyboard that type something with AltGr, such
    /// as `@`, `#`, `{` and `€`, by their names in the settings file.
    const ALT_GR: &[&str] = &[
        "0", "1", "2", "3", "4", "5", "7", "8", "9", "A", "E", "I", "Q", "S", "T", "`", "-", "[",
        "]", ";", ",",
    ];
    /// Those that do with AltGr and Shift: `Æ` and `İ`.
    const ALT_GR_SHIFT: &[&str] = &["A", "I"];

    /// A Turkish Q keyboard as Windows describes it.
    struct TurkishQ;

    impl Keyboard for TurkishQ {
        fn character(&self, vk: u32) -> Option<char> {
            if let Some((_, ch)) = NUMBER_PAD.into_iter().find(|(pad, _)| *pad == vk) {
                return Some(ch);
            }
            match Key::from_vk(vk)? {
                Key::Letter(ch) | Key::Digit(ch) => Some(ch.into()),
                Key::Backtick => Some('"'),
                Key::Minus => Some('-'),
                Key::LeftBracket => Some('ğ'),
                Key::RightBracket => Some('ü'),
                Key::Backslash => Some('ç'),
                Key::Semicolon => Some('ş'),
                Key::Quote => Some('i'),
                Key::Comma => Some(','),
                Key::Period => Some('.'),
                Key::Slash => Some('ö'),
                _ => None,
            }
        }

        fn scan(&self, ch: char) -> Option<(u32, bool)> {
            match ch {
                'é' => Some((Key::Backtick.vk(), true)),
                '/' => Some((Key::Digit(b'7').vk(), true)),
                '+' => Some((Key::Digit(b'4').vk(), true)),
                // For `i` and `İ` Windows names AltGr and the key of `ı`.
                _ => None,
            }
        }

        fn types_with_alt_gr(&self, vk: u32, shift: bool) -> bool {
            let keys = if shift { ALT_GR_SHIFT } else { ALT_GR };
            Key::from_vk(vk).is_some_and(|key| keys.contains(&key.to_string().as_str()))
        }

        fn is_down(&self, _: u32) -> bool {
            false
        }
    }

    /// Another keyboard while one of its keys is held down.
    struct Holding<'a, K>(&'a K, u32);

    impl<K: Keyboard> Keyboard for Holding<'_, K> {
        fn character(&self, vk: u32) -> Option<char> {
            self.0.character(vk)
        }

        fn scan(&self, ch: char) -> Option<(u32, bool)> {
            self.0.scan(ch)
        }

        fn types_with_alt_gr(&self, vk: u32, shift: bool) -> bool {
            self.0.types_with_alt_gr(vk, shift)
        }

        fn is_down(&self, vk: u32) -> bool {
            vk == self.1
        }
    }

    /// Keys of a Turkish Q keyboard with the names that gpui has for them,
    /// alone and with Shift. It leaves Shift out of the name of a key that
    /// Windows calls a letter, and that of `ı` is one, unlike that of `i`.
    const TURKISH_LETTERS: [(Key, &str, &str); 7] = [
        (Key::LeftBracket, "ğ", "Ğ"),
        (Key::RightBracket, "ü", "Ü"),
        (Key::Semicolon, "ş", "Ş"),
        (Key::Slash, "ö", "Ö"),
        (Key::Backslash, "ç", "Ç"),
        (Key::Quote, "i", "İ"),
        (Key::Letter(b'I'), "i", "i"),
    ];

    fn check_turkish_letters(keyboard: &impl Keyboard) {
        for (key, name, shifted_name) in TURKISH_LETTERS {
            let keyboard = Holding(keyboard, key.vk());
            for shift in [false, true] {
                // Taken out of the modifiers if it is in the name.
                let is_named = shift && shifted_name != name;
                let name = if shift { shifted_name } else { name };
                // Without Alt, as AltGr types something with most of them.
                let pressed = keystroke(name, true, false, shift && !is_named, false);
                let modifiers = Modifiers {
                    ctrl: true,
                    alt: false,
                    shift,
                    win: false,
                };
                assert_eq!(
                    Hotkey::from_keystroke_on(&pressed, &keyboard),
                    Ok(Hotkey { modifiers, key }),
                    "{name}, Shift: {shift}"
                );
            }
        }
    }

    fn check_number_pad(keyboard: &impl Keyboard) {
        for (vk, ch) in NUMBER_PAD {
            assert_eq!(keyboard.character(vk), Some(ch), "{vk:#x}");
            for (ctrl, shift) in [(false, false), (true, false), (true, true)] {
                let pressed = keystroke(&ch.to_string(), ctrl, false, shift, false);
                assert_eq!(
                    Hotkey::from_keystroke_on(&pressed, &Holding(keyboard, vk)),
                    Err(Refusal::Unusable),
                    "{ch}, Ctrl: {ctrl}, Shift: {shift}"
                );
            }
        }
        // The keys elsewhere with the same names.
        for (key, name, expected) in [
            (Key::Digit(b'5'), "5", "Ctrl+5"),
            (Key::Digit(b'7'), "/", "Ctrl+Shift+7"),
            (Key::Digit(b'4'), "+", "Ctrl+Shift+4"),
            (Key::Minus, "-", "Ctrl+-"),
            (Key::Comma, ",", "Ctrl+,"),
        ] {
            let pressed = keystroke(name, true, false, false, false);
            let found = Hotkey::from_keystroke_on(&pressed, &Holding(keyboard, key.vk()));
            assert_eq!(found, Ok(Hotkey::parse(expected).expect("valid")), "{name}");
        }
        // Resting a finger on the number pad does not matter.
        let pressed = keystroke("v", true, false, false, false);
        let found = Hotkey::from_keystroke_on(&pressed, &Holding(keyboard, 0x65));
        assert_eq!(found, Ok(Hotkey::parse("Ctrl+V").expect("valid")));
    }

    fn check_alt_gr(keyboard: &impl Keyboard) {
        let letters = (b'A'..=b'Z').map(Key::Letter);
        let digits = (b'0'..=b'9').map(Key::Digit);
        for key in letters.chain(digits).chain(Key::SYMBOLS) {
            // Nothing on this keyboard types anything with that one.
            let Some(name) = keyboard.character(key.vk()) else {
                continue;
            };
            let keyboard = Holding(keyboard, key.vk());
            let record = |alt, shift, win| {
                let name = name.to_ascii_lowercase().to_string();
                Hotkey::from_keystroke_on(&keystroke(&name, true, alt, shift, win), &keyboard)
            };
            for (shift, types) in [(false, ALT_GR), (true, ALT_GR_SHIFT)] {
                let is_free = !types.contains(&key.to_string().as_str());
                assert_eq!(
                    record(true, shift, false).is_ok(),
                    is_free,
                    "{key}, {shift}"
                );
                // Neither of these is AltGr.
                assert!(record(false, shift, false).is_ok(), "{key}, {shift}");
                assert!(record(true, shift, true).is_ok(), "{key}, {shift}");
            }
        }
        let pressed = |key| keystroke(key, true, true, false, false);
        let recorded = |key| Hotkey::from_keystroke_on(&pressed(key), keyboard);
        assert_eq!(recorded("q"), Err(Refusal::Unusable));
        assert_eq!(
            recorded("v").map(|it| it.to_string()),
            Ok("Ctrl+Alt+V".to_owned())
        );
        for key in ["space", "home", "up", "f9"] {
            assert!(recorded(key).is_ok(), "{key}");
        }
    }

    fn check_turkish_labels(keyboard: &impl Keyboard) {
        // In the file on the left, on the button on the right.
        for (stored, label) in [
            ("Ctrl+Alt+[", "Ctrl+Alt+Ğ"),
            ("Ctrl+Alt+]", "Ctrl+Alt+Ü"),
            ("Ctrl+Alt+;", "Ctrl+Alt+Ş"),
            ("Ctrl+Alt+/", "Ctrl+Alt+Ö"),
            ("Ctrl+Alt+\\", "Ctrl+Alt+Ç"),
            ("Ctrl+Alt+'", "Ctrl+Alt+İ"),
            ("Ctrl+Alt+I", "Ctrl+Alt+I"),
            ("Alt+Shift+`", "Alt+Shift+\""),
            ("Ctrl+Shift+Win+.", "Ctrl+Shift+Win+."),
            ("Ctrl+Alt+V", "Ctrl+Alt+V"),
            ("Ctrl+7", "Ctrl+7"),
            ("F9", "F9"),
            // Nothing on this keyboard types anything with that one.
            ("Ctrl+=", "Ctrl+="),
        ] {
            let shortcut = Hotkey::parse(stored).expect("valid");
            assert_eq!(shortcut.label_on(keyboard), label);
            assert_eq!(shortcut.to_string(), stored, "stored as before");
        }
    }

    #[test]
    fn shows_what_is_printed_on_the_key() {
        check_turkish_labels(&TurkishQ);
    }

    #[test]
    fn a_letter_without_a_capital_is_shown_as_it_is() {
        /// The key next to the 0 on a German keyboard.
        struct SharpS;

        impl Keyboard for SharpS {
            fn character(&self, vk: u32) -> Option<char> {
                (vk == Key::LeftBracket.vk()).then_some('ß')
            }

            fn scan(&self, _: char) -> Option<(u32, bool)> {
                None
            }

            fn types_with_alt_gr(&self, _: u32, _: bool) -> bool {
                false
            }

            fn is_down(&self, _: u32) -> bool {
                false
            }
        }

        let shortcut = Hotkey::parse("Ctrl+[").expect("valid");
        assert_eq!(shortcut.label_on(&SharpS), "Ctrl+ß");
    }

    #[test]
    fn records_the_turkish_letter_that_was_pressed() {
        check_turkish_letters(&TurkishQ);
    }

    #[test]
    fn a_key_of_the_number_pad_is_not_taken_for_another_one() {
        check_number_pad(&TurkishQ);
    }

    #[test]
    fn a_shortcut_does_not_take_a_character_away_from_typing() {
        check_alt_gr(&TurkishQ);
        // Somebody who writes one into the settings file gets it.
        for shortcut in ["Ctrl+Alt+Q", "Ctrl+Alt+7", "Ctrl+Alt+Shift+A"] {
            let parsed = Hotkey::parse(shortcut).map(|it| it.to_string());
            assert_eq!(parsed.as_deref(), Some(shortcut));
        }
    }

    #[test]
    #[ignore = "needs a Turkish Q keyboard among the input languages of Windows"]
    fn a_real_turkish_keyboard_is_like_the_one_in_these_tests() {
        let real = installed_turkish_q().expect("installed");
        for vk in 0..=255 {
            let Some(key) = Key::from_vk(vk) else {
                continue;
            };
            if Key::SYMBOLS.contains(&key) {
                assert_eq!(real.character(vk), TurkishQ.character(vk), "{vk:#x}");
            }
            for shift in [false, true] {
                let types = real.types_with_alt_gr(vk, shift);
                assert_eq!(types, TurkishQ.types_with_alt_gr(vk, shift), "{key}");
            }
        }
        for ch in ['é', '/', '+', 'i', 'İ'] {
            assert_eq!(real.scan(ch), TurkishQ.scan(ch), "{ch}");
        }
        check_turkish_letters(&real);
        check_turkish_labels(&real);
        check_number_pad(&real);
        check_alt_gr(&real);
    }

    #[test]
    fn a_key_that_nobody_holds_is_still_recognized() {
        let pressed = keystroke("i", true, false, false, false);
        let found = Hotkey::from_keystroke_on(&pressed, &TurkishQ);
        assert_eq!(found.map(|it| it.key), Ok(Key::Letter(b'I')));
    }

    #[test]
    fn a_modifier_is_only_asked_for_if_it_would_help() {
        let refusal = |key, ctrl, alt, shift| {
            Hotkey::from_keystroke_on(&keystroke(key, ctrl, alt, shift, false), &|_: char| None)
                .err()
        };
        for shift in [false, true] {
            for key in ["v", "5", "space", "home"] {
                let missing = refusal(key, false, false, shift);
                assert_eq!(missing, Some(Refusal::NeedsModifier), "{key}");
                assert_eq!(refusal(key, true, false, shift), None, "{key}");
            }
            // No modifier makes a shortcut of these. The last one is a key
            // that no name is stored for.
            for key in ["enter", "tab", "backspace", "menu", "<"] {
                for ctrl in [false, true] {
                    let refused = refusal(key, ctrl, false, shift);
                    assert_eq!(refused, Some(Refusal::Unusable), "{key}");
                }
            }
        }
        // These belong to Windows.
        assert_eq!(refusal("f4", false, true, false), Some(Refusal::Unusable));
        assert_eq!(refusal("f12", false, false, false), Some(Refusal::Unusable));
        assert_eq!(refusal("f12", true, false, false), None);
        assert_eq!(refusal("f11", false, false, false), None);
        assert_eq!(
            refusal("delete", true, true, false),
            Some(Refusal::Unusable)
        );
    }

    #[test]
    fn win32_modifiers_always_include_no_repeat() {
        assert_eq!(Modifiers::default().to_win32(), MOD_NOREPEAT);
        let all = Modifiers {
            ctrl: true,
            alt: true,
            shift: true,
            win: true,
        };
        assert_eq!(
            all.to_win32(),
            MOD_NOREPEAT | MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN
        );
    }
}
