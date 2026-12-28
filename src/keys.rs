//! Keys and mouse in the form that terminal programs expect.

use vt::term::TermMode;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Debug, Default)]
pub struct Key {
    pub vk: u16,
    pub scan: u16,
    /// What the key types, if anything.
    pub text: String,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Windows' own flags for modifiers and locks, as in its console records.
    pub state: u32,
    pub up: bool,
}

impl Key {
    /// True if the key types a visible character, also with AltGr.
    pub fn types(&self) -> bool {
        !self.up && !self.text.is_empty() && !self.text.starts_with(|c: char| c.is_control()) && (self.ctrl == self.alt)
    }
    pub fn is(&self, vk: VIRTUAL_KEY) -> bool {
        self.vk == vk.0
    }

    /// Windows' own key format (mode 9001). The console turns it into whatever the program asked for.
    pub fn record(&self) -> String {
        let mut units = [0; 2];
        let u = self.text.chars().next().map_or(0, |c| c.encode_utf16(&mut units)[0]);
        if self.text.chars().count() > 1 || self.text.chars().next().is_some_and(|c| c as u32 > 0xFFFF) {
            return if self.up { String::new() } else { self.text.clone() };
        }
        format!("\x1b[{};{};{};{};{};1_", self.vk, self.scan, u, !self.up as u8, self.state)
    }

    /// The extended form (`CSI u`), for programs that ask for it. It tells `Shift+Enter` from `Enter`.
    pub fn extended(&self, mode: TermMode) -> String {
        let (all, events) = (mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC), mode.contains(TermMode::REPORT_EVENT_TYPES));
        let (vk, m) = (VIRTUAL_KEY(self.vk), 1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8);
        let simple = matches!(vk, VK_RETURN | VK_TAB | VK_BACK);
        if self.up && !(events && (all || !simple)) || matches!(vk, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_CAPITAL | VK_NUMLOCK) {
            return String::new();
        }
        let up = if self.up { ":3" } else { "" };
        let letter = |c: char| if m > 1 || self.up { format!("\x1b[1;{m}{up}{c}") } else { format!("\x1b[{c}") };
        let tilde = |n: u8| if m > 1 || self.up { format!("\x1b[{n};{m}{up}~") } else { format!("\x1b[{n}~") };
        let code = match vk {
            VK_UP => return letter('A'),
            VK_DOWN => return letter('B'),
            VK_RIGHT => return letter('C'),
            VK_LEFT => return letter('D'),
            VK_HOME => return letter('H'),
            VK_END => return letter('F'),
            VK_INSERT => return tilde(2),
            VK_DELETE => return tilde(3),
            VK_PRIOR => return tilde(5),
            VK_NEXT => return tilde(6),
            VK_F3 => return tilde(13),
            VK_F1 | VK_F2 | VK_F4 => return letter((b'P' + (self.vk - VK_F1.0) as u8) as char),
            VK_F5 => return tilde(15),
            VK_F6 | VK_F7 | VK_F8 | VK_F9 | VK_F10 => return tilde(17 + (self.vk - VK_F6.0) as u8),
            VK_F11 => return tilde(23),
            VK_F12 => return tilde(24),
            VK_ESCAPE => 27,
            VK_RETURN => 13,
            VK_TAB => 9,
            VK_BACK => 127,
            _ => {
                let c = unsafe { MapVirtualKeyW(self.vk as u32, MAPVK_VK_TO_CHAR) } & 0x7FFF;
                char::from_u32(c).filter(|c| *c >= ' ').map_or(0, |c| c.to_ascii_lowercase() as u32)
            }
        };
        // Text stays text, unless the program wants every key as a code.
        let text = self.types();
        if !all && (text || simple && m == 1) || code == 0 {
            return match vk { _ if self.up => String::new(), VK_BACK => "\x7f".into(), _ => self.text.clone() };
        }
        let mut o = format!("\x1b[{code}");
        let first = self.text.chars().next().map_or(0, |c| c as u32);
        if mode.contains(TermMode::REPORT_ALTERNATE_KEYS) && self.shift && text && first != code {
            o += &format!(":{first}");
        }
        let said = if mode.contains(TermMode::REPORT_ASSOCIATED_TEXT) && text { format!(";{first}") } else { String::new() };
        if m > 1 || self.up || !said.is_empty() {
            o += &format!(";{m}{up}{said}");
        }
        o + "u"
    }

    /// The classic form, for a console that does not know mode 9001.
    pub fn classic(&self, app: bool) -> String {
        if self.up {
            return String::new();
        }
        let m = 1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8;
        let letter = |c: char| if m > 1 { format!("\x1b[1;{m}{c}") } else if app && "ABCDHF".contains(c) { format!("\x1bO{c}") } else { format!("\x1b[{c}") };
        let tilde = |n: u8| if m > 1 { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") };
        match VIRTUAL_KEY(self.vk) {
            VK_UP => letter('A'),
            VK_DOWN => letter('B'),
            VK_RIGHT => letter('C'),
            VK_LEFT => letter('D'),
            VK_HOME => letter('H'),
            VK_END => letter('F'),
            VK_INSERT => tilde(2),
            VK_DELETE => tilde(3),
            VK_PRIOR => tilde(5),
            VK_NEXT => tilde(6),
            VK_F1 | VK_F2 | VK_F3 | VK_F4 if m == 1 => format!("\x1bO{}", (b'P' + (self.vk - VK_F1.0) as u8) as char),
            VK_F1 | VK_F2 | VK_F3 | VK_F4 => letter((b'P' + (self.vk - VK_F1.0) as u8) as char),
            VK_F5 => tilde(15),
            VK_F6 | VK_F7 | VK_F8 | VK_F9 | VK_F10 => tilde(17 + (self.vk - VK_F6.0) as u8),
            VK_F11 => tilde(23),
            VK_F12 => tilde(24),
            VK_TAB if self.shift => "\x1b[Z".into(),
            VK_BACK => if self.ctrl { "\x08".into() } else { "\x7f".into() },
            _ if self.alt && !self.ctrl => format!("\x1b{}", self.text),
            _ => self.text.clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Down,
    Up,
    Move,
}

/// A mouse event for a program. `button`: 0 left, 1 middle, 2 right, 3 none, 64 wheel up, 65 wheel down.
pub fn mouse(mode: TermMode, press: Press, button: u8, col: usize, row: usize, (shift, alt, ctrl): (bool, bool, bool)) -> Option<Vec<u8>> {
    if press == Press::Move && !(mode.contains(TermMode::MOUSE_MOTION) || mode.contains(TermMode::MOUSE_DRAG) && button != 3) || !mode.intersects(TermMode::MOUSE_MODE) {
        return None;
    }
    let b = button + 4 * shift as u8 + 8 * alt as u8 + 16 * ctrl as u8 + 32 * (press == Press::Move) as u8;
    if mode.contains(TermMode::SGR_MOUSE) {
        return Some(format!("\x1b[<{b};{};{}{}", col + 1, row + 1, if press == Press::Up { 'm' } else { 'M' }).into_bytes());
    }
    let b = if press == Press::Up { b | 3 } else { b };
    (col < 223 && row < 223).then(|| vec![0x1b, b'[', b'M', 32 + b, 33 + col as u8, 33 + row as u8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_forms() {
        let k = Key { vk: VK_RETURN.0, scan: 28, text: "\r".into(), shift: true, state: 16, ..Default::default() };
        assert_eq!(k.record(), "\x1b[13;28;13;1;16;1_");
        let up = Key { up: true, ..k };
        assert_eq!((up.record().as_str(), up.classic(false).as_str()), ("\x1b[13;28;13;0;16;1_", ""));
        let a = |vk: VIRTUAL_KEY, ctrl, shift| Key { vk: vk.0, ctrl, shift, ..Default::default() };
        assert_eq!(a(VK_UP, false, false).classic(true), "\x1bOA");
        assert_eq!(a(VK_LEFT, true, false).classic(true), "\x1b[1;5D");
        assert_eq!(a(VK_F5, false, true).classic(false), "\x1b[15;2~");
        assert_eq!(a(VK_F12, false, false).classic(false), "\x1b[24~");
        assert!(Key { text: "€".into(), ctrl: true, alt: true, ..Default::default() }.types());
        assert!(!Key { text: "\x03".into(), ctrl: true, ..Default::default() }.types());
        assert_eq!(Key { text: "🚀".into(), ..Default::default() }.record(), "🚀");
    }

    #[test]
    fn mouse_forms() {
        let none = (false, false, false);
        let all = TermMode::MOUSE_MOTION | TermMode::SGR_MOUSE;
        assert_eq!(mouse(all, Press::Down, 0, 4, 2, none).unwrap(), b"\x1b[<0;5;3M");
        assert_eq!(mouse(all, Press::Up, 2, 0, 0, (true, false, false)).unwrap(), b"\x1b[<6;1;1m");
        assert_eq!(mouse(all, Press::Move, 3, 9, 9, none).unwrap(), b"\x1b[<35;10;10M");
        assert_eq!(mouse(TermMode::MOUSE_REPORT_CLICK, Press::Move, 0, 1, 1, none), None);
        assert_eq!(mouse(TermMode::MOUSE_REPORT_CLICK, Press::Down, 64, 1, 1, none).unwrap(), [27, b'[', b'M', 96, 34, 34]);
        assert_eq!(mouse(TermMode::NONE, Press::Down, 0, 1, 1, none), None);
    }

    #[test]
    fn extended_keys() {
        let k = |vk: VIRTUAL_KEY, text: &str, mods: u8, up: bool| Key { vk: vk.0, text: text.into(), shift: mods & 1 != 0, alt: mods & 2 != 0, ctrl: mods & 4 != 0, up, ..Default::default() };
        let one = TermMode::DISAMBIGUATE_ESC_CODES;
        assert_eq!(k(VK_RETURN, "\r", 0, false).extended(one), "\r");
        assert_eq!(k(VK_RETURN, "\r", 1, false).extended(one), "\x1b[13;2u");
        assert_eq!(k(VK_ESCAPE, "\x1b", 0, false).extended(one), "\x1b[27u");
        assert_eq!(k(VK_C, "\x03", 4, false).extended(one), "\x1b[99;5u");
        assert_eq!(k(VK_V, "v", 2, false).extended(one), "\x1b[118;3u");
        assert_eq!(k(VK_A, "A", 1, false).extended(one), "A");
        assert_eq!(k(VK_Q, "@", 6, false).extended(one), "@");
        assert_eq!(k(VK_UP, "", 4, false).extended(one), "\x1b[1;5A");
        assert_eq!(k(VK_A, "", 0, true).extended(one), "");
        let all = one | TermMode::REPORT_EVENT_TYPES | TermMode::REPORT_ALL_KEYS_AS_ESC | TermMode::REPORT_ASSOCIATED_TEXT;
        assert_eq!(k(VK_A, "a", 0, false).extended(all), "\x1b[97;1;97u");
        assert_eq!(k(VK_RETURN, "", 0, true).extended(all), "\x1b[13;1:3u");
    }
}
