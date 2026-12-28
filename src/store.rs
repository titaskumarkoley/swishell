//! Files in `%USERPROFILE%\.swishell`: settings, window place, command history.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    ops::Range,
    path::PathBuf,
};

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or("C:\\".into()))
}

/// Swishell's own folder. `SWISHELL_HOME` moves it, for tests.
pub fn folder() -> PathBuf {
    let d = std::env::var_os("SWISHELL_HOME").map_or_else(|| home().join(".swishell"), PathBuf::from);
    let _ = fs::create_dir_all(&d);
    d
}

/// Writes a file so that a crash in between cannot leave half of it.
pub fn save(name: &str, text: &str) -> std::io::Result<()> {
    let (to, new) = (folder().join(name), folder().join(format!("{name}.{}.new", std::process::id())));
    fs::write(&new, text)?;
    fs::rename(&new, to)
}

/// A shell or program that the user added.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Shell {
    pub name: String,
    pub command: String,
}

/// Everything on the settings page. `settings.json` holds it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub theme: String,
    /// Used while Windows is set to light apps, if `follow_windows` is on.
    pub light_theme: String,
    pub follow_windows: bool,
    /// `#RRGGBB`, or empty for the one of the theme.
    pub accent: String,
    pub font: String,
    pub font_size: f32,
    pub line_height: f32,
    /// Cursor of the input box: `beam`, `block` or `underline`.
    pub cursor: String,
    /// Percent.
    pub opacity: u32,
    /// Lift colours of programs that can hardly be read.
    pub readable: bool,
    pub compact: bool,

    /// `powershell`, `pwsh`, `git-bash`, `cmd`, `wsl:<name>`, or the name of one in `shells`.
    pub shell: String,
    pub shells: Vec<Shell>,
    pub start_folder: String,
    pub restore: bool,
    pub hotkey: String,

    pub copy_on_select: bool,
    /// `menu` or `paste`.
    pub right_click: String,
    pub warn_paste: bool,
    pub confirm_close: bool,
    pub kept_lines: u32,
    /// Command that opens files. Empty: VS Code if it is there, otherwise Notepad.
    pub editor: String,

    /// `ask` or `always`: turn on blocks after a typed `ssh`.
    pub remote_blocks: String,
    pub reconnect: bool,
    /// Where destructive commands need a yes: `important`, `servers`, `everywhere` or `never`.
    pub guard: String,

    pub notify_agent: bool,
    pub notify_long: bool,
    /// Seconds.
    pub long_after: u32,
    /// Command line tool that gets asked about failed commands.
    pub assistant: String,

    pub save_history: bool,
    pub hide_secrets: bool,
    /// Own shortcuts: action and keys. An empty text turns the shortcut off.
    pub keys: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "Swishell Black".into(), light_theme: "Swishell Light".into(), follow_windows: false, accent: String::new(), font: "Hack".into(), font_size: 14.0, line_height: 1.0, cursor: "beam".into(), opacity: 100, readable: true, compact: false,
            shell: "powershell".into(), shells: vec![], start_folder: String::new(), restore: false, hotkey: String::new(),
            copy_on_select: false, right_click: "menu".into(), warn_paste: true, confirm_close: true, kept_lines: 100_000, editor: String::new(),
            remote_blocks: "ask".into(), reconnect: true, guard: "important".into(),
            notify_agent: true, notify_long: true, long_after: 30, assistant: String::new(),
            save_history: true, hide_secrets: false, keys: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Changes one setting. Says no to a value that does not fit.
    pub fn set(&mut self, key: &str, v: Value) -> bool {
        let one_of = |l: &[&str]| v.as_str().is_some_and(|v| l.contains(&v));
        let within = |a: f64, b: f64| v.as_f64().is_some_and(|v| (a..=b).contains(&v));
        let fits = match key {
            "font_size" => within(6.0, 48.0),
            "line_height" => within(0.8, 2.0),
            "opacity" => within(40.0, 100.0),
            "kept_lines" => within(1000.0, 1_000_000.0),
            "long_after" => within(1.0, 86_400.0),
            "cursor" => one_of(&["beam", "block", "underline"]),
            "right_click" => one_of(&["menu", "paste"]),
            "remote_blocks" => one_of(&["ask", "always"]),
            "guard" => one_of(&["important", "servers", "everywhere", "never"]),
            "accent" => v.as_str().is_some_and(|v| v.is_empty() || v.len() == 7 && v.starts_with('#') && u32::from_str_radix(&v[1..], 16).is_ok()),
            "start_folder" => v.as_str().is_some_and(|v| v.is_empty() || PathBuf::from(v).is_dir()),
            "font" | "theme" | "light_theme" | "shell" => v.as_str().is_some_and(|v| !v.trim().is_empty()),
            _ => true,
        };
        let mut all = serde_json::to_value(&*self).unwrap();
        if !fits || all.get(key).is_none() {
            return false;
        }
        all[key] = v;
        serde_json::from_value(all).map(|c| *self = c).is_ok()
    }

    pub fn save(&self) -> std::io::Result<()> {
        save("settings.json", &serde_json::to_string_pretty(self).unwrap())
    }
}

/// Reads the settings. Returns the names of those that make no sense. They keep Swishell's own value.
pub fn parse(t: &str) -> (Config, Vec<String>) {
    let mut c = Config::default();
    match serde_json::from_str::<serde_json::Map<String, Value>>(t.trim_start_matches('\u{feff}')) {
        Ok(m) => {
            let bad = m.into_iter().filter_map(|(k, v)| (!c.set(&k, v)).then_some(k)).collect();
            (c, bad)
        }
        Err(e) => (c, vec![format!("settings.json ({e})")]),
    }
}

/// When the settings file was changed last.
pub fn stamp() -> Option<std::time::SystemTime> {
    fs::metadata(folder().join("settings.json")).and_then(|m| m.modified()).ok()
}

pub fn config() -> (Config, Vec<String>) {
    fs::read_to_string(folder().join("settings.json")).map_or_else(|_| Default::default(), |t| parse(&t))
}

/// A command that the user keeps under a name. `{word}` in it is a blank to fill in.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Snippet {
    pub name: String,
    pub cmd: String,
}

pub fn snippets() -> Vec<Snippet> {
    fs::read_to_string(folder().join("commands.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The next blank such as `{pod}` at or after `from`. `${HOME}`, `{{.Name}}` and `{a,b}` are something else.
pub fn blank(t: &str, from: usize) -> Option<Range<usize>> {
    let find = |from: usize| t[from..].match_indices('{').map(|(i, _)| from + i).find_map(|i| {
        let end = i + 1 + t[i + 1..].find(|c: char| !(c.is_alphanumeric() || " _-".contains(c)))?;
        (end > i + 1 && t[end..].starts_with('}') && !t[..i].ends_with(['$', '{', '@']) && !t[end + 1..].starts_with('}')).then_some(i..end + 1)
    });
    find(from).or_else(|| find(0))
}

/// What Swishell remembers between two starts, apart from settings.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct State {
    /// Left, top, width, height in pixels, and whether the window filled the screen.
    pub window: Option<(i32, i32, i32, i32, bool)>,
    /// Repositories where the user ran git here. Only there Swishell starts `git status` by itself.
    pub repos: Vec<String>,
    /// Tabs of the last window: shell or server, folder, own name.
    pub tabs: Vec<(String, String, String)>,
}

pub fn state() -> State {
    fs::read_to_string(folder().join("state.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    #[serde(rename = "c")]
    pub cmd: String,
    #[serde(rename = "d", default)]
    pub dir: String,
}

/// Commands of this PC, oldest first.
#[derive(Default)]
pub struct History {
    pub all: Vec<Entry>,
}

const MOST: usize = 20_000;

/// Commands with these words may hold a secret and are never kept.
pub fn secret(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    ["password", "passwd", "token", "secret", "apikey", "api_key", "api-key"].iter().any(|w| c.contains(w))
}

/// Reads the history of a server: before each command stand its number and the character 1E.
pub fn theirs(t: &str) -> Vec<Entry> {
    let number = |l: &str| l.trim().trim_end_matches('*').parse::<u32>().is_ok();
    t.split('\u{1e}').skip(1).map(|c| c.rsplit_once('\n').filter(|(_, l)| number(l)).map_or(c, |(c, _)| c).trim_end()).filter(|c| !c.is_empty() && !secret(c)).map(|c| Entry { cmd: c.into(), dir: String::new() }).collect()
}

impl History {
    /// Reads Swishell's own history. On the first start it takes over PowerShell's.
    pub fn load() -> Self {
        let file = folder().join("history.jsonl");
        if let Ok(t) = fs::read_to_string(&file) {
            let mut all: Vec<Entry> = t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
            if all.len() > MOST {
                all.drain(..all.len() - MOST / 2);
                let _ = save("history.jsonl", &all.iter().map(|e| serde_json::to_string(e).unwrap() + "\n").collect::<String>());
            }
            return Self { all };
        }
        let old = home().join("AppData\\Roaming\\Microsoft\\Windows\\PowerShell\\PSReadLine\\ConsoleHost_history.txt");
        let t = fs::read(old).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        // PSReadLine marks a line break inside a command with a backtick at the end of the line.
        let joined = t.replace("\r\n", "\n").replace("`\n", "\u{1}");
        let all: Vec<Entry> = joined.lines().map(|l| l.replace('\u{1}', "\n")).filter(|c| !c.trim().is_empty() && !secret(c)).map(|cmd| Entry { cmd, dir: String::new() }).collect();
        let _ = save("history.jsonl", &all.iter().map(|e| serde_json::to_string(e).unwrap() + "\n").collect::<String>());
        Self { all }
    }

    /// `keep`: also in the file, for the next start.
    pub fn add(&mut self, cmd: &str, dir: &str, keep: bool) {
        if cmd.trim().is_empty() || cmd.starts_with(' ') || secret(cmd) {
            return;
        }
        let e = Entry { cmd: cmd.trim_end().into(), dir: dir.into() };
        if self.all.last() == Some(&e) {
            return;
        }
        // Other Swishell windows write to the same file, so only add to it.
        if keep && let Ok(mut f) = fs::OpenOptions::new().append(true).create(true).open(folder().join("history.jsonl")) {
            let _ = f.write_all((serde_json::to_string(&e).unwrap() + "\n").as_bytes());
        }
        self.all.push(e);
    }

    /// How often each word came next after `start`.
    pub fn after(&self, start: &str) -> HashMap<&str, u32> {
        let mut n = HashMap::new();
        for w in self.all.iter().filter_map(|e| e.cmd.strip_prefix(start)?.split_whitespace().next()) {
            *n.entry(w).or_default() += 1;
        }
        n
    }

    /// Best command that starts with `start`: from the same folder first, then the latest.
    pub fn suggest(&self, start: &str, dir: &str) -> Option<&str> {
        let fits = |e: &&Entry| e.cmd.len() > start.len() && e.cmd.starts_with(start);
        let hit = self.all.iter().rev().filter(|e| e.dir == dir).find(fits).or_else(|| self.all.iter().rev().find(fits));
        hit.map(|e| e.cmd.as_str())
    }

    /// Commands that contain all words of `find`, newest first, each once. Those from `dir` come first.
    pub fn search(&self, find: &str, dir: &str) -> Vec<&Entry> {
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(|w| w.into()).collect();
        let mut seen: HashMap<&str, ()> = HashMap::new();
        let mut v: Vec<&Entry> = self.all.iter().rev().filter(|e| { let c = e.cmd.to_lowercase(); words.iter().all(|w| c.contains(w)) && seen.insert(&e.cmd, ()).is_none() }).collect();
        if !dir.is_empty() {
            v.sort_by_key(|e| e.dir != dir);
        }
        v.truncate(200);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_settings_and_reports_bad_ones() {
        let t = serde_json::to_string(&Config::default()).unwrap();
        assert_eq!(parse(&t), (Config::default(), vec![]));
        let (c, mut bad) = parse(r##"{"font_size": 200, "shell": "git-bash", "font": "Cascadia Mono", "colour": 3, "start_folder": "C:\\Windows", "accent": "#12G", "opacity": "x", "keys": {"new_tab": "Ctrl+N"}}"##);
        assert_eq!((c.shell.as_str(), c.font.as_str(), c.font_size, c.start_folder.as_str(), c.keys["new_tab"].as_str()), ("git-bash", "Cascadia Mono", 14.0, "C:\\Windows", "Ctrl+N"));
        bad.sort();
        assert_eq!(bad, ["accent", "colour", "font_size", "opacity"]);
        assert!(parse("{").1[0].starts_with("settings.json"));
    }

    #[test]
    fn documentation_names_every_setting() {
        let doc = include_str!("../docs/settings.md");
        for (k, v) in serde_json::to_value(Config::default()).unwrap().as_object().unwrap() {
            let v = if v.as_f64() == Some(1.0) { "1.0".into() } else { v.to_string().trim_end_matches(".0").to_string() };
            assert!(doc.contains(&format!("| `{k}` | `{v}` |")), "{k} {v}");
        }
    }

    #[test]
    fn finds_blanks() {
        let t = "kubectl logs {pod} -n {name space} ${HOME} {{.Names}} {a,b} {}";
        assert_eq!(blank(t, 0), Some(13..18));
        assert_eq!(blank(t, 18).map(|r| &t[r]), Some("{name space}"));
        assert_eq!(blank(t, 40), Some(13..18));
        assert_eq!(blank("echo ${A} stash@{0}", 0), None);
    }

    #[test]
    fn suggests_from_the_same_folder_first() {
        let e = |c: &str, d: &str| Entry { cmd: c.into(), dir: d.into() };
        let h = History { all: vec![e("npm run dev", "A"), e("npm test", "B"), e("npm run build", "C"), e("npm test", "C")] };
        assert_eq!(h.suggest("npm", "A"), Some("npm run dev"));
        assert_eq!(h.suggest("npm r", "B"), Some("npm run build"));
        assert_eq!(h.suggest("npm test", "B"), None);
        assert_eq!(h.search("N test", "").len(), 1);
        assert_eq!(h.search("run", "A").iter().map(|e| e.cmd.as_str()).collect::<Vec<_>>(), ["npm run dev", "npm run build"]);
        let c: Vec<String> = theirs("  1  \u{1e}ls -la\n  2* \u{1e}for i in 1; do\necho $i; done\n  3  \u{1e}export TOKEN=1\n  4  \u{1e}pm2 list\n").into_iter().map(|e| e.cmd).collect();
        assert_eq!(c, ["ls -la", "for i in 1; do\necho $i; done", "pm2 list"]);
        assert!(secret("setx API_KEY x") && secret("curl -H 'Token: 1'") && !secret("git status"));
    }
}
