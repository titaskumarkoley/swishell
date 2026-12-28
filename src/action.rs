//! Everything that a key or the command palette can do, and the palette itself.

use crate::{app::*, editor::Editor, keys::Key, paint::*, store, theme::c as th, view::{BODY, SMALL}};
use std::{collections::HashMap, sync::Mutex};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Name in the settings file, title, standard keys, icon.
pub type Action = (&'static str, &'static str, &'static str, char);

pub const ACTIONS: &[Action] = &[
    ("palette", "Command palette", "Ctrl+Shift+P", '\u{E773}'),
    ("settings", "Settings", "Ctrl+Comma", '\u{E713}'),
    ("new_tab", "New tab", "Ctrl+Shift+T", '\u{E710}'),
    ("shell_menu", "New tab with another shell or server", "Ctrl+Shift+Space", '\u{E756}'),
    ("duplicate_tab", "Duplicate this tab", "Ctrl+Shift+D", '\u{E8C8}'),
    ("close_tab", "Close tab or pane", "Ctrl+Shift+W", '\u{E711}'),
    ("reopen_tab", "Open the last closed tab again", "Ctrl+Alt+T", '\u{E7A7}'),
    ("next_tab", "Next tab", "Ctrl+Tab", '\u{E72A}'),
    ("prev_tab", "Previous tab", "Ctrl+Shift+Tab", '\u{E72B}'),
    ("waiting_tab", "Go to the tab that needs you", "Ctrl+Shift+J", '\u{EA8F}'),
    ("rename_tab", "Rename tab", "Ctrl+Shift+R", '\u{E8AC}'),
    ("new_window", "New window", "Ctrl+Shift+N", '\u{E78B}'),
    ("fullscreen", "Full screen", "F11", '\u{E740}'),
    ("split_right", "Split: new pane on the right", "Shift+Alt+Plus", '\u{E89F}'),
    ("split_down", "Split: new pane below", "Shift+Alt+Minus", '\u{E90E}'),
    ("next_pane", "Next pane", "Ctrl+Shift+O", '\u{E7C4}'),
    ("unsplit", "Turn panes into single tabs", "", '\u{E8A7}'),
    ("broadcast", "Run commands in all panes at once", "Ctrl+Shift+B", '\u{E789}'),
    ("find", "Find in output", "Ctrl+Shift+F", '\u{E721}'),
    ("history", "Search earlier commands", "Ctrl+Shift+E", '\u{E81C}'),
    ("saved", "Saved commands", "Ctrl+Shift+S", '\u{E728}'),
    ("save_command", "Save a command", "", '\u{E734}'),
    ("copy", "Copy", "Ctrl+Shift+C", '\u{E8C8}'),
    ("paste", "Paste", "Ctrl+Shift+V", '\u{E77F}'),
    ("copy_output", "Copy output of the last command", "Ctrl+Shift+Alt+C", '\u{E8C8}'),
    ("copy_markdown", "Copy last command and output as Markdown", "Ctrl+Shift+M", '\u{E943}'),
    ("save_output", "Save output of the last command to a file", "", '\u{E74E}'),
    ("ask_assistant", "Ask the AI assistant about the last command", "Ctrl+Shift+A", '\u{E99A}'),
    ("clear", "Clear output", "Ctrl+Shift+K", '\u{E75C}'),
    ("open_folder", "Show this folder in Explorer", "", '\u{E838}'),
    ("upload", "Upload files to the server", "Ctrl+Shift+U", '\u{E898}'),
    ("download", "Download a file from the server", "", '\u{E896}'),
    ("edit_remote", "Edit a file of the server on this PC", "", '\u{E70F}'),
    ("add_server", "Add SSH connection", "", '\u{E710}'),
    ("hide_secrets", "Hide or show secrets on the screen", "Ctrl+Shift+H", '\u{ED1A}'),
    ("zoom_in", "Larger text", "Ctrl+Plus", '\u{E8A3}'),
    ("zoom_out", "Smaller text", "Ctrl+Minus", '\u{E71F}'),
    ("zoom_reset", "Normal text size", "Ctrl+0", '\u{E8D2}'),
];

pub fn find(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.0 == id)
}

/// Keys as people write them, such as `Ctrl+Shift+T`. Nothing for keys that only type.
pub fn chord(k: &Key) -> Option<String> {
    let vk = VIRTUAL_KEY(k.vk);
    let name = match vk {
        _ if (VK_A.0..=VK_Z.0).contains(&k.vk) || (VK_0.0..=VK_9.0).contains(&k.vk) => (k.vk as u8 as char).to_string(),
        _ if (VK_F1.0..=VK_F24.0).contains(&k.vk) => format!("F{}", k.vk - VK_F1.0 + 1),
        VK_NUMPAD0 => "0".into(),
        VK_OEM_PLUS | VK_ADD => "Plus".into(),
        VK_OEM_MINUS | VK_SUBTRACT => "Minus".into(),
        VK_OEM_COMMA => "Comma".into(),
        VK_OEM_PERIOD => "Period".into(),
        VK_OEM_1 => "Semicolon".into(),
        VK_OEM_2 => "Slash".into(),
        VK_OEM_3 => "Backquote".into(),
        VK_OEM_4 => "BracketLeft".into(),
        VK_OEM_5 => "Backslash".into(),
        VK_OEM_6 => "BracketRight".into(),
        VK_OEM_7 => "Quote".into(),
        VK_SPACE => "Space".into(),
        VK_TAB => "Tab".into(),
        VK_RETURN => "Enter".into(),
        VK_BACK => "Backspace".into(),
        VK_DELETE => "Delete".into(),
        VK_INSERT => "Insert".into(),
        VK_HOME => "Home".into(),
        VK_END => "End".into(),
        VK_PRIOR => "PageUp".into(),
        VK_NEXT => "PageDown".into(),
        VK_UP => "Up".into(),
        VK_DOWN => "Down".into(),
        VK_LEFT => "Left".into(),
        VK_RIGHT => "Right".into(),
        _ => return None,
    };
    // AltGr types characters such as @. Windows reports it as Ctrl+Alt.
    if !(k.ctrl || k.alt || name.starts_with('F') && name.len() > 1) || k.ctrl && k.types() {
        return None;
    }
    let mut s = String::new();
    for (on, t) in [(k.ctrl, "Ctrl+"), (k.shift, "Shift+"), (k.alt, "Alt+")] {
        if on {
            s += t;
        }
    }
    Some(s + &name)
}

/// The keys of an action: those of the user, or the standard ones.
pub fn keys_of(cfg: &store::Config, id: &str) -> String {
    cfg.keys.get(id).cloned().unwrap_or_else(|| find(id).map_or("", |a| a.2).into())
}

/// The action that a chord starts.
pub fn by_keys(cfg: &store::Config, chord: &str) -> Option<&'static str> {
    static MAP: Mutex<Option<(std::collections::BTreeMap<String, String>, HashMap<String, &'static str>)>> = Mutex::new(None);
    let mut m = MAP.lock().unwrap_or_else(|e| e.into_inner());
    if m.as_ref().is_none_or(|m| m.0 != cfg.keys) {
        // Own keys win over standard ones of another action.
        let mut all = HashMap::new();
        for own in [false, true] {
            for a in ACTIONS.iter().filter(|a| cfg.keys.contains_key(a.0) == own) {
                let k = keys_of(cfg, a.0);
                if !k.is_empty() {
                    all.insert(k, a.0);
                }
            }
        }
        *m = Some((cfg.keys.clone(), all));
    }
    m.as_ref().unwrap().1.get(chord).copied()
}

/// Entry of the palette: icon, title, what stands at the right, what it does.
#[derive(Clone)]
pub struct Entry {
    pub icon: char,
    pub label: String,
    pub note: String,
    pub act: Act,
}

pub struct Palette {
    pub ed: Editor,
    all: Vec<Entry>,
    pub items: Vec<Entry>,
    pub sel: usize,
    top: usize,
    pub ghost: &'static str,
}

/// How well an entry fits: all words must be there. Whole words come first, then beginnings of words.
fn score(e: &Entry, words: &[String]) -> Option<i32> {
    let (l, n) = (e.label.to_lowercase(), e.note.to_lowercase());
    words.iter().map(|w| {
        let place = |(i, m): (usize, &str)| match (l[..i].ends_with(char::is_alphanumeric), l[i + m.len()..].starts_with(char::is_alphanumeric)) { (false, false) => 0, (false, true) => 1, _ => 3 };
        l.match_indices(w.as_str()).map(place).min().or(n.contains(w.as_str()).then_some(5))
    }).sum()
}

impl Palette {
    pub fn new(all: Vec<Entry>, ghost: &'static str) -> Self {
        let mut p = Palette { ed: Editor::default(), all, items: vec![], sel: 0, top: 0, ghost };
        p.fill();
        p
    }

    pub fn fill(&mut self) {
        let words: Vec<String> = self.ed.text.to_lowercase().split_whitespace().map(|w| w.into()).collect();
        let mut v: Vec<(i32, &Entry)> = self.all.iter().filter_map(|e| Some((score(e, &words)?, e))).collect();
        v.sort_by_key(|x| x.0);
        self.items = v.into_iter().map(|x| x.1.clone()).collect();
        (self.sel, self.top) = (0, 0);
    }

    pub fn step(&mut self, by: isize) {
        let n = self.items.len() as isize;
        if n > 0 {
            let to = self.sel as isize + by;
            self.sel = if by.abs() == 1 { to.rem_euclid(n) } else { to.clamp(0, n - 1) } as usize;
        }
    }
}

impl App {
    /// Opens the palette with everything there is.
    pub fn open_palette(&mut self) {
        let entry = |icon, label: String, note: String, act| Entry { icon, label, note, act };
        let mut v: Vec<Entry> = ACTIONS.iter().filter(|a| a.0 != "palette" && self.can(a.0)).map(|a| entry(a.3, a.1.into(), crate::settings::pretty(&keys_of(&self.cfg, a.0)), Act::Do(a.0))).collect();
        for i in (0..self.tabs.len()).filter(|i| *i != self.at) {
            v.push(entry('\u{E8A7}', format!("Go to tab: {}", self.title(i)), String::new(), Act::GoTab(self.tabs[i].id)));
        }
        v.extend(self.servers.iter().map(|s| entry(SERVER_ICON, format!("Connect to {}", s.label()), s.at(), Act::Connect(s.clone()))));
        v.extend(self.shells().into_iter().map(|(n, k)| entry('\u{E756}', format!("New tab: {n}"), String::new(), Act::NewTab(k))));
        v.extend(self.snippets.iter().enumerate().map(|(i, s)| entry('\u{E728}', s.name.clone(), s.cmd.lines().next().unwrap_or("").into(), Act::Snippet(i))));
        v.extend(self.themes.iter().map(|t| entry('\u{E790}', format!("Theme: {}", t.name), if t.name == self.cfg.theme { "in use".into() } else { String::new() }, Act::Set("theme", t.name.clone().into()))));
        v.extend(crate::settings::PAGES.iter().map(|p| entry('\u{E713}', format!("Settings: {}", p.0), String::new(), Act::Page(p.0))));
        self.palette = Some(Palette::new(v, "What do you want to do?"));
    }

    /// Only the saved commands.
    pub fn open_saved(&mut self) {
        let mut v: Vec<Entry> = self.snippets.iter().enumerate().map(|(i, s)| Entry { icon: '\u{E728}', label: s.name.clone(), note: s.cmd.lines().next().unwrap_or("").into(), act: Act::Snippet(i) }).collect();
        v.push(Entry { icon: '\u{E710}', label: "Save a command".into(), note: String::new(), act: Act::Do("save_command") });
        self.palette = Some(Palette::new(v, "Search saved commands"));
    }

    pub fn palette_key(&mut self, k: &Key) {
        let Some(p) = &mut self.palette else { return };
        let vk = VIRTUAL_KEY(k.vk);
        match vk {
            VK_ESCAPE => self.palette = None,
            VK_DOWN | VK_TAB if !k.shift => p.step(1),
            VK_UP | VK_TAB => p.step(-1),
            VK_NEXT => p.step(8),
            VK_PRIOR => p.step(-8),
            VK_RETURN => self.choose_entry(),
            VK_V if k.ctrl => self.paste(),
            // The same keys close it again.
            _ if chord(k).is_some_and(|c| c == keys_of(&self.cfg, "palette")) => self.palette = None,
            _ => {
                if field_key(&mut p.ed, k) {
                    p.fill();
                }
            }
        }
    }

    pub fn choose_entry(&mut self) {
        if let Some(e) = self.palette.take().and_then(|p| p.items.get(p.sel).cloned()) {
            self.act(e.act);
        }
    }

    pub fn draw_palette(&mut self) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let Some(mut p) = self.palette.take() else { return };
        self.hits.clear();
        self.cv.tint(Rect::new(0, 0, self.cv.w, self.cv.h), th().back, 120);
        let (w, ih) = (s(640.0).min(self.cv.w - s(24.0)), s(36.0));
        let n = p.items.len().min(((self.cv.h - s(160.0)) / ih).clamp(1, 10) as usize);
        let r = Rect::new((self.cv.w - w) / 2, s(TITLE) + s(16.0), w, s(52.0) + (n.max(1) as i32) * ih + s(8.0));
        self.float(r);
        self.hits.push((r, Hit::Menu));
        let field = Rect::new(r.x + s(48.0), r.y + s(8.0), w - s(64.0), s(32.0));
        self.icon('\u{E721}', 16.0, Rect::new(r.x + s(16.0), field.y, s(20.0), field.h), th().grey);
        if p.ed.text.is_empty() {
            self.put(Font::Ui, BODY, p.ghost, field.x + s(4.0), field, th().faint);
        }
        self.field(&p.ed, field, BODY, Font::Ui, false, self.front);
        self.cv.fill(Rect::new(r.x + s(1.0), r.y + s(47.0), w - s(2.0), s(1.0).max(1)), th().line);
        if p.items.is_empty() {
            self.put(Font::Ui, BODY, "Nothing found", r.x + s(20.0), Rect::new(r.x, r.y + s(52.0), w, ih), th().grey);
        }
        p.top = p.top.min(p.sel).max((p.sel + 1).saturating_sub(n)).min(p.items.len() - n.min(p.items.len()));
        for i in 0..n {
            let e = &p.items[p.top + i];
            let on = p.top + i == p.sel;
            let b = Rect::new(r.x + s(4.0), r.y + s(52.0) + i as i32 * ih, w - s(8.0), ih);
            if on {
                self.cv.round(b, s(4.0), th().picked);
            }
            self.icon(e.icon, 14.0, Rect::new(b.x + s(14.0), b.y, s(16.0), ih), if on { th().white } else { th().grey });
            let label = self.f.fit(Font::Ui, BODY, &e.label, (w - s(64.0)) as f32);
            let end = self.put(Font::Ui, BODY, &label, b.x + s(44.0), b, if on { th().white } else { th().text });
            let room = b.r() - s(12.0) - end - s(20.0);
            if !e.note.is_empty() && matches!(e.act, Act::Do(_)) {
                let kw = self.caps(&e.note, None);
                if kw < room {
                    self.caps(&e.note, Some((b.r() - s(12.0) - kw, b)));
                }
            } else if !e.note.is_empty() && room > s(40.0) {
                let t = self.f.fit(Font::Ui, SMALL, &e.note, room as f32);
                let x = b.r() - s(12.0) - self.f.width(Font::Ui, SMALL, &t).ceil() as i32;
                self.put(Font::Ui, SMALL, &t, x, b, if on { th().text } else { th().grey });
            }
            self.hits.push((b, Hit::Choice(p.top + i)));
        }
        self.palette = Some(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(vk: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool, text: &str) -> Key {
        Key { vk: vk.0, ctrl, shift, alt, text: text.into(), ..Default::default() }
    }

    #[test]
    fn names_keys() {
        assert_eq!(chord(&key(VK_T, true, true, false, "\x14")).as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(chord(&key(VK_F11, false, false, false, "")).as_deref(), Some("F11"));
        assert_eq!(chord(&key(VK_F, false, false, false, "f")), None);
        assert_eq!(chord(&key(VK_Q, true, false, true, "@")), None);
        assert_eq!(chord(&key(VK_OEM_PLUS, false, true, true, "+")).as_deref(), Some("Shift+Alt+Plus"));
    }

    #[test]
    fn standard_keys_are_written_right_and_used_once() {
        let mut seen = std::collections::HashSet::new();
        for a in ACTIONS.iter().filter(|a| !a.2.is_empty()) {
            assert!(seen.insert(a.2), "{} twice", a.2);
            let mods: Vec<&str> = a.2.split('+').collect();
            let order: Vec<usize> = mods[..mods.len() - 1].iter().map(|m| ["Ctrl", "Shift", "Alt"].iter().position(|x| x == m).unwrap()).collect();
            assert!(order.is_sorted(), "{}", a.2);
        }
        let mut cfg = store::Config::default();
        assert_eq!(by_keys(&cfg, "Ctrl+Shift+T"), Some("new_tab"));
        cfg.keys.insert("find".into(), "Ctrl+Shift+T".into());
        cfg.keys.insert("clear".into(), String::new());
        assert_eq!((by_keys(&cfg, "Ctrl+Shift+T"), by_keys(&cfg, "Ctrl+Shift+F"), by_keys(&cfg, "Ctrl+Shift+K")), (Some("find"), None, None));
    }

    #[test]
    fn documentation_names_every_action() {
        let doc = include_str!("../docs/shortcuts.md");
        for a in ACTIONS {
            let keys = if a.2.is_empty() { String::new() } else { format!("`{}`", a.2.replace("Comma", ",").replace("Minus", "-")) };
            assert!(doc.contains(&format!("| {} | {keys} | `{}` |", a.1, a.0)), "{}", a.0);
        }
    }

    #[test]
    fn finds_entries() {
        let e = |l: &str, n: &str| Entry { icon: ' ', label: l.into(), note: n.into(), act: Act::Copy };
        let mut p = Palette::new(vec![e("Turn panes into single tabs", ""), e("New tab", "Ctrl+Shift+T"), e("Connect to web", "root@tab.example")], "");
        p.ed.insert("tab");
        p.fill();
        assert_eq!(p.items.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["New tab", "Turn panes into single tabs", "Connect to web"]);
        p.ed.insert(" new");
        p.fill();
        assert_eq!(p.items.len(), 1);
    }
}
