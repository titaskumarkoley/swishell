//! Colours: the built-in themes, themes from files, and the one in use.

use crate::{paint::{Rgb, mix}, store};
use serde::Deserialize;
use std::sync::atomic::{AtomicPtr, Ordering::SeqCst};

/// A theme as someone writes it down. Everything after `ansi` is worked out from the rest if it is missing.
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
struct Source {
    name: String,
    background: String,
    text: String,
    accent: String,
    /// The 16 colours of programs: black, red, green, yellow, blue, magenta, cyan, white, then the bright ones.
    ansi: Vec<String>,
    red: String,
    green: String,
    yellow: String,
    blue: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    pub back: Rgb,
    pub text: Rgb,
    /// Text that stands out.
    pub white: Rgb,
    pub grey: Rgb,
    pub faint: Rgb,
    pub line: Rgb,
    pub edge: Rgb,
    pub active: Rgb,
    pub card: Rgb,
    pub accent: Rgb,
    /// Text on the accent colour.
    pub on_accent: Rgb,
    pub picked: Rgb,
    pub red: Rgb,
    /// Behind the output of a failed command.
    pub fail: Rgb,
    pub green: Rgb,
    pub blue: Rgb,
    pub yellow: Rgb,
    pub orange: Rgb,
    pub ansi: [Rgb; 16],
}

/// Name, background, text, accent, 16 colours.
type Short = (&'static str, Rgb, Rgb, Rgb, [Rgb; 16]);

const BUILT_IN: &[Short] = &[
    ("Swishell Black", 0x000000, 0xE6E6E6, 0x18B0E8, [0x5C6066, 0xFF7B72, 0xA5F06B, 0xFFE28A, 0x8CC8FF, 0xF59BF0, 0x7FE6E0, 0xEDEDED, 0x8A8F96, 0xFFB0A8, 0xCDFAA8, 0xFFF0BC, 0xBDE0FF, 0xFFC0FB, 0xB4F5F0, 0xFFFFFF]),
    ("Swishell Night", 0x0E1318, 0xDCE3EA, 0x4CC2FF, [0x4A5560, 0xFF7F7A, 0x8FE388, 0xF5D67B, 0x7DBBFF, 0xD7A3FF, 0x6FDCD3, 0xD5DDE5, 0x74828F, 0xFFA5A0, 0xB3F0AD, 0xFFE7A8, 0xA9D3FF, 0xE8C5FF, 0x9DECE5, 0xFFFFFF]),
    ("Swishell Light", 0xFFFFFF, 0x1D2329, 0x0072B8, [0x24292F, 0xC4262E, 0x1A7F37, 0x8A5A00, 0x0A5FC4, 0x8B3FC4, 0x0B7377, 0x6A737D, 0x57606A, 0xA40E26, 0x116329, 0x6B4500, 0x0747A6, 0x6B2FA0, 0x085A5E, 0x4A535C]),
    ("Ember", 0x14100E, 0xEDE3DA, 0xFF8A3D, [0x5A4C44, 0xFF6B5E, 0xB5CF6B, 0xFFC35C, 0x8DB3D9, 0xE59AC0, 0x8CCFC0, 0xE6DACF, 0x8C7A6E, 0xFF9A8F, 0xD0E495, 0xFFDA97, 0xB3CEE9, 0xF2BDD8, 0xB3E3D8, 0xFFFFFF]),
    ("Moss", 0x0C120E, 0xDDE8DF, 0x5FD38D, [0x47564B, 0xF2777A, 0x7FD98B, 0xE8CF74, 0x7FB8E6, 0xCFA3E0, 0x6BD1BF, 0xD3DED5, 0x72857A, 0xF7A3A5, 0xA8E8B0, 0xF2E0A2, 0xAAD0F0, 0xE0C2EC, 0x9BE2D5, 0xFFFFFF]),
    ("High Contrast", 0x000000, 0xFFFFFF, 0x3FF2FF, [0x808080, 0xFF6A6A, 0x3FF23F, 0xFFFF00, 0x7FB2FF, 0xFF8CFF, 0x3FF2FF, 0xFFFFFF, 0xB0B0B0, 0xFF9C9C, 0x8CFF8C, 0xFFFF8C, 0xB2D1FF, 0xFFBDFF, 0x9CF9FF, 0xFFFFFF]),
    ("Catppuccin Mocha", 0x1E1E2E, 0xCDD6F4, 0x89B4FA, [0x45475A, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA, 0xF5C2E7, 0x94E2D5, 0xBAC2DE, 0x585B70, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA, 0xF5C2E7, 0x94E2D5, 0xA6ADC8]),
    ("Catppuccin Latte", 0xEFF1F5, 0x4C4F69, 0x1E66F5, [0x5C5F77, 0xD20F39, 0x40A02B, 0xDF8E1D, 0x1E66F5, 0xEA76CB, 0x179299, 0xACB0BE, 0x6C6F85, 0xD20F39, 0x40A02B, 0xDF8E1D, 0x1E66F5, 0xEA76CB, 0x179299, 0xBCC0CC]),
    ("Dracula", 0x282A36, 0xF8F8F2, 0xBD93F9, [0x21222C, 0xFF5555, 0x50FA7B, 0xF1FA8C, 0xBD93F9, 0xFF79C6, 0x8BE9FD, 0xF8F8F2, 0x6272A4, 0xFF6E6E, 0x69FF94, 0xFFFFA5, 0xD6ACFF, 0xFF92DF, 0xA4FFFF, 0xFFFFFF]),
    ("Gruvbox Dark", 0x282828, 0xEBDBB2, 0xFE8019, [0x282828, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0xA89984, 0x928374, 0xFB4934, 0xB8BB26, 0xFABD2F, 0x83A598, 0xD3869B, 0x8EC07C, 0xEBDBB2]),
    ("Nord", 0x2E3440, 0xD8DEE9, 0x88C0D0, [0x3B4252, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x88C0D0, 0xE5E9F0, 0x4C566A, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x8FBCBB, 0xECEFF4]),
    ("One Dark", 0x282C34, 0xABB2BF, 0x61AFEF, [0x282C34, 0xE06C75, 0x98C379, 0xE5C07B, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xABB2BF, 0x5C6370, 0xE06C75, 0x98C379, 0xE5C07B, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xFFFFFF]),
    ("Rosé Pine", 0x191724, 0xE0DEF4, 0xC4A7E7, [0x26233A, 0xEB6F92, 0x31748F, 0xF6C177, 0x9CCFD8, 0xC4A7E7, 0xEBBCBA, 0xE0DEF4, 0x6E6A86, 0xEB6F92, 0x31748F, 0xF6C177, 0x9CCFD8, 0xC4A7E7, 0xEBBCBA, 0xE0DEF4]),
    ("Solarized Dark", 0x002B36, 0x93A1A1, 0x268BD2, [0x073642, 0xDC322F, 0x859900, 0xB58900, 0x268BD2, 0xD33682, 0x2AA198, 0xEEE8D5, 0x586E75, 0xCB4B16, 0x859900, 0xB58900, 0x839496, 0x6C71C4, 0x93A1A1, 0xFDF6E3]),
    ("Solarized Light", 0xFDF6E3, 0x586E75, 0x268BD2, [0x073642, 0xDC322F, 0x859900, 0xB58900, 0x268BD2, 0xD33682, 0x2AA198, 0x93A1A1, 0x002B36, 0xCB4B16, 0x586E75, 0x657B83, 0x839496, 0x6C71C4, 0x93A1A1, 0x586E75]),
    ("Tokyo Night", 0x1A1B26, 0xC0CAF5, 0x7AA2F7, [0x15161E, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xA9B1D6, 0x414868, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xC0CAF5]),
];

/// Brightness from 0 to 1, as eyes see it. Close enough to WCAG and cheap enough for every letter.
pub fn light(c: Rgb) -> f32 {
    let v = |s: u32| { let x = (c >> s & 0xff) as f32 / 255.0; x * x * (0.8 + 0.2 * x) };
    0.2126 * v(16) + 0.7152 * v(8) + 0.0722 * v(0)
}

/// How well one colour can be read on the other: 1 is not at all, 21 is black on white.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}

/// Black or white, whatever is easier to read on `c`.
pub fn on(c: Rgb) -> Rgb {
    if contrast(0x000000, c) >= contrast(0xFFFFFF, c) { 0x000000 } else { 0xFFFFFF }
}

/// Moves `c` towards black or white until it can be read on `back`.
pub fn readable(c: Rgb, back: Rgb, least: f32) -> Rgb {
    if contrast(c, back) >= least {
        return c;
    }
    let to = if light(back) < 0.18 { 0xFFFFFF } else { 0x000000 };
    (1..=8).map(|i| mix(c, to, i * 32)).find(|m| contrast(*m, back) >= least).unwrap_or(to)
}

impl Theme {
    fn new(name: &str, back: Rgb, text: Rgb, accent: Rgb, ansi: [Rgb; 16]) -> Self {
        let dark = light(back) < 0.18;
        // The least of the text colour that still gives this contrast.
        let tone = |least: f32| (1..=16).map(|i| mix(back, text, i * 16)).find(|c| contrast(*c, back) >= least).unwrap_or(text);
        let step = |a: u32| mix(back, text, a);
        let signal = |i: usize| readable(if dark { ansi[i + 8] } else { ansi[i] }, back, 4.5);
        let red = readable(ansi[1], back, 4.5);
        Theme {
            name: name.into(), dark, back, text, accent, ansi, red,
            white: if dark { mix(text, 0xFFFFFF, 200) } else { mix(text, 0x000000, 200) },
            grey: tone(6.0), faint: tone(4.2), line: step(if dark { 30 } else { 34 }), edge: step(if dark { 56 } else { 62 }), active: step(if dark { 28 } else { 22 }), card: step(if dark { 15 } else { 10 }),
            on_accent: on(accent),
            picked: mix(back, accent, 88), fail: mix(back, red, 26), green: signal(2), blue: signal(4), yellow: signal(3), orange: readable(0xFFA94D, back, 3.0),
        }
    }

    fn from(s: &Source) -> Result<Self, String> {
        let hex = |t: &str| t.trim().strip_prefix('#').filter(|t| t.len() == 6).and_then(|t| Rgb::from_str_radix(t, 16).ok()).ok_or(format!("\"{t}\" is not a colour such as #18B0E8"));
        if s.ansi.len() != 16 {
            return Err(format!("\"ansi\" needs 16 colours, not {}", s.ansi.len()));
        }
        let mut ansi = [0; 16];
        for (a, t) in ansi.iter_mut().zip(&s.ansi) {
            *a = hex(t)?;
        }
        let mut t = Theme::new(&s.name, hex(&s.background)?, hex(&s.text)?, hex(&s.accent)?, ansi);
        for (to, from) in [(&mut t.red, &s.red), (&mut t.green, &s.green), (&mut t.yellow, &s.yellow), (&mut t.blue, &s.blue)] {
            if !from.is_empty() {
                *to = hex(from)?;
            }
        }
        Ok(t)
    }

    /// With another accent colour.
    pub fn accented(mut self, accent: Rgb) -> Self {
        let t = Theme::new(&self.name, self.back, self.text, accent, self.ansi);
        (self.accent, self.on_accent, self.picked) = (t.accent, t.on_accent, t.picked);
        self
    }
}

/// All themes: the built-in ones, then those from `themes\*.json` in Swishell's folder. Also says which files are wrong.
pub fn all() -> (Vec<Theme>, Vec<String>) {
    let mut v: Vec<Theme> = BUILT_IN.iter().map(|t| Theme::new(t.0, t.1, t.2, t.3, t.4)).collect();
    let mut bad = vec![];
    let mut files: Vec<_> = std::fs::read_dir(store::folder().join("themes")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))).collect();
    files.sort();
    for p in files {
        let file = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let t = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Source>(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string()));
        match t.and_then(|mut s| {
            if s.name.trim().is_empty() {
                s.name = file.clone();
            }
            Theme::from(&s)
        }) {
            // A file may replace a built-in theme of the same name.
            Ok(t) => match v.iter_mut().find(|x| x.name == t.name) {
                Some(x) => *x = t,
                None => v.push(t),
            },
            Err(e) => bad.push(format!("{file}.json: {e}")),
        }
    }
    (v, bad)
}

/// An example for the folder of own themes.
pub const EXAMPLE: &str = r##"{
  "name": "My theme",
  "background": "#101418",
  "text": "#E0E6EC",
  "accent": "#18B0E8",
  "ansi": [
    "#5C6066", "#FF7B72", "#A5F06B", "#FFE28A", "#8CC8FF", "#F59BF0", "#7FE6E0", "#EDEDED",
    "#8A8F96", "#FFB0A8", "#CDFAA8", "#FFF0BC", "#BDE0FF", "#FFC0FB", "#B4F5F0", "#FFFFFF"
  ]
}
"##;

static NOW: AtomicPtr<Theme> = AtomicPtr::new(std::ptr::null_mut());

/// The theme in use.
#[inline]
pub fn c() -> &'static Theme {
    let p = NOW.load(SeqCst);
    if p.is_null() {
        let t = BUILT_IN[0];
        set(Theme::new(t.0, t.1, t.2, t.3, t.4));
        return c();
    }
    // A theme is never freed, so this stays valid.
    unsafe { &*p }
}

/// ponytail: each change of the theme leaves a few hundred bytes behind. People do not change it often enough to matter.
pub fn set(t: Theme) {
    if NOW.load(SeqCst).is_null() || *c() != t {
        NOW.store(Box::into_raw(Box::new(t)), SeqCst);
    }
}

/// Windows is set to dark apps.
pub fn windows_dark() -> bool {
    use windows::{Win32::System::Registry::*, core::w};
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) };
    r.is_err() || v == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_can_be_read() {
        for t in all().0 {
            for (what, c, least) in [("text", t.text, 4.0), ("grey", t.grey, 4.0), ("faint", t.faint, 3.4), ("red", t.red, 3.6), ("green", t.green, 3.6), ("yellow", t.yellow, 3.6), ("blue", t.blue, 3.6)] {
                assert!(contrast(c, t.back) >= least, "{}: {what} {c:06X} has contrast {:.1}", t.name, contrast(c, t.back));
            }
            assert!(contrast(t.on_accent, t.accent) >= 4.0 && contrast(t.white, t.picked) >= 4.0, "{}", t.name);
        }
    }

    #[test]
    fn reads_theme_files() {
        let s: Source = serde_json::from_str(EXAMPLE).unwrap();
        assert_eq!(Theme::from(&s).unwrap().accent, 0x18B0E8);
        assert!(Theme::from(&Source { text: "red".into(), ..s.clone() }).unwrap_err().contains("not a colour"));
        assert!(Theme::from(&Source { ansi: vec![], ..s }).unwrap_err().contains("16"));
        assert_eq!(readable(0x101010, 0x000000, 4.5) & 0xff, readable(0x101010, 0x000000, 4.5) >> 16);
        assert!((contrast(0, 0xFFFFFF) - 21.0).abs() < 0.1);
    }
}
