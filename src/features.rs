//! What the actions do: panes, saved commands, files of servers, the AI assistant, and settings that take effect.

use crate::{
    action,
    app::*,
    block, install,
    editor::Editor,
    paint::Rect,
    paste, safety, session,
    settings::Settings,
    ssh::{self, Server},
    store::{self, Snippet},
    theme,
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, atomic::{AtomicBool, Ordering::{Relaxed, SeqCst}}},
    thread,
    time::Duration,
};

impl App {
    // ---- panes ----

    /// Tabs that are shown together with tab `i`, in their order.
    fn beside(&self, i: usize) -> Vec<usize> {
        match self.tabs.get(i).and_then(|t| t.group) {
            Some(g) => (0..self.tabs.len()).filter(|k| self.tabs[*k].group == Some(g)).collect(),
            None => vec![i],
        }
    }

    /// Tabs on the screen.
    pub fn panes(&self) -> Vec<usize> {
        self.beside(self.at)
    }

    /// Place of tab `i` in the window, below the title bar.
    pub fn view_of(&self, i: usize) -> Rect {
        let top = self.f.s(TITLE);
        let all = Rect::new(0, top, self.cv.w, (self.cv.h - top).max(1));
        let p = self.beside(i);
        let n = p.len() as i32;
        let (Some(at), true) = (p.iter().position(|k| *k == i), n > 1) else { return all };
        let down = self.tabs[i].group.and_then(|g| self.groups.iter().find(|x| x.0 == g)).is_some_and(|g| g.1);
        let (at, line) = (at as i32, self.f.s(1.0).max(1));
        let whole = if down { all.h } else { all.w };
        // One pixel between two panes.
        let (from, to) = (at * (whole + line) / n, (at + 1) * (whole + line) / n - line);
        if down { Rect::new(0, top + from, all.w, to - from) } else { Rect::new(from, top, to - from, all.h) }
    }

    /// Opens the same shell or server again, beside the tab or as a tab of its own.
    /// ponytail: a group is one row or one column. Nested panes need a tree here and in `view_of`.
    fn split(&mut self, down: Option<bool>) {
        if down.is_some() && self.panes().len() >= 6 {
            return self.say("Six panes are the most that fit.");
        }
        let t = &self.tabs[self.at];
        let (kind, server, dir) = (t.kind.clone(), t.server.clone(), t.folder());
        let g = down.map(|down| {
            let g = self.tabs[self.at].group.unwrap_or(self.next);
            self.next += 1;
            self.groups.retain(|x| x.0 != g);
            self.groups.push((g, down));
            self.tabs[self.at].group = Some(g);
            g
        });
        self.insert(self.at + 1, kind, dir, server);
        self.tab().group = g;
        self.resized();
    }

    /// A tab has left this group. A single one that stays is an ordinary tab again.
    pub fn leave(&mut self, group: Option<u64>) {
        let Some(g) = group else { return };
        let rest: Vec<usize> = (0..self.tabs.len()).filter(|i| self.tabs[*i].group == Some(g)).collect();
        if rest.len() < 2 {
            rest.iter().for_each(|i| self.tabs[*i].group = None);
            self.groups.retain(|x| x.0 != g);
            self.cast = self.cast.filter(|c| *c != g);
        }
    }

    /// Commands run in all panes on the screen.
    pub fn casting(&self) -> bool {
        self.cast.is_some() && self.tabs[self.at].group == self.cast
    }

    // ---- shells ----

    /// Installed shells with their names.
    pub fn shells(&self) -> Vec<(String, Kind)> {
        let mut v = vec![Kind::PowerShell, Kind::Pwsh, Kind::GitBash, Kind::Cmd];
        v.extend(linux().into_iter().map(Kind::Wsl));
        v.extend(self.cfg.shells.iter().cloned().map(Kind::Own));
        v.into_iter().filter(|k| k.program().is_some()).map(|k| (if let Kind::Wsl(n) = &k { format!("{n} (WSL)") } else { k.name().into() }, k)).collect()
    }

    pub fn kind_of(&self, id: &str) -> Option<Kind> {
        self.shells().into_iter().map(|s| s.1).find(|k| k.id() == id)
    }

    // ---- tabs that come back ----

    pub fn past(&self, i: usize) -> Option<Past> {
        let t = self.tabs.get(i)?;
        let id = match &t.server {
            Some(s) => format!("ssh:{}:{}", s.at(), s.port),
            None => t.kind.id(),
        };
        Some((id, t.folder(), t.name.clone().unwrap_or_default()))
    }

    /// Opens a tab as it was. False: its server or shell is gone.
    pub fn open_past(&mut self, p: Past) -> bool {
        let server = self.servers.iter().find(|s| p.0 == format!("ssh:{}:{}", s.at(), s.port)).cloned();
        let kind = if server.is_some() { Some(Kind::Server) } else { self.kind_of(&p.0) };
        let Some(kind) = kind else { return false };
        let dir = if Path::new(&p.1).is_dir() { p.1 } else { store::home().to_string_lossy().into() };
        self.insert(if self.tabs.is_empty() { 0 } else { self.at + 1 }, kind, dir, server);
        self.tab().name = Some(p.2).filter(|n| !n.is_empty());
        true
    }

    // ---- actions ----

    /// Last command of the tab, or the selected one.
    fn block(&self) -> Option<usize> {
        self.tabs[self.at].picked.or_else(|| self.with_screen(|sc| sc.blocks.iter().rposition(|b| !b.cmd.is_empty() && b.took.is_some())).flatten())
    }

    /// The tab stands on a server from which files can be fetched.
    fn on_server(&self) -> bool {
        self.upload_mark().is_some()
    }

    /// There is something for this action to do now.
    pub fn can(&self, id: &str) -> bool {
        match id {
            "reopen_tab" => !self.closed.is_empty(),
            "next_tab" | "prev_tab" => self.tabs.len() > 1,
            "waiting_tab" => self.waiting().is_some(),
            "next_pane" | "unsplit" | "broadcast" => self.panes().len() > 1,
            "history" | "saved" => !self.busy() && self.tabs[self.at].error.is_none(),
            "copy_output" | "copy_markdown" | "save_output" => self.block().is_some(),
            "ask_assistant" => self.block().is_some(),
            "open_folder" => !self.on_server(),
            "upload" | "download" | "edit_remote" => self.on_server(),
            _ => true,
        }
    }

    /// Tab that waits for the user, then one that is done, then any with news.
    fn waiting(&self) -> Option<usize> {
        let n = self.tabs.len();
        [Mark::Needs, Mark::Failed, Mark::Done, Mark::Dot].iter().find_map(|m| (1..n).map(|k| (self.at + k) % n).find(|i| self.tabs[*i].mark == *m))
    }

    pub fn perform(&mut self, id: &str) {
        let n = self.tabs.len();
        self.redraw();
        match id {
            "palette" => self.open_palette(),
            "settings" => self.page = if self.page.is_some() { None } else { Some(Settings::default()) },
            "new_tab" => self.open(self.default_kind(), None),
            "shell_menu" => self.shell_menu(),
            "duplicate_tab" => self.split(None),
            "split_right" => self.split(Some(false)),
            "split_down" => self.split(Some(true)),
            "close_tab" if self.page.is_some() => self.page = None,
            "close_tab" => self.close(self.at, false),
            "reopen_tab" => {
                while let Some(p) = self.closed.pop() {
                    if self.open_past(p) {
                        break;
                    }
                }
            }
            "next_tab" => self.select((self.at + 1) % n),
            "prev_tab" => self.select((self.at + n - 1) % n),
            "waiting_tab" => {
                if let Some(i) = self.waiting() {
                    self.select(i);
                }
            }
            "rename_tab" => self.start_rename(self.at),
            "new_window" => {
                let dir = self.tabs[self.at].folder();
                if let Ok(p) = std::env::current_exe() {
                    let _ = Command::new(p).arg(dir).spawn();
                }
            }
            "fullscreen" => {
                self.full = !self.full;
                crate::window::post(self.hwnd, crate::window::FULL);
            }
            "next_pane" => {
                let p = self.panes();
                let at = p.iter().position(|i| *i == self.at).unwrap_or(0);
                self.select(p[(at + 1) % p.len()]);
            }
            "unsplit" => {
                let g = self.tabs[self.at].group;
                self.tabs.iter_mut().filter(|t| t.group == g).for_each(|t| t.group = None);
                self.leave(g);
                self.resized();
            }
            "broadcast" => {
                self.cast = if self.casting() { None } else { self.tabs[self.at].group };
                self.say(if self.cast.is_some() { "Commands now run in all panes" } else { "Commands run only in the pane where you type" });
            }
            "find" => {
                let t = self.tab();
                match &mut t.find {
                    None => t.find = Some(Find { ed: Editor::default(), hits: vec![], at: 0 }),
                    Some(f) => f.ed.all(),
                }
            }
            "history" => self.recall(),
            "saved" => self.open_saved(),
            "save_command" => {
                let typed = self.tab().ed.text.trim().to_string();
                let last = self.block().and_then(|b| self.with_screen(|sc| sc.blocks[b].text.clone()));
                self.edit_snippet(self.snippets.len(), if typed.is_empty() { last.unwrap_or_default() } else { typed });
            }
            "copy" => self.copy(),
            "paste" => self.paste(),
            "copy_output" | "copy_markdown" | "save_output" => {
                let old = self.tab().picked;
                self.tab().picked = self.block();
                self.act(match id { "copy_output" => Act::CopyOutput, "copy_markdown" => Act::CopyMarkdown, _ => Act::SaveOutput });
                self.tab().picked = old;
                if id == "copy_output" {
                    self.say("Output copied");
                }
            }
            "ask_assistant" => self.assistant(),
            "clear" => self.clear(),
            "open_folder" => crate::window::shell(&self.tabs[self.at].folder()),
            "upload" => self.upload(),
            "download" => self.want("Download a file", "It is saved in your Downloads folder.", "File", "name or path on the server", "Download", Want::Download),
            "edit_remote" => self.want("Edit a file of the server", "It opens in your editor on this PC. After you save it there, Swishell uploads it. The first time it asks.", "File", "name or path on the server", "Open", Want::EditRemote),
            "add_server" => self.edit_server(None, None),
            "hide_secrets" => {
                let on = !self.cfg.hide_secrets;
                self.set("hide_secrets", json!(on));
                self.say(if on { "Secrets are hidden on the screen" } else { "Secrets are visible again" });
            }
            "zoom_in" => self.zoom(1.0),
            "zoom_out" => self.zoom(-1.0),
            "zoom_reset" => self.zoom(0.0),
            _ => {}
        }
    }

    /// The rest of `App::act`.
    pub fn act_more(&mut self, a: Act) {
        match a {
            Act::GoTab(id) => self.show_tab(id),
            Act::Set(k, v) => self.set(k, v),
            Act::Page(_) | Act::Record(_) | Act::Standard(_) | Act::Write(_) | Act::Read(_) => self.page_act(a),
            Act::Snippet(i) => {
                let Some(s) = self.snippets.get(i).cloned() else { return };
                self.page = None;
                if self.busy() {
                    return self.say("Saved commands go into the input box. A program is still running here.");
                }
                let t = self.tab();
                t.ed.set(&s.cmd);
                t.hint.clear();
                if let Some(r) = store::blank(&s.cmd, 0) {
                    t.filling = true;
                    t.ed.go(r.start, false);
                    t.ed.go(r.end, true);
                }
            }
            Act::EditSnippet(i) => self.edit_snippet(i, String::new()),
            Act::RemoveSnippet(i) if i < self.snippets.len() => {
                self.snippets.remove(i);
                self.save_snippets();
            }
            Act::RemoveShell(i) if i < self.cfg.shells.len() => {
                self.cfg.shells.remove(i);
                self.store_settings();
            }
            Act::SaveCommand => self.perform_on_picked(|a, t| a.edit_snippet(a.snippets.len(), t)),
            Act::Important(s) => {
                if let Some(x) = self.servers.iter_mut().find(|x| **x == s) {
                    x.important = !x.important;
                }
                for t in &mut self.tabs {
                    if let Some(x) = t.server.as_mut().filter(|x| **x == s) {
                        x.important = !s.important;
                    }
                }
                if let Err(e) = ssh::save(&self.servers) {
                    self.say(format!("The list could not be saved: {e}"));
                }
            }
            Act::AskAssistant => self.assistant(),
            Act::CopyMarkdown => {
                let Some(b) = self.block() else { return };
                let t = self.with_screen(|sc| { let b = &sc.blocks[b]; format!("```\n{}\n\n{}\n```\n", b.text.trim_end(), b.output()) }).unwrap_or_default();
                // Such text usually goes to other people.
                paste::put(self.hwnd, &safety::masked(&t));
                self.say("Copied as Markdown. Secrets are replaced by dots.");
            }
            Act::SaveOutput => {
                let Some(t) = self.block().and_then(|b| self.with_screen(|sc| sc.blocks[b].output())) else { return };
                let w = self.hwnd.0 as isize;
                thread::spawn(move || {
                    if let Some(p) = crate::window::save_as(w, "Save output", "output.txt") {
                        let _ = std::fs::write(p, t);
                    }
                });
            }
            Act::Choose(what) => self.choose_for(what),
            Act::Open(u) => if u.starts_with("https://") || u.starts_with("mailto:") { crate::window::browse(&u) } else { crate::window::shell(&u) },
            Act::Press(what) => self.pressed(what),
            _ => {}
        }
        self.redraw();
    }

    fn perform_on_picked(&mut self, f: impl FnOnce(&mut App, String)) {
        if let Some(t) = self.block().and_then(|b| self.with_screen(|sc| sc.blocks[b].text.clone())) {
            f(self, t);
        }
    }

    fn pressed(&mut self, what: &'static str) {
        let folder = store::folder();
        match what {
            "close_page" => self.page_back(),
            "settings_file" => {
                self.store_settings();
                self.open_editor(&folder.join("settings.json").to_string_lossy());
            }
            "settings_folder" => crate::window::shell(&folder.to_string_lossy()),
            "reset" => self.sure_first("Reset all settings?", "Colours, shortcuts and all other settings go back to how they were in the beginning. Saved servers, commands and history stay.", "Reset", what),
            "clear_history" => self.sure_first("Clear the history?", "All commands that Swishell remembers on this PC are deleted. This cannot be undone.", "Clear", what),
            "new_theme" => {
                let dir = folder.join("themes");
                let p = (1..).map(|n| dir.join(if n == 1 { "my-theme.json".into() } else { format!("my-theme-{n}.json") })).find(|p| !p.exists()).unwrap();
                let text = theme::EXAMPLE.replace("My theme", &p.file_stem().unwrap().to_string_lossy().replace("my-theme", "My theme").replace('-', " "));
                match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&p, text)) {
                    Ok(()) => self.open_editor(&p.to_string_lossy()),
                    Err(e) => self.say(format!("The theme could not be written: {e}")),
                }
                self.apply();
            }
            "themes" => {
                self.apply();
                let bad = theme::all().1;
                self.say(if bad.is_empty() { format!("{} themes", self.themes.len()) } else { bad.join("  ") });
            }
            "add_shell" => self.want("Add a shell or program", "", "Name", "", "Add", Want::Shell),
            "import" => {
                let t = std::fs::read_to_string(store::home().join(".ssh\\config")).unwrap_or_default();
                let new: Vec<Server> = ssh::import(&t).into_iter().map(|s| Server { user: if s.user.is_empty() { std::env::var("USERNAME").unwrap_or_default() } else { s.user }, ..s }).filter(|s| s.check().is_ok() && !self.servers.iter().any(|x| (&x.user, &x.host, x.port) == (&s.user, &s.host, s.port))).collect();
                let n = new.len();
                self.servers.extend(new);
                match ssh::save(&self.servers) {
                    Ok(()) => self.say(match n { 0 => "Nothing new in the file .ssh\\config".into(), 1 => "1 connection added".into(), n => format!("{n} connections added") }),
                    Err(e) => self.say(format!("The list could not be saved: {e}")),
                }
            }
            "explorer_add" | "explorer_remove" => {
                if let Err(e) = install::explorer(what == "explorer_add") {
                    self.say(format!("Windows did not change the menu: {e}"));
                }
            }
            _ => {}
        }
    }

    fn sure_first(&mut self, title: &str, text: &str, yes: &'static str, what: &'static str) {
        let mut d = Dialog::new(title, text, &["Cancel", yes], Ask::Sure(what));
        d.focus = Part::Button(0);
        self.dlg.push(d);
    }

    /// The user has said yes.
    pub fn sure(&mut self, what: &str) {
        match what {
            "reset" => {
                self.cfg = store::Config { shells: std::mem::take(&mut self.cfg.shells), ..Default::default() };
                self.store_settings();
            }
            "clear_history" => {
                self.hist.all.clear();
                // An empty file, so that the history of PowerShell is not taken over again.
                if let Err(e) = store::save("history.jsonl", "") {
                    self.say(format!("The history could not be deleted: {e}"));
                }
            }
            _ => {}
        }
    }

    // ---- questions for a name ----

    fn want(&mut self, title: &str, text: &str, label: &'static str, ghost: &'static str, yes: &'static str, w: Want) {
        let mut d = Dialog::new(title, text, &["Cancel", yes], Ask::Name(w));
        // Selected text is probably the name.
        let t = match self.tabs[self.at].sel {
            Some((a, b)) if a != b && matches!(w, Want::Download | Want::EditRemote) => self.with_screen(|sc| block::copy(&sc.blocks, a.min(b), a.max(b))).unwrap_or_default(),
            _ => String::new(),
        };
        d.fields.push(Field { label, ed: Editor::new(t.trim().lines().next().unwrap_or("")), hidden: false, ghost });
        if w == Want::Shell {
            d.fields.push(Field { label: "Command", ed: Editor::default(), hidden: false, ghost: "C:\\path\\program.exe with options" });
        }
        d.focus = Part::Field(0);
        self.dlg.push(d);
    }

    fn edit_snippet(&mut self, i: usize, cmd: String) {
        let s = self.snippets.get(i).cloned().unwrap_or(Snippet { name: String::new(), cmd });
        let mut d = Dialog::new(if i < self.snippets.len() { "Edit saved command" } else { "Save a command" }, "Words in braces are blanks that you fill in later: ssh {user}@{host}", &["Cancel", "Save"], Ask::Name(Want::Snippet(i)));
        d.fields = vec![Field { label: "Name", ed: Editor::new(&s.name), hidden: false, ghost: "What it does" }, Field { label: "Command", ed: Editor::new(&s.cmd), hidden: false, ghost: "" }];
        d.focus = Part::Field(0);
        self.dlg.push(d);
    }

    /// The dialog that asked for a name was closed with yes.
    pub fn named(&mut self, w: Want, v: Vec<String>) {
        if v.iter().any(|t| t.is_empty()) {
            return self.say("Nothing done: a field was empty.");
        }
        match w {
            Want::Download => self.fetch(&v[0], false),
            Want::EditRemote => self.fetch(&v[0], true),
            Want::Snippet(i) => {
                let s = Snippet { name: v[0].clone(), cmd: v[1].clone() };
                match self.snippets.get_mut(i) {
                    Some(x) => *x = s,
                    None => self.snippets.push(s),
                }
                self.save_snippets();
                self.say("Command saved");
            }
            Want::Shell => {
                self.cfg.shells.retain(|s| s.name != v[0]);
                self.cfg.shells.push(store::Shell { name: v[0].clone(), command: v[1].clone() });
                self.store_settings();
            }
        }
    }

    fn save_snippets(&mut self) {
        if let Err(e) = store::save("commands.json", &serde_json::to_string_pretty(&self.snippets).unwrap()) {
            self.say(format!("The commands could not be saved: {e}"));
        }
    }

    /// Lists to choose from, for the settings page.
    fn choose_for(&mut self, what: &'static str) {
        let entry = |label: String, act| action::Entry { icon: ' ', label, note: String::new(), act };
        match what {
            "font" => self.palette = Some(action::Palette::new(self.f.families().into_iter().map(|n| action::Entry { icon: if n == self.cfg.font { '\u{E73E}' } else { ' ' }, ..entry(n.clone(), Act::Set("font", json!(n))) }).collect(), "Search fonts")),
            _ => {
                let (post, w) = (self.post.clone(), self.hwnd.0 as isize);
                thread::spawn(move || {
                    if let Some(p) = crate::window::choose_folder(w, "Start folder") {
                        post.send(Ev::Chosen(what, p));
                    }
                });
            }
        }
    }

    // ---- settings ----

    pub fn set(&mut self, key: &str, v: Value) {
        if serde_json::to_value(&self.cfg).unwrap()[key] == v {
            return;
        }
        if self.cfg.set(key, v) {
            self.store_settings();
        } else {
            self.say("This value does not fit here, so nothing was changed.");
        }
    }

    /// Writes the settings and lets them take effect.
    pub fn store_settings(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.say(format!("The settings could not be saved: {e}"));
        }
        self.stamp = store::stamp();
        self.apply();
    }

    /// Reads the settings again if another program or window has changed them.
    pub fn reread(&mut self) {
        let now = store::stamp();
        if now.is_some() && now != self.stamp {
            let (c, bad) = store::config();
            (self.cfg, self.stamp) = (c, now);
            self.apply();
            if !bad.is_empty() {
                self.say(format!("Settings not understood: {}. Swishell uses its own values for them.", bad.join(", ")));
            }
        }
    }

    /// Lets the settings take effect.
    pub fn apply(&mut self) {
        self.themes = theme::all().0;
        let c = &self.cfg;
        let name = if c.follow_windows && !theme::windows_dark() { &c.light_theme } else { &c.theme };
        let mut t = self.themes.iter().find(|t| t.name == *name).unwrap_or(&self.themes[0]).clone();
        if let Ok(a) = u32::from_str_radix(c.accent.trim_start_matches('#'), 16) {
            t = t.accented(a);
        }
        let (dark, edge) = (t.dark, t.edge);
        theme::set(t);
        block::MAX_LINES.store(c.kept_lines as usize, Relaxed);
        self.f.look(&c.font, c.line_height);
        self.f.set(c.font_size, self.f.scale);
        if !self.hwnd.is_invalid() {
            crate::window::look(self.hwnd, dark, edge, c.opacity);
            if !crate::window::hotkey(self.hwnd, &c.hotkey) {
                self.say("Another program already uses the keys that show and hide Swishell.");
            }
        }
        self.resized();
    }

    // ---- safety ----

    /// Saved server on which the innermost shell of a tab runs.
    pub fn server_of(&self, i: usize) -> Option<&Server> {
        let t = &self.tabs[i];
        let s = t.reach.as_ref().map(|r| &r.server).filter(|_| self.remote(i)).or(t.server.as_ref())?;
        self.servers.iter().find(|x| (&x.user, &x.host, x.port) == (&s.user, &s.host, s.port)).or(Some(s))
    }

    /// The shell runs on another machine.
    fn remote(&self, i: usize) -> bool {
        let t = &self.tabs[i];
        let here = matches!(t.kind, Kind::Wsl(_)) as usize;
        t.ses.as_ref().is_some_and(|s| { let sc = s.lock(); sc.levels.iter().filter(|l| l.host.is_some()).count() > here })
    }

    pub fn important(&self, i: usize) -> bool {
        self.server_of(i).is_some_and(|s| s.important)
    }

    /// Where a command would run, in words.
    pub fn place(&self, i: usize) -> String {
        self.server_of(i).map_or_else(|| self.tabs[i].ses.as_ref().and_then(|s| s.lock().host().cloned()).unwrap_or("this PC".into()), |s| s.label().into())
    }

    /// Says what a command would destroy, if the settings want a question there.
    pub fn risk(&self, to: &[usize], cmd: &str) -> Option<&'static str> {
        let why = safety::destructive(cmd)?;
        to.iter().any(|i| match self.cfg.guard.as_str() {
            "never" => false,
            "everywhere" => true,
            "servers" => self.remote(*i),
            _ => self.important(*i),
        }).then_some(why)
    }

    // ---- files of servers ----

    /// Gets a file from the server into the Downloads folder, or opens it for editing.
    fn fetch(&mut self, name: &str, edit: bool) {
        let t = &self.tabs[self.at];
        let (Some(r), Some(s)) = (t.reach.clone().filter(|_| self.on_server()), &t.ses) else { return };
        let (at, home) = { let sc = s.lock(); (sc.dir.clone(), sc.home.clone()) };
        let name = name.trim_matches(['\'', '"']);
        let name = name.strip_prefix("~/").map_or(name.to_string(), |n| format!("{home}/{n}"));
        let (dir, file) = match name.rsplit_once('/') {
            Some(("", f)) => ("/".to_string(), f.to_string()),
            Some((d, f)) if d.starts_with('/') => (d.into(), f.into()),
            Some((d, f)) => (format!("{}/{d}", at.trim_end_matches('/')), f.into()),
            None => (at, name.clone()),
        };
        let odd = |c: char| c.is_control() || "<>:\"\\|?*".contains(c);
        if file.is_empty() || file == "." || file == ".." || edit && (file.contains(odd) || file.ends_with(['.', ' '])) {
            return self.say(format!("\"{file}\" cannot be a file name in Windows."));
        }
        let local = if edit {
            store::folder().join("remote").join(session::random()).join(&file)
        } else {
            let safe: String = file.chars().map(|c| if odd(c) { '_' } else { c }).collect();
            free(&store::home().join("Downloads"), &safe)
        };
        if let Err(e) = std::fs::create_dir_all(local.parent().unwrap()) {
            return self.say(format!("The folder could not be made: {e}"));
        }
        self.say(format!("Getting {file} ..."));
        let (id, post, pass) = (self.tabs[self.at].id, self.post.clone(), self.tabs[self.at].pass.clone());
        thread::spawn(move || {
            let (own, ask, code, stop) = (r.server.clone(), post.clone(), session::random(), Arc::new(AtomicBool::new(false)));
            let secret = move |about| ssh::kept(&own).or_else(|| pass.clone().filter(|p| p.0 == about).map(|p| p.1));
            let got = ssh::Answers::new(r.server.clone(), secret, move |q| ask.send(Ev::Ask(id, q))).map_err(|e| e.message()).and_then(|a| {
                let c = ssh::carrier(&r.server, r.typed.as_ref(), &a, ssh::give(&dir, &file, &code))?;
                ssh::download(c, &r.server, &code, &local, &stop, |pid| a.ssh.store(pid, SeqCst))
            });
            let edit = edit.then(|| Remote { tab: id, path: local.clone(), dir, reach: r, when: None, yes: false });
            post.send(Ev::Fetched(id, got.map(|_| local), edit));
        });
    }

    pub fn fetched(&mut self, id: u64, r: Result<PathBuf, String>, edit: Option<Remote>) {
        match (r, edit) {
            (Err(e), _) => self.dlg.push(Dialog::new("The file did not come", e, &["Close"], Ask::Told)),
            (Ok(p), None) => self.say(format!("Saved as {}", p.display())),
            (Ok(p), Some(mut m)) if self.tabs.iter().any(|t| t.id == id) => {
                m.when = changed(&p);
                self.remotes.push(m);
                self.open_editor(&p.to_string_lossy());
                self.say("Swishell uploads the file after you save it. Keep this tab open.");
            }
            _ => {}
        }
    }

    /// Looks for saved files that came from a server. Returns when to look again.
    pub fn watch(&mut self) -> Option<Duration> {
        for n in 0..self.remotes.len() {
            let r = &self.remotes[n];
            let now = changed(&r.path);
            let Some(i) = self.tabs.iter().position(|t| t.id == r.tab) else { continue };
            // While another upload runs, this one waits.
            if now.is_none() || now == r.when || self.tabs[i].up.is_some() {
                continue;
            }
            let (path, dir, reach) = (r.path.clone(), r.dir.clone(), r.reach.clone());
            self.remotes[n].when = now;
            self.send_files(i, vec![path], dir, reach);
        }
        (!self.remotes.is_empty()).then_some(Duration::from_secs(1))
    }

    // ---- other programs ----

    /// Opens a file, with `:12:5` after its name if a line is known.
    pub fn open_editor(&mut self, at: &str) {
        let (file, line) = split_place(at);
        let own = ssh::split(&self.cfg.editor);
        let run = |p: &str, args: &[&str]| Command::new(p).args(args).spawn().is_ok();
        let ok = match own.split_first() {
            Some((p, more)) => {
                let args: Vec<&str> = more.iter().map(|s| s.as_str()).chain([file]).collect();
                run(p, &args) || run(&format!("{p}.cmd"), &args)
            }
            None => {
                let var = |n: &str, rest: &str| std::env::var_os(n).map(|p| PathBuf::from(p).join(rest)).filter(|p| p.exists());
                match var("LOCALAPPDATA", "Programs\\Microsoft VS Code\\Code.exe").or_else(|| var("ProgramFiles", "Microsoft VS Code\\Code.exe")) {
                    Some(p) => run(&p.to_string_lossy(), &["-g", &format!("{file}{line}")]),
                    None => run("notepad.exe", &[file]),
                }
            }
        };
        if !ok {
            self.say(format!("The editor could not start. The file is {file}"));
        }
    }

    /// Puts a question about the last command into the input box of a new tab. The user sends it.
    fn assistant(&mut self) {
        let Some(b) = self.block() else { return };
        if self.cfg.assistant.trim().is_empty() {
            self.page = Some(crate::settings::Settings::at("AI assistant"));
            return self.say("Enter the command of your assistant first.");
        }
        let place = self.place(self.at);
        let Some(t) = self.with_screen(|sc| {
            let b = &sc.blocks[b];
            let out = b.output();
            let l: Vec<&str> = out.lines().collect();
            let cut = l.len().saturating_sub(300);
            format!("Command: {}\nExit code: {}\nFolder: {}\nMachine: {place}\n\nOutput{}:\n{}\n", b.text, b.code.map_or("unknown".into(), |c| c.to_string()), b.dir, if cut > 0 { " (last 300 lines)" } else { "" }, l[cut..].join("\n"))
        }) else { return };
        let file = store::folder().join("question.txt");
        if let Err(e) = store::save("question.txt", &safety::masked(&t)) {
            return self.say(format!("The question could not be written: {e}"));
        }
        let kind = self.default_kind();
        let kind = if matches!(kind, Kind::PowerShell | Kind::Pwsh | Kind::GitBash) { kind } else { Kind::PowerShell };
        let dir = self.tabs[self.at].folder();
        let line = format!("{} \"Read the file {}. It holds a command that I ran and its output. Explain what went wrong and how to fix it.\"", self.cfg.assistant.trim(), file.display().to_string().replace('\\', "/"));
        self.open(kind, Some(dir));
        self.tab().ed.set(&line);
        self.say("Press Enter to send the question.");
    }

    /// Shows progress of programs and uploads in the taskbar.
    pub fn taskbar(&mut self) {
        let now = (0..self.tabs.len()).find_map(|i| self.tabs[i].progress.or(self.tabs[i].up.as_ref().and_then(|u| u.percent).map(|p| (p, false))));
        if now != self.bar {
            self.bar = now;
            crate::window::progress(self.hwnd, now);
        }
    }

    /// Starts the program of a tab again, below the old blocks.
    pub fn again(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        t.error = None;
        if let Some(s) = t.ses.take() {
            t.old = std::mem::take(&mut s.lock().blocks);
        }
        t.theirs = None;
        self.start(i);
    }
}

fn changed(p: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// A name in `dir` that is not taken yet.
fn free(dir: &Path, name: &str) -> PathBuf {
    let (stem, end) = name.rsplit_once('.').filter(|n| !n.0.is_empty()).map_or((name, String::new()), |(a, b)| (a, format!(".{b}")));
    (1..).map(|n| dir.join(if n == 1 { name.into() } else { format!("{stem} ({n}){end}") })).find(|p| !p.exists()).unwrap()
}

/// Removes files of servers that were edited on an earlier day.
pub fn tidy() {
    let old = std::time::SystemTime::now() - Duration::from_secs(7 * 24 * 3600);
    for d in std::fs::read_dir(store::folder().join("remote")).into_iter().flatten().flatten() {
        if d.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < old) {
            let _ = std::fs::remove_dir_all(d.path());
        }
    }
}

/// Names of the Linux distributions under Windows. Read once: asking wsl.exe takes long.
fn linux() -> Vec<String> {
    use std::sync::OnceLock;
    static ALL: OnceLock<Vec<String>> = OnceLock::new();
    ALL.get_or_init(|| install::values("Software\\Microsoft\\Windows\\CurrentVersion\\Lxss", "DistributionName").into_iter().filter(|n| !n.starts_with("docker-desktop")).collect()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_free_names() {
        let d = std::env::temp_dir().join(format!("swishell-free-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.tar.gz"), "").unwrap();
        std::fs::write(d.join(".env"), "").unwrap();
        assert_eq!((free(&d, "a.tar.gz"), free(&d, ".env"), free(&d, "b")), (d.join("a.tar (2).gz"), d.join(".env (2)"), d.join("b")));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
