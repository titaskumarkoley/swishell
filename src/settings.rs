//! The settings page. Each page is a list of rows, and each control in a row says what it does with an `Act`.

use crate::{
    action::{self, ACTIONS},
    app::*,
    editor::Editor,
    keys::Key,
    paint::*,
    store,
    theme::{Theme, c as th},
    view::{BODY, SMALL, words},
};
use serde_json::{Value, json};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Name and icon.
pub const PAGES: &[(&str, char)] = &[
    ("General", '\u{E713}'),
    ("Appearance", '\u{E790}'),
    ("Shells", '\u{E756}'),
    ("SSH", SERVER_ICON),
    ("Shortcuts", '\u{E765}'),
    ("Saved commands", '\u{E728}'),
    ("Notifications", '\u{EA8F}'),
    ("AI assistant", '\u{E99A}'),
    ("Privacy", '\u{E72E}'),
    ("About", '\u{E946}'),
];

/// Address of the project, from `repository` in Cargo.toml. Empty hides everything that leads there.
pub const PROJECT: &str = env!("CARGO_PKG_REPOSITORY");

/// Name and email address of the developer, from `authors` in Cargo.toml.
pub fn developer() -> (&'static str, &'static str) {
    env!("CARGO_PKG_AUTHORS").trim_end_matches('>').split_once(" <").unwrap_or((env!("CARGO_PKG_AUTHORS"), ""))
}

/// Texts that come with Swishell.
const TEXTS: &[(&str, &str)] = &[
    ("License", include_str!("../LICENSE")),
    ("Terms of use", include_str!("../TERMS.md")),
    ("Privacy policy", include_str!("../PRIVACY.md")),
    ("Third-party notices", include_str!("../THIRD-PARTY.md")),
    ("What is new", include_str!("../CHANGELOG.md")),
];

const ACCENTS: &[u32] = &[0x18B0E8, 0x4C8DFF, 0x9B7BFF, 0xE66BD0, 0xFF6B6B, 0xFF9F43, 0xF2C94C, 0x5FD38D, 0x35D0BA];

#[derive(Default)]
pub struct Settings {
    page: usize,
    scroll: i32,
    /// Height of everything on the page, and of the part that can be seen.
    total: i32,
    tall: i32,
    /// First control of the page itself, after the list of pages.
    start: usize,
    thumb: Rect,
    /// Control that the keyboard has reached.
    focus: Option<usize>,
    /// The focus has moved, so the page has to follow it.
    follow: bool,
    find: Editor,
    /// Field that is being edited. `find` is the search.
    field: Option<(&'static str, Editor)>,
    /// Waits for keys for this action.
    record: Option<&'static str>,
    text: Option<Text>,
}

struct Text {
    name: &'static str,
    cols: usize,
    /// 0 text, 1 heading.
    lines: Vec<(u8, String)>,
}

impl Settings {
    pub fn at(page: &str) -> Self {
        Settings { page: PAGES.iter().position(|p| p.0 == page).unwrap_or(0), ..Default::default() }
    }

    pub fn scroll(&mut self, by: i32) {
        self.scroll = (self.scroll + by).clamp(0, (self.total - self.tall).max(0));
    }

    /// Moves the scroll bar by `by` pixels.
    pub fn drag(&mut self, by: i32, _: i32) {
        let track = (self.tall - self.thumb.h).max(1);
        self.scroll(by * (self.total - self.tall).max(0) / track);
    }
}

enum Control {
    Switch(bool, Act),
    /// Text, main button or not.
    Button(String, bool, Act),
    /// Two choices side by side: text, chosen or not.
    Parts(Vec<(String, bool, Act)>),
    /// The present choice. A click shows all of them.
    Drop(String, Act),
    /// Number with buttons for less and more.
    Step(Act, String, Act),
    /// Keys, whether new ones are being waited for, and what a click does.
    Keys(String, bool, Option<Act>),
    /// Setting, value, grey text while it is empty, width.
    Field(&'static str, String, &'static str, f32),
    Icon(char, Act),
    Label(String),
    Colour(Option<Rgb>, bool, Act),
}

enum Row {
    Head(String),
    Note(String),
    Item(String, String, Vec<Control>),
    /// Leads somewhere else: name, note, icon at the right end.
    Link(String, String, char, Act),
    Themes(&'static str),
    /// Name, logo and version.
    About,
}

/// Leads to another page of Swishell, or out of it.
const NEXT: char = '\u{E76C}';
const OUT: char = '\u{E8A7}';
const PRESS: &str = "Press the keys";

use Control::*;

fn button(t: &str, a: Act) -> Control {
    Button(t.into(), false, a)
}

impl App {
    fn rows(&self, page: &str) -> Vec<Row> {
        let c = &self.cfg;
        let head = |t: &str| Row::Head(t.into());
        let note = |t: &str| Row::Note(t.into());
        let item = |l: &str, n: &str, v: Vec<Control>| Row::Item(l.into(), n.into(), v);
        let switch = |l: &str, n: &str, k: &'static str, on: bool| Row::Item(l.into(), n.into(), vec![Switch(on, Act::Set(k, json!(!on)))]);
        let choice = |l: &str, n: &str, k: &'static str, now: &str, all: &[(&str, &str)]| Row::Item(l.into(), n.into(), if all.len() < 3 {
            vec![Parts(all.iter().map(|(v, t)| (t.to_string(), *v == now, Act::Set(k, json!(v)))).collect())]
        } else {
            vec![Drop(all.iter().find(|a| a.0 == now).map_or(now, |a| a.1).into(), Act::List(all.iter().map(|(v, t)| (if *v == now { '\u{E73E}' } else { ' ' }, t.to_string(), Act::Set(k, json!(v)))).collect()))]
        });
        let number = |l: &str, n: &str, k: &'static str, now: f64, by: f64, t: String| {
            let to = |v: f64| Act::Set(k, json!((v * 100.0).round() / 100.0));
            Row::Item(l.into(), n.into(), vec![Step(to(now - by), t, to(now + by))])
        };
        let link = |l: &str, n: &str, icon: char, a: Act| Row::Link(l.into(), n.into(), icon, a);
        match page {
            "General" => vec![
                item("Shell for new tabs", "", {
                    let now = self.default_kind();
                    vec![Drop(now.name().into(), Act::List(self.shells().into_iter().map(|(n, k)| (if k == now { '\u{E73E}' } else { ' ' }, n, Act::Set("shell", json!(k.id())))).collect()))]
                }),
                item("Start folder", "Where new tabs begin", vec![Field("start_folder", c.start_folder.clone(), "Home folder", 230.0), button("Browse", Act::Choose("start_folder"))]),
                switch("Open the last tabs again", "At the next start, the tabs of the last window come back in their folders", "restore", c.restore),
                switch("Ask before closing a running program", "", "confirm_close", c.confirm_close),
                item("Show or hide Swishell from anywhere", "These keys work in all of Windows", self.keys_control("hotkey", &c.hotkey, false)),
                head("Copy and paste"),
                switch("Copy as soon as text is selected", "", "copy_on_select", c.copy_on_select),
                choice("Right click in the output", "", "right_click", &c.right_click, &[("menu", "Menu"), ("paste", "Paste")]),
                switch("Ask before pasting several lines", "Only where a program would run each line at once", "warn_paste", c.warn_paste),
                head("Output and files"),
                item("Lines kept for each command", "Older lines are removed first", vec![Field("kept_lines", c.kept_lines.to_string(), "", 90.0)]),
                item("Editor", "Opens files when you hold Ctrl and click a name such as src/main.rs:12", vec![Field("editor", c.editor.clone(), "VS Code, or Notepad", 230.0)]),
                head("Windows"),
                item("\"Open in Swishell\" in Explorer", "In the menu of folders. On Windows 11 it is under \"Show more options\".", vec![if crate::install::in_explorer() { button("Remove", Act::Press("explorer_remove")) } else { button("Add", Act::Press("explorer_add")) }]),
                head("Settings file"),
                item("settings.json", "The same settings as a file. Changes count as soon as you come back to Swishell.", vec![button("Open", Act::Press("settings_file")), button("Folder", Act::Press("settings_folder"))]),
                item("Start over", "Puts all settings back. Saved servers, commands and history stay.", vec![button("Reset settings", Act::Press("reset"))]),
            ],
            "Appearance" => {
                let mut v = vec![Row::Themes("theme")];
                v.push(switch("Follow Windows", "Uses the light theme below while Windows is set to light apps", "follow_windows", c.follow_windows));
                if c.follow_windows {
                    v.push(Row::Themes("light_theme"));
                }
                let mut dots = vec![Colour(None, c.accent.is_empty(), Act::Set("accent", json!("")))];
                dots.extend(ACCENTS.iter().map(|a| { let t = format!("#{a:06X}"); Colour(Some(*a), c.accent == t, Act::Set("accent", json!(t))) }));
                dots.push(Field("accent", c.accent.clone(), "#RRGGBB", 88.0));
                v.extend([
                    item("Accent colour", "The first one belongs to the theme", dots),
                    item("Own themes", "One JSON file for each theme, in the folder \"themes\"", vec![button("New theme", Act::Press("new_theme")), button("Read again", Act::Press("themes"))]),
                    head("Text"),
                    item("Font", "All fixed-width fonts of this PC", vec![Drop(c.font.clone(), Act::Choose("font"))]),
                    number("Text size", "", "font_size", c.font_size as f64, 1.0, format!("{}", c.font_size)),
                    number("Line height", "", "line_height", c.line_height as f64, 0.05, format!("{:.2}", c.line_height)),
                    switch("Lift colours that are hard to read", "Some programs use colours that vanish on the background", "readable", c.readable),
                    head("Window"),
                    choice("Cursor", "Shape in the input box", "cursor", &c.cursor, &[("beam", "Beam"), ("block", "Block"), ("underline", "Underline")]),
                    switch("Compact blocks", "Less space around commands", "compact", c.compact),
                    number("Opacity", "", "opacity", c.opacity as f64, 5.0, format!("{} %", c.opacity)),
                ]);
                v
            }
            "Shells" => {
                let mut v = vec![note("Blocks, autocomplete and history work in PowerShell, Git Bash, Bash in WSL and on servers with Bash 4.4 or newer. Everything else runs as an ordinary terminal.")];
                v.extend(self.shells().into_iter().map(|(n, k)| {
                    let mut b = vec![if k.id() == self.default_kind().id() { Label("Default".into()) } else { button("Make default", Act::Set("shell", json!(k.id()))) }];
                    let own = c.shells.iter().position(|s| Kind::Own(s.clone()) == k);
                    b.extend(own.map(|i| Icon('\u{E74D}', Act::RemoveShell(i))));
                    b.push(button("Open", Act::NewTab(k)));
                    Row::Item(n, own.map_or(String::new(), |i| c.shells[i].command.clone()), b)
                }));
                v.push(item("Other shell or program", "For example nu, fish or a database console", vec![button("Add", Act::Press("add_shell"))]));
                v
            }
            "SSH" => {
                let mut v = vec![item("Connections", "Passwords are kept in Windows Credential Manager, not in a file", vec![button("Import from ~/.ssh/config", Act::Press("import")), Button("Add".into(), true, Act::AddServer)])];
                v.extend(self.servers.iter().map(|s| Row::Item(s.label().into(), format!("{}{}{}", s.at(), if s.port == 22 { String::new() } else { format!(":{}", s.port) }, if s.important { "  ·  important" } else { "" }), vec![
                    Icon(if s.important { '\u{EB4B}' } else { '\u{E7C1}' }, Act::Important(s.clone())), Icon('\u{E70F}', Act::Edit(s.clone())), Icon('\u{E74D}', Act::Remove(s.clone())), button("Connect", Act::Connect(s.clone())),
                ])));
                if !self.servers.is_empty() {
                    v.push(note("The flag marks an important server. Its tab is red, and commands that destroy something need a yes."));
                }
                v.extend([
                    head("Safety"),
                    choice("Ask before destructive commands", "Such as rm -rf, kubectl delete, git push --force or DROP TABLE", "guard", &c.guard, &[("important", "Important servers"), ("servers", "All servers"), ("everywhere", "Everywhere"), ("never", "Never")]),
                    head("Behaviour"),
                    switch("Connect again after a lost connection", "Goes back to the same folder. Programs that ran there have ended.", "reconnect", c.reconnect),
                    choice("Blocks after a typed ssh", "Swishell types one line into the shell of the server. Nothing is stored there.", "remote_blocks", &c.remote_blocks, &[("ask", "Ask"), ("always", "Always")]),
                ]);
                v
            }
            "Shortcuts" => {
                let mut v = vec![note("Click on the keys to change them. Backspace turns a shortcut off.")];
                v.extend(ACTIONS.iter().map(|a| Row::Item(a.1.into(), String::new(), self.keys_control(a.0, &action::keys_of(c, a.0), c.keys.contains_key(a.0)))));
                v.push(head("Fixed keys"));
                v.extend([("Complete the word", "Tab"), ("Search earlier commands", "Ctrl + R"), ("Take over the grey suggestion", "Right|End"), ("New line in the input box", "Shift + Enter"), ("Select older or newer blocks", "Ctrl + Up|Ctrl + Down"), ("Go to a tab", "Ctrl + 1–9"), ("Open a link or file", "Ctrl + Click"), ("Select in programs that use the mouse", "Shift + Drag")].map(|(l, k)| item(l, "", vec![Keys(k.into(), false, None)])));
                v
            }
            "Saved commands" => {
                let mut v = vec![item("Commands you use again and again", "Words in braces are blanks: kubectl logs {pod}. Tab goes from one to the next.", vec![Button("Add".into(), true, Act::EditSnippet(self.snippets.len()))])];
                v.extend(self.snippets.iter().enumerate().map(|(i, s)| Row::Item(s.name.clone(), s.cmd.lines().next().unwrap_or("").into(), vec![Icon('\u{E70F}', Act::EditSnippet(i)), Icon('\u{E74D}', Act::RemoveSnippet(i)), button("Use", Act::Snippet(i))])));
                v
            }
            "Notifications" => vec![
                note("Notifications only come while you look at something else. A click on one opens its tab."),
                switch("Messages from programs", "For example from a coding agent or a build that is done", "notify_agent", c.notify_agent),
                switch("Long commands that have ended", "", "notify_long", c.notify_long),
                item("Long means", "In seconds", vec![Field("long_after", c.long_after.to_string(), "", 90.0)]),
            ],
            "AI assistant" => vec![
                item("Command", "Command line tool that you use as an assistant. Swishell fills in a question about a failed command, and you send it with Enter. Empty turns this off.", vec![Field("assistant", c.assistant.clone(), "Name of the command", 230.0)]),
                note("The question names a file with the command, its exit code and the last lines of its output. Secrets that Swishell recognizes are replaced by dots. What the assistant sends to its provider follows the terms of that provider."),
                head("Signs in tabs"),
                note("Any tool can show in its tab that it works, is done, or needs you, and send a notification. It only has to print a short sequence. The file docs/notifications.md of the project shows how."),
            ],
            "Privacy" => vec![
                note("Swishell sends nothing about you to anyone. It has no account, no usage statistics and no crash reports, and it does not look for updates by itself."),
                switch("Hide secrets on the screen", "Shows dots in place of passwords, keys and tokens, for screen sharing. Copying still gives the real text. Not every secret can be recognized.", "hide_secrets", c.hide_secrets),
                switch("Keep history", "Commands that hold a password, and those that start with a space, are never kept", "save_history", c.save_history),
                item("History of this PC", &format!("{} commands, in history.jsonl", self.hist.all.len()), vec![button("Clear history", Act::Press("clear_history"))]),
                head("What Swishell stores"),
                note(&format!("Everything is in {}: settings, history, names of servers, saved commands and pasted pictures. Passwords of servers are in Windows Credential Manager.", store::folder().display())),
                link("Privacy policy", "", NEXT, Act::Read("Privacy policy")),
            ],
            _ => {
                let mut v = vec![Row::About];
                if !PROJECT.is_empty() {
                    v.extend([
                        head("Project"),
                        link("Source code", PROJECT.trim_start_matches("https://"), OUT, Act::Open(PROJECT.into())),
                        link("Report a problem", "", OUT, Act::Open(format!("{PROJECT}/issues"))),
                        link("Look for updates", "Swishell never does this by itself", OUT, Act::Open(format!("{PROJECT}/releases/latest"))),
                    ]);
                }
                let ((name, mail), page) = (developer(), env!("CARGO_PKG_HOMEPAGE"));
                v.extend([
                    head("Developer"),
                    item(name, "Author of Swishell", vec![]),
                    link("Email", mail, OUT, Act::Open(format!("mailto:{mail}"))),
                    link("GitHub", page.trim_start_matches("https://"), OUT, Act::Open(page.into())),
                    head("Documents"),
                ]);
                v.extend(TEXTS.iter().map(|t| link(t.0, "", NEXT, Act::Read(t.0))));
                v.push(note("Swishell is free software under the MIT License. It comes without any warranty."));
                v
            }
        }
    }

    fn keys_control(&self, id: &'static str, keys: &str, own: bool) -> Vec<Control> {
        let now = self.page.as_ref().is_some_and(|p| p.record == Some(id));
        let mut v = vec![];
        if own {
            v.push(Icon('\u{E7A7}', Act::Standard(id)));
        }
        v.push(Keys(if keys.is_empty() { String::new() } else { pretty(keys) }, now, Some(Act::Record(id))));
        v
    }

    pub fn draw_settings(&mut self) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let Some(mut p) = self.page.take() else { return };
        self.ctl.clear();
        let top = s(TITLE);
        let area = Rect::new(0, top, self.cv.w, self.cv.h - top);
        self.hits.push((area, Hit::Nothing));

        // Pages on the left. In a narrow window only their icons.
        let slim = self.cv.w < s(720.0);
        let left = if slim { s(56.0) } else { s(248.0) };
        let edge = if slim { s(8.0) } else { s(16.0) };
        let mut y = top + s(16.0);
        if !slim {
            let r = Rect::new(edge, y, left - edge - s(8.0), s(32.0));
            let ed = p.field.as_ref().filter(|f| f.0 == "find").map_or(p.find.clone(), |f| f.1.clone());
            self.draw_field(&p, "find", &ed, "Search settings", r, area);
            y += s(48.0);
        }
        let finding = !p.find.text.trim().is_empty();
        for (i, (name, icon)) in PAGES.iter().enumerate() {
            let r = Rect::new(edge, y, left - edge - s(8.0), s(32.0));
            let (on, over) = (i == p.page && !finding, self.over(r));
            if on || over {
                self.cv.round(r, s(4.0), if on { th().active } else { th().card });
            }
            if on {
                self.cv.round(Rect::new(r.x, r.y + s(8.0), s(3.0), s(16.0)), s(1.5), th().accent);
            }
            self.focus_ring(&p, r);
            let c = if on || over { th().white } else { th().grey };
            self.icon(*icon, 14.0, Rect::new(r.x + s(12.0), r.y, s(16.0), r.h), c);
            if !slim {
                self.put(Font::Ui, BODY, name, r.x + s(40.0), r, if on { th().white } else { th().text });
            }
            self.knob(r, area, Act::Page(name));
            y += s(36.0);
        }
        p.start = self.ctl.len();

        // The rest scrolls.
        let body = Rect::new(left, top, self.cv.w - left, area.h);
        let side = if slim { s(16.0) } else { s(32.0) };
        let wide = (body.w - 2 * side).min(s(if p.text.is_some() { 760.0 } else { 1000.0 }));
        let x = body.x + (body.w - wide) / 2;
        p.tall = body.h;
        p.scroll(0);
        let old = self.cv.clip;
        self.cv.clip = body;
        let mut y = top + s(20.0) - p.scroll;
        let title = p.text.as_ref().map_or(if finding { "Search results" } else { PAGES[p.page].0 }, |t| t.name);
        let r = Rect::new(x, y, wide, s(40.0));
        self.put(Font::Strong, 28.0, title, if p.text.is_some() { x + s(44.0) } else { x }, r, th().white);
        if p.text.is_some() {
            let b = Rect::new(x, r.y + s(4.0), s(32.0), s(32.0));
            if self.over(b) {
                self.cv.round(b, s(4.0), th().active);
            }
            self.focus_ring(&p, b);
            self.icon('\u{E72B}', 14.0, b, th().text);
            self.knob(b, body, Act::Press("close_page"));
        }
        y += s(56.0);
        if let Some(t) = &mut p.text {
            let line = s(20.0);
            let letter = self.f.width(Font::Ui, BODY, "abcdefghijklmnopqrstuvwxyz ") / 27.0;
            let cols = ((wide as f32 / letter * 0.95) as usize).max(20);
            if t.cols != cols {
                *t = Text::new(t.name, cols);
            }
            for (kind, l) in &t.lines {
                if y + line > body.y && y < body.b() {
                    let (font, c) = if *kind == 1 { (Font::Strong, th().white) } else { (Font::Ui, th().text) };
                    self.put(font, BODY, l, x, Rect::new(x, y, wide, line), c);
                }
                y += line;
            }
        } else {
            let rows = if finding { self.found_rows(&p.find.text) } else { self.rows(PAGES[p.page].0) };
            // Settings that follow each other share one card.
            let mut card = vec![];
            for r in rows.into_iter().map(Some).chain([None]) {
                match r {
                    Some(r @ (Row::Item(..) | Row::Link(..))) => card.push(r),
                    r => {
                        if !card.is_empty() {
                            y = self.draw_card(&mut p, std::mem::take(&mut card), x, y, wide, body);
                        }
                        if let Some(r) = r {
                            y = self.draw_row(&p, r, x, y, wide, body);
                        }
                    }
                }
            }
        }
        p.total = y + p.scroll - top + s(32.0);
        self.cv.clip = old;
        if p.total > p.tall {
            let h = (p.tall as i64 * p.tall as i64 / p.total as i64).max(s(24.0) as i64) as i32;
            p.thumb = Rect::new(self.cv.w - s(9.0), top + ((p.tall - h) as i64 * p.scroll as i64 / (p.total - p.tall) as i64) as i32, s(6.0), h);
            let grab = Rect::new(self.cv.w - s(12.0), p.thumb.y, s(12.0), h);
            self.cv.round(p.thumb, s(3.0), if self.over(grab) { th().faint } else { th().edge });
            self.hits.push((grab, Hit::PageBar));
        }
        p.follow = false;
        self.page = Some(p);
    }

    /// Rows of all pages that hold the words.
    fn found_rows(&self, find: &str) -> Vec<Row> {
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(|w| w.into()).collect();
        let mut out = vec![];
        for (page, _) in PAGES {
            let n = out.len();
            for r in self.rows(page) {
                let t = match &r { Row::Item(l, n, _) | Row::Link(l, n, ..) => format!("{page} {l} {n}").to_lowercase(), Row::Themes("theme") => "appearance theme colour color dark light".into(), _ => continue };
                if words.iter().all(|w| t.contains(w.as_str())) {
                    out.push(r);
                }
            }
            if out.len() > n {
                out.insert(n, Row::Head(page.to_string()));
            }
        }
        if out.is_empty() {
            out.push(Row::Note("Nothing found.".into()));
        }
        out
    }

    /// Makes `r` react to clicks and to the keyboard.
    fn knob(&mut self, r: Rect, area: Rect, a: Act) {
        self.hits.push((r.and(area), Hit::Ctl(self.ctl.len())));
        self.ctl.push(a);
    }

    fn focus_ring(&mut self, p: &Settings, r: Rect) {
        if p.focus == Some(self.ctl.len()) {
            let t = self.f.s(2.0).max(1);
            self.cv.ring(Rect::new(r.x - t, r.y - t, r.w + 2 * t, r.h + 2 * t), self.f.s(6.0), t, th().accent);
        }
    }

    fn draw_field(&mut self, p: &Settings, key: &'static str, ed: &Editor, ghost: &str, r: Rect, area: Rect) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let on = p.field.as_ref().is_some_and(|f| f.0 == key);
        self.cv.round(r, s(4.0), th().back);
        self.cv.ring(r, s(4.0), s(1.0).max(1), if on { th().accent } else { th().edge });
        self.focus_ring(p, r);
        let mut t = Rect::new(r.x + s(12.0), r.y, r.w - s(24.0), r.h);
        if key == "find" {
            self.icon('\u{E721}', 14.0, Rect::new(r.x + s(12.0), r.y, s(16.0), r.h), th().grey);
            (t.x, t.w) = (t.x + s(28.0), t.w - s(28.0));
        }
        if ed.text.is_empty() {
            self.put(Font::Ui, BODY, ghost, t.x + if on { s(4.0) } else { 0 }, r, th().faint);
        }
        self.field(ed, t, BODY, Font::Ui, false, on && self.front);
        self.knob(r, area, Act::Write(key));
    }

    /// Everything that is not in a card. Returns where the next row starts.
    fn draw_row(&mut self, p: &Settings, row: Row, x: i32, y: i32, wide: i32, body: Rect) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        match row {
            Row::Head(t) => {
                self.put(Font::Strong, BODY, &t, x, Rect::new(x, y + s(20.0), wide, s(20.0)), th().white);
                y + s(48.0)
            }
            Row::Note(t) => {
                let mut y = y + s(4.0);
                for l in self.wrap(Font::Ui, SMALL, &t, wide.min(s(760.0))) {
                    self.put(Font::Ui, SMALL, &l, x, Rect::new(x, y, wide, s(18.0)), th().grey);
                    y += s(18.0);
                }
                y + s(12.0)
            }
            Row::Themes(key) => self.draw_themes(p, key, x, y, wide, body),
            Row::About => {
                let r = Rect::new(x, y, wide, s(104.0));
                self.card_look(r);
                self.cv.logo(x + s(24.0), y + s(24.0), s(56.0));
                self.put(Font::Strong, 20.0, "Swishell", x + s(100.0), Rect::new(x, y + s(20.0), wide, s(28.0)), th().white);
                let t = self.f.fit(Font::Ui, BODY, "Fast terminal for Windows with blocks, autocomplete and SSH", (wide - s(116.0)) as f32);
                self.put(Font::Ui, BODY, &t, x + s(100.0), Rect::new(x, y + s(46.0), wide, s(20.0)), th().text);
                self.put(Font::Ui, SMALL, &format!("Version {}", env!("CARGO_PKG_VERSION")), x + s(100.0), Rect::new(x, y + s(66.0), wide, s(18.0)), th().grey);
                r.b() + s(8.0)
            }
            Row::Item(..) | Row::Link(..) => y,
        }
    }

    fn card_look(&mut self, r: Rect) {
        self.cv.round(r, self.f.s(8.0), th().card);
        self.cv.ring(r, self.f.s(8.0), self.f.s(1.0).max(1), th().line);
    }

    /// Settings that belong together, in one card with lines between them.
    fn draw_card(&mut self, p: &mut Settings, rows: Vec<Row>, x: i32, y: i32, wide: i32, body: Rect) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let (pad, gap, line) = (s(16.0), s(8.0), s(17.0));
        let (room, ch) = (wide - 2 * pad, s(32.0));
        // What each row needs: lines of its note, widths of its controls, controls below the text or beside it, height.
        let plans: Vec<(Vec<String>, Vec<i32>, bool, i32)> = rows.iter().map(|r| {
            let (note, sizes) = match r {
                Row::Item(_, n, all) => (n, all.iter().map(|c| self.control_width(c)).collect()),
                Row::Link(_, n, ..) => (n, vec![s(16.0)]),
                _ => unreachable!(),
            };
            let need = sizes.iter().sum::<i32>() + gap * (sizes.len() as i32 - 1).max(0);
            let below = need > room - s(200.0);
            let lines = if note.is_empty() { vec![] } else { self.wrap(Font::Ui, SMALL, note, if below { room } else { room - need - s(24.0) }) };
            let text = s(20.0) + lines.len() as i32 * line;
            let h = if below { text + s(8.0) + ch + s(28.0) } else { (text + s(28.0)).max(s(48.0)) };
            (lines, sizes, below, h)
        }).collect();
        let whole = Rect::new(x, y, wide, plans.iter().map(|p| p.3).sum());
        self.card_look(whole);
        let mut y = y;
        for (i, (row, (lines, sizes, below, h))) in rows.into_iter().zip(plans).enumerate() {
            let first = self.ctl.len();
            let r = Rect::new(x, y, wide, h);
            let (label, all, link) = match row { Row::Item(l, _, all) => (l, all, None), Row::Link(l, _, icon, a) => (l, vec![], Some((icon, a))), _ => unreachable!() };
            if let Some((icon, a)) = link {
                let r = r.inset(s(4.0));
                let over = self.over(r) && body.has(self.mouse.0, self.mouse.1) && self.pop.is_none();
                if over {
                    self.cv.round(r, s(4.0), th().active);
                }
                self.focus_ring(p, r);
                self.icon(icon, 12.0, Rect::new(x + wide - pad - s(16.0), y, s(16.0), h), if over { th().white } else { th().grey });
                self.knob(r, body, a);
            }
            if i > 0 {
                self.cv.fill(Rect::new(x + pad, y, room, s(1.0).max(1)), th().line);
            }
            let need = sizes.iter().sum::<i32>() + gap * (sizes.len() as i32 - 1).max(0);
            let text = s(20.0) + lines.len() as i32 * line;
            let mut yy = if below { y + s(14.0) } else { y + (h - text) / 2 };
            let l = self.f.fit(Font::Ui, BODY, &label, if below { room } else { room - need - s(16.0) } as f32);
            self.put(Font::Ui, BODY, &l, x + pad, Rect::new(x, yy, wide, s(20.0)), th().text);
            yy += s(20.0);
            for l in lines {
                self.put(Font::Ui, SMALL, &l, x + pad, Rect::new(x, yy, wide, line), th().grey);
                yy += line;
            }
            let mut cx = if below { x + pad } else { x + wide - pad - need };
            let cy = if below { yy + s(8.0) } else { y + (h - ch) / 2 };
            for (c, w) in all.into_iter().zip(sizes) {
                self.draw_control(p, c, Rect::new(cx, cy, w, ch), body);
                cx += w + gap;
            }
            // The keyboard has reached something that is out of view.
            if p.follow && p.focus.is_some_and(|f| f >= first && f < self.ctl.len()) && (y < body.y + s(8.0) || y + h > body.b()) {
                p.scroll = (p.scroll + if y < body.y + s(8.0) { y - body.y - s(80.0) } else { y + h - body.b() + s(24.0) }).max(0);
                self.redraw();
            }
            y += h;
        }
        y + s(8.0)
    }

    fn control_width(&mut self, c: &Control) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let mut text = |t: &str| self.f.width(Font::Ui, BODY, t).ceil() as i32;
        match c {
            Switch(..) => s(76.0),
            Button(t, ..) => (text(t) + s(24.0)).max(s(72.0)),
            Drop(t, _) => (text(t) + s(48.0)).max(s(184.0)),
            Step(..) => s(128.0),
            Field(_, _, _, w) => s(*w),
            Icon(..) => s(32.0),
            Label(t) => text(t) + s(8.0),
            Colour(..) => s(24.0),
            Parts(all) => all.iter().map(|a| self.segment(&a.0)).sum::<i32>() + s(4.0),
            Keys(t, _, Some(_)) if t.is_empty() => s(72.0),
            Keys(t, now, _) => if *now { text(PRESS) + s(24.0) } else { self.caps(t, None) },
        }
    }

    fn draw_control(&mut self, p: &Settings, c: Control, r: Rect, area: Rect) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let thin = s(1.0).max(1);
        let over = self.over(r) && area.has(self.mouse.0, self.mouse.1) && self.pop.is_none();
        match c {
            Switch(on, a) => {
                let t = Rect::new(r.r() - s(40.0), r.y + s(6.0), s(40.0), s(20.0));
                let word = if on { "On" } else { "Off" };
                let w = self.f.width(Font::Ui, BODY, word).ceil() as i32;
                self.put(Font::Ui, BODY, word, t.x - s(10.0) - w, r, th().grey);
                if on {
                    self.cv.round(t, t.h / 2, if over { mix(th().accent, th().white, 40) } else { th().accent });
                } else {
                    self.cv.round(t, t.h / 2, if over { th().active } else { th().back });
                    self.cv.ring(t, t.h / 2, thin, th().faint);
                }
                let d = s(12.0);
                self.cv.round(Rect::new(if on { t.r() - d - s(4.0) } else { t.x + s(4.0) }, t.y + s(4.0), d, d), d / 2, if on { th().on_accent } else { th().grey });
                self.focus_ring(p, t);
                self.knob(r, area, a);
            }
            Button(t, main, a) => {
                self.button_look(r, main, over);
                self.focus_ring(p, r);
                let w = self.f.width(Font::Ui, BODY, &t).ceil() as i32;
                self.put(Font::Ui, BODY, &t, r.x + (r.w - w) / 2, r, if main { th().on_accent } else { th().text });
                self.knob(r, area, a);
            }
            Drop(t, a) => {
                self.button_look(r, false, over);
                self.focus_ring(p, r);
                self.put(Font::Ui, BODY, &t, r.x + s(12.0), r, th().text);
                self.icon('\u{E70D}', 10.0, Rect::new(r.r() - s(28.0), r.y, s(16.0), r.h), th().grey);
                self.knob(r, area, a);
            }
            Parts(all) => {
                let looks: Vec<(String, bool)> = all.iter().map(|a| (a.0.clone(), a.1)).collect();
                for ((b, _), (_, _, a)) in self.segments(r.x, r, &looks, false).into_iter().zip(all) {
                    self.focus_ring(p, b);
                    self.knob(b, area, a);
                }
            }
            Step(less, t, more) => {
                self.cv.round(r, s(4.0), th().back);
                self.cv.ring(r, s(4.0), thin, th().edge);
                let w = self.f.width(Font::Ui, BODY, &t).ceil() as i32;
                self.put(Font::Ui, BODY, &t, r.x + (r.w - w) / 2, r, th().text);
                for (icon, x, a) in [('\u{E738}', r.x + s(2.0), less), ('\u{E710}', r.r() - s(30.0), more)] {
                    let b = Rect::new(x, r.y + s(2.0), s(28.0), s(28.0));
                    let over = over && self.over(b);
                    if over {
                        self.cv.round(b, s(3.0), th().active);
                    }
                    self.focus_ring(p, b);
                    self.icon(icon, 11.0, b, if over { th().white } else { th().grey });
                    self.knob(b, area, a);
                }
            }
            Keys(t, now, a) => {
                if now {
                    self.cv.round(r, s(4.0), th().back);
                    self.cv.ring(r, s(4.0), s(2.0), th().accent);
                    self.put(Font::Ui, BODY, PRESS, r.x + s(12.0), r, th().text);
                } else if t.is_empty() && a.is_some() {
                    self.button_look(r, false, over);
                    let w = self.f.width(Font::Ui, BODY, "Set").ceil() as i32;
                    self.put(Font::Ui, BODY, "Set", r.x + (r.w - w) / 2, r, th().grey);
                } else {
                    if over && a.is_some() {
                        self.cv.ring(Rect::new(r.x - s(6.0), r.y, r.w + s(12.0), r.h), s(4.0), thin, th().faint);
                    }
                    self.caps(&t, Some((r.x, r)));
                }
                if let Some(a) = a {
                    self.focus_ring(p, r);
                    self.knob(r, area, a);
                }
            }
            Field(key, value, ghost, _) => {
                let ed = p.field.as_ref().filter(|f| f.0 == key).map_or_else(|| Editor::new(&value), |f| f.1.clone());
                self.draw_field(p, key, &ed, ghost, r, area);
            }
            Icon(i, a) => {
                if over {
                    self.cv.round(r, s(4.0), th().active);
                }
                self.focus_ring(p, r);
                let colour = if i == '\u{EB4B}' { th().red } else if over { th().white } else { th().grey };
                self.icon(i, 14.0, r, colour);
                self.knob(r, area, a);
            }
            Label(t) => {
                self.put(Font::Ui, BODY, &t, r.x + s(4.0), r, th().grey);
            }
            Colour(c, on, a) => {
                let d = Rect::new(r.x, r.y + s(4.0), s(24.0), s(24.0));
                if on || over {
                    self.cv.ring(d, d.h / 2, s(2.0), if on { th().white } else { th().grey });
                }
                let i = d.inset(s(4.0));
                match c {
                    Some(c) => self.cv.round(i, i.h / 2, c),
                    None => self.cv.ring(i, i.h / 2, s(3.0), self.themes.iter().find(|t| t.name == th().name).map_or(th().accent, |t| t.accent)),
                }
                self.focus_ring(p, d);
                self.knob(r, area, a);
            }
        }
    }

    /// Small pictures of all themes. A click uses one at once.
    fn draw_themes(&mut self, p: &Settings, key: &'static str, x: i32, y: i32, wide: i32, body: Rect) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let now = if key == "theme" { &self.cfg.theme } else { &self.cfg.light_theme }.clone();
        let all: Vec<Theme> = self.themes.iter().filter(|t| key == "theme" || !t.dark).cloned().collect();
        let (gap, foot) = (s(12.0), s(36.0));
        let n = ((wide + gap) / s(184.0)).clamp(1, 5);
        let (w, h) = ((wide - gap * (n - 1)) / n, s(120.0));
        for (i, t) in all.iter().enumerate() {
            let i = i as i32;
            let r = Rect::new(x + (i % n) * (w + gap), y + (i / n) * (h + gap), w, h);
            if r.b() > body.y && r.y < body.b() {
                let (on, over) = (t.name == now, self.over(r) && self.pop.is_none());
                self.cv.round(r, s(8.0), if over && !on { th().active } else { th().card });
                // A little window with some output.
                let v = Rect::new(r.x + s(4.0), r.y + s(4.0), w - s(8.0), h - foot - s(4.0));
                self.cv.round(v, s(5.0), t.back);
                self.cv.ring(v, s(5.0), s(1.0).max(1), th().line);
                let (cv, f) = (&mut self.cv, &mut self.f);
                cv.within(v.inset(s(2.0)), |cv| {
                    let mut at = v.y + s(8.0);
                    for l in [&[("~/shop ", t.grey), ("main", t.green)][..], &[("npm ", t.green), ("test ", t.text), ("--all", t.blue)], &[("12 passed ", t.ansi[2]), ("1 failed", t.ansi[1])]] {
                        let mut tx = (v.x + s(12.0)) as f32;
                        let base = f.mid(Font::Mono, 11.0, at, s(16.0));
                        for (t, c) in l {
                            tx = f.text(cv, Font::Mono, 11.0, tx, base, t, *c);
                        }
                        at += s(16.0);
                    }
                    let d = s(8.0);
                    for (i, c) in [t.accent].iter().chain(&t.ansi[1..7]).enumerate() {
                        cv.round(Rect::new(v.x + s(12.0) + i as i32 * (d + s(4.0)), v.b() - s(16.0), d, d), d / 2, *c);
                    }
                });
                let l = Rect::new(r.x, r.b() - foot, w, foot);
                let name = self.f.fit(Font::Ui, SMALL, &t.name, (w - s(48.0)) as f32);
                self.put(Font::Ui, SMALL, &name, r.x + s(16.0), l, if on { th().white } else { th().text });
                if on {
                    self.icon('\u{E73E}', 13.0, Rect::new(r.r() - s(32.0), l.y, s(16.0), l.h), th().accent);
                }
                self.cv.ring(r, s(8.0), s(if on { 2.0 } else { 1.0 }).max(1), if on { th().accent } else { th().line });
            }
            self.focus_ring(p, r);
            self.knob(r, body, Act::Set(key, json!(t.name)));
        }
        y + (all.len() as i32 + n - 1) / n * (h + gap)
    }

    // ---- reactions ----

    /// Click on a control, or Enter while it has the focus.
    pub fn control(&mut self, i: usize, a: Act) {
        if let Act::List(items) = a {
            self.commit();
            let at = self.hits.iter().find(|h| h.1 == Hit::Ctl(i)).map_or((0, 0), |h| (h.0.x, h.0.b() + self.f.s(4.0)));
            let sel = items.iter().position(|i| i.0 != ' ');
            self.pop = Some(Pop { at, items, sel });
            return self.redraw();
        }
        let same = matches!((&a, self.page.as_ref().and_then(|p| p.field.as_ref())), (Act::Write(k), Some(f)) if *k == f.0);
        if !same {
            self.commit();
        }
        if let Some(p) = &mut self.page {
            (p.record, p.focus) = (None, p.focus.map(|_| i));
        }
        self.act(a);
        self.redraw();
    }

    /// Takes over what stands in the open field.
    fn commit(&mut self) {
        let Some((key, ed)) = self.page.as_mut().and_then(|p| p.field.take()) else { return };
        let t = ed.text.trim();
        if key == "find" {
            return;
        }
        let v = match key {
            "kept_lines" | "long_after" => t.parse::<u32>().map_or(Value::Null, Value::from),
            "accent" if !t.is_empty() => json!(format!("#{}", t.trim_start_matches('#').to_uppercase())),
            _ => json!(t),
        };
        self.set(key, v);
    }

    /// Keys on the settings page. False: the key means something else.
    pub fn page_key(&mut self, k: &Key) -> bool {
        let vk = VIRTUAL_KEY(k.vk);
        let n = self.ctl.len();
        let step = self.f.s(60.0);
        let Some(p) = &mut self.page else { return false };
        if let Some(id) = p.record {
            if matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN | VK_CAPITAL) {
                return true;
            }
            let plain = !k.ctrl && !k.shift && !k.alt;
            if vk == VK_ESCAPE {
                p.record = None;
            } else if vk == VK_BACK && plain {
                p.record = None;
                self.assign(id, String::new());
            } else if let Some(c) = action::chord(k) {
                p.record = None;
                self.assign(id, c);
            }
            return true;
        }
        if let Some((key, ed)) = &mut p.field {
            match vk {
                VK_ESCAPE => {
                    if *key == "find" {
                        p.find = Editor::default();
                    }
                    p.field = None;
                }
                VK_RETURN => self.commit(),
                VK_TAB => {
                    self.commit();
                    return self.page_key(k);
                }
                VK_V if k.ctrl => self.paste(),
                VK_C | VK_X if k.ctrl => {
                    crate::paste::put(self.hwnd, ed.selected());
                    if vk == VK_X {
                        ed.insert("");
                    }
                }
                _ if k.ctrl && action::chord(k).is_some_and(|c| action::by_keys(&self.cfg, &c).is_some()) => return false,
                _ => {
                    if field_key(ed, k) && *key == "find" {
                        (p.find, p.scroll, p.text) = (ed.clone(), 0, None);
                    }
                }
            }
            return true;
        }
        match vk {
            VK_ESCAPE => self.act(Act::Press("close_page")),
            VK_TAB | VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT if !k.ctrl && !k.alt && n > 0 && p.text.is_none() => {
                let back = matches!(vk, VK_UP | VK_LEFT) || vk == VK_TAB && k.shift;
                // The first step goes to the page itself, past the list of pages.
                p.focus = Some(p.focus.map_or(p.start, |f| if back { f + n - 1 } else { f + 1 }) % n);
                p.follow = true;
            }
            VK_DOWN => p.scroll(step),
            VK_UP => p.scroll(-step),
            VK_RETURN | VK_SPACE => {
                if let Some((i, a)) = p.focus.and_then(|i| Some((i, self.ctl.get(i)?.clone()))) {
                    self.control(i, a);
                }
            }
            VK_NEXT if !k.ctrl => p.scroll(p.tall - step),
            VK_PRIOR if !k.ctrl => p.scroll(step - p.tall),
            VK_HOME => p.scroll = 0,
            VK_END => p.scroll(i32::MAX / 2),
            VK_F if k.ctrl => p.field = Some(("find", p.find.clone())),
            _ if k.types() => {
                let t = k.text.clone();
                self.page_text(&t);
            }
            _ => return false,
        }
        true
    }

    /// Typed text goes into the open field, or starts a search.
    pub fn page_text(&mut self, t: &str) {
        let Some(p) = &mut self.page else { return };
        let (key, ed) = p.field.get_or_insert_with(|| ("find", p.find.clone()));
        ed.insert(t);
        if *key == "find" {
            (p.find, p.scroll, p.text) = (ed.clone(), 0, None);
        }
        self.redraw();
    }

    /// Gives an action its keys. Another action that had them loses them.
    fn assign(&mut self, id: &'static str, keys: String) {
        if ["Ctrl+C", "Ctrl+V", "Ctrl+Z", "Ctrl+D", "Alt+F4", "Alt+Space"].contains(&keys.as_str()) {
            return self.say(format!("{keys} is needed for something else."));
        }
        if id == "hotkey" {
            return self.set("hotkey", json!(keys));
        }
        if let Some(other) = action::by_keys(&self.cfg, &keys).filter(|o| *o != id && !keys.is_empty()) {
            self.cfg.keys.insert(other.into(), String::new());
            self.say(format!("{} was \"{}\", which has no keys now.", pretty(&keys), action::find(other).unwrap().1));
        }
        self.cfg.keys.insert(id.into(), keys);
        self.store_settings();
    }

    /// What the buttons of the page do. The others are in `features.rs`.
    pub fn page_act(&mut self, a: Act) {
        match a {
            Act::Page(name) => {
                self.commit();
                self.page = Some(Settings::at(name));
            }
            Act::Record(id) => {
                if let Some(p) = &mut self.page {
                    p.record = Some(id);
                }
            }
            Act::Standard(id) => {
                self.cfg.keys.remove(id);
                self.store_settings();
            }
            Act::Write(key) => {
                let v = serde_json::to_value(&self.cfg).unwrap()[key].clone();
                let t = v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from);
                if let Some(p) = &mut self.page
                    && p.field.as_ref().is_none_or(|f| f.0 != key)
                {
                    let mut ed = if key == "find" { p.find.clone() } else { Editor::new(&t) };
                    ed.all();
                    p.field = Some((key, ed));
                }
            }
            Act::Read(name) => {
                if let Some(p) = &mut self.page {
                    (p.text, p.scroll, p.focus) = (Some(Text { name, cols: 0, lines: vec![] }), 0, None);
                }
            }
            _ => {}
        }
        self.redraw();
    }

    /// Back from a text, or out of the settings.
    pub fn page_back(&mut self) {
        self.commit();
        match &mut self.page {
            Some(p) if p.text.is_some() => (p.text, p.scroll) = (None, 0),
            _ => self.page = None,
        }
        self.redraw();
    }
}

impl Text {
    /// Breaks a text into lines. Knows just enough Markdown to look right.
    fn new(name: &'static str, cols: usize) -> Self {
        let t = TEXTS.iter().find(|t| t.0 == name).map_or("", |t| t.1);
        let (mut lines, mut part): (Vec<(u8, String)>, String) = (vec![], String::new());
        let flush = |part: &mut String, lines: &mut Vec<(u8, String)>| {
            if !part.is_empty() {
                let deep = if part.starts_with("- ") { "  " } else { "" };
                for (i, l) in words(part, cols - 2).into_iter().enumerate() {
                    lines.push((0, if i > 0 { format!("{deep}{l}") } else { l }));
                }
                part.clear();
            }
        };
        for l in t.lines() {
            let mut l = l.trim_end().replace("**", "").replace('`', "");
            // [text](address): only the text.
            while let Some(m) = l.find("](")
                && let (Some(a), Some(z)) = (l[..m].rfind('['), l[m..].find(')'))
            {
                l = format!("{}{}{}", &l[..a], &l[a + 1..m], &l[m + z + 1..]);
            }
            if l.starts_with('#') || l.is_empty() || l.starts_with("- ") || l.starts_with("  ") && part.is_empty() || l.starts_with("---") {
                flush(&mut part, &mut lines);
            }
            match () {
                // The name stands above the text already.
                _ if l.starts_with("# ") && lines.is_empty() => {}
                _ if l.starts_with('#') => lines.extend(words(l.trim_start_matches(['#', ' ']), cols - 2).into_iter().map(|l| (1, l))),
                _ if l.is_empty() => if !lines.is_empty() { lines.push((0, String::new())) },
                _ => {
                    if !part.is_empty() {
                        part.push(' ');
                    }
                    part.push_str(l.trim_start());
                }
            }
        }
        flush(&mut part, &mut lines);
        Text { name, cols, lines }
    }
}

/// `Ctrl+Comma` as people know it from their keyboard.
pub fn pretty(keys: &str) -> String {
    let mut v: Vec<&str> = keys.split('+').collect();
    if let Some(l) = v.last_mut() {
        *l = match *l { "Comma" => ",", "Period" => ".", "Plus" => "Plus", "Minus" => "-", "Slash" => "/", "Backslash" => "\\", "Semicolon" => ";", "Quote" => "'", "Backquote" => "`", "BracketLeft" => "[", "BracketRight" => "]", x => x };
    }
    v.join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_texts() {
        for (name, t) in TEXTS {
            let x = Text::new(name, 60);
            assert!(!t.trim().is_empty() && x.lines.iter().all(|l| l.1.chars().count() <= 62 || !l.1.trim().contains(' ')), "{name}");
        }
        assert!(Text::new("Terms of use", 60).lines.iter().any(|l| l.1.contains("the MIT License.")) && Text::new("Terms of use", 60).lines.iter().all(|l| !l.1.contains("](")));
        let (name, mail) = developer();
        assert!(!name.contains('<') && mail.contains('@') && !mail.contains('>'));
        // The documents name the same person as the app.
        for t in [include_str!("../README.md"), include_str!("../SECURITY.md"), include_str!("../CODE_OF_CONDUCT.md"), include_str!("../PRIVACY.md"), include_str!("../TERMS.md")] {
            assert!(t.contains(name) && t.contains(mail));
        }
        assert!(include_str!("../LICENSE").contains(name));
        assert_eq!(pretty("Ctrl+Shift+Comma"), "Ctrl + Shift + ,");
    }
}
