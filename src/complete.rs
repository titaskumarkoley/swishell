//! What the `Tab` menu offers: commands and flags from the completion data, files, live values
//! such as git branches, and what the shell's own `Tab` would offer.

use crate::store;
use serde::Deserialize;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock, atomic::AtomicBool},
    time::Duration,
};

/// A command, flag, argument or fixed value. `tools/pack-commands.mjs` explains the letters.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    n: Vec<String>,
    d: String,
    s: Vec<Node>,
    o: Vec<Node>,
    a: Vec<Node>,
    w: Vec<Node>,
    g: Vec<String>,
    i: Option<String>,
    l: Option<String>,
    e: Option<String>,
    r: Option<f32>,
    f: u8,
    h: u8,
    x: u8,
    p: u8,
    m: u8,
    v: u8,
    q: u8,
    c: u8,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Command,
    Value,
    File,
    Folder,
    Flag,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    /// Goes into the input box. `{cursor}` marks where the cursor ends up.
    pub text: String,
    pub label: String,
    pub note: String,
    pub kind: Kind,
    /// Goes in as it is. Other texts get quotes where the shell needs them.
    raw: bool,
    /// What follows: a space, or nothing where the word goes on.
    end: &'static str,
    rank: i32,
}

impl Item {
    fn new(text: impl Into<String>, note: impl Into<String>, kind: Kind) -> Self {
        let text = text.into();
        Item { label: text.clone(), text, note: note.into(), kind, raw: false, end: if kind == Kind::Folder { "" } else { " " }, rank: 50 }
    }

    /// A command from an earlier line, for `Ctrl+R`.
    pub fn line(cmd: &str, note: &str) -> Self {
        Item { label: cmd.lines().next().unwrap_or("").into(), raw: true, end: "", ..Item::new(cmd, note, Kind::Command) }
    }

    fn from(n: &Node, kind: Kind, word: &str) -> Self {
        // `-` alone gets the long name, which explains itself.
        let long = |s: &&String| s.starts_with(word) && (word.len() > 1 || s.starts_with("--"));
        let name = n.n.iter().find(long).or(n.n.iter().find(|s| s.starts_with(word))).or(n.n.first()).cloned().unwrap_or_default();
        let mut i = Item { label: n.n.join(", "), rank: n.r.unwrap_or(50.0) as i32, ..Item::new(name, n.d.clone(), kind) };
        if let Some(t) = &n.i {
            (i.text, i.raw, i.end) = (t.clone(), true, "");
        } else if let Some(e) = &n.e {
            (i.text, i.end) = (i.text + e, "");
        }
        i
    }
}

// ---- data file ----

struct Data {
    file: PathBuf,
    /// Description, and where the JSON stands in the file.
    all: HashMap<String, (String, u64, usize)>,
    open: HashMap<String, Arc<Node>>,
}

fn data() -> &'static Mutex<Data> {
    static DATA: OnceLock<Mutex<Data>> = OnceLock::new();
    DATA.get_or_init(|| {
        let folder = if cfg!(test) { Path::new(env!("CARGO_MANIFEST_DIR")).join("assets") } else { std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.into())).unwrap_or_default() };
        let file = folder.join("commands.txt");
        let (mut all, mut at) = (HashMap::new(), 0);
        for l in fs::read_to_string(&file).unwrap_or_default().split_inclusive('\n') {
            let mut p = l.trim_end().splitn(3, '\t');
            if let (Some(n), Some(d), Some(j)) = (p.next(), p.next(), p.next()) {
                all.insert(n.to_string(), (d.to_string(), at + (n.len() + d.len() + 2) as u64, j.len()));
            }
            at += l.len() as u64;
        }
        Mutex::new(Data { file, all, open: HashMap::new() })
    })
}

/// Reads the table of contents ahead of the first `Tab`.
pub fn warm() {
    data();
}

fn about(name: &str) -> Option<String> {
    data().lock().unwrap_or_else(|e| e.into_inner()).all.get(name).map(|a| a.0.clone())
}

fn load(name: &str) -> Option<Arc<Node>> {
    let mut d = data().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = d.open.get(name) {
        return Some(n.clone());
    }
    let (at, len) = d.all.get(name).map(|a| (a.1, a.2))?;
    let mut f = File::open(&d.file).ok()?;
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut b = vec![0; len];
    f.read_exact(&mut b).ok()?;
    let n: Arc<Node> = Arc::new(serde_json::from_slice(&b).ok()?);
    d.open.insert(name.into(), n.clone());
    Some(n)
}

// ---- the text in the input box ----

/// The word at the end of a text, and the words of its command before it.
#[derive(Default)]
struct Spot {
    cmd: usize,
    start: usize,
    words: Vec<String>,
    word: String,
    quote: Option<char>,
}

fn spot(t: &str, bash: bool) -> Spot {
    let (mut s, mut open) = (Spot::default(), false);
    let mut it = t.char_indices();
    while let Some((i, c)) = it.next() {
        let next = i + c.len_utf8();
        if let Some(q) = s.quote {
            if c == q {
                s.quote = None;
            } else if c == '\\' && bash && q == '"' {
                s.word.extend(it.next().map(|n| n.1));
            } else {
                s.word.push(c);
            }
            continue;
        }
        let cut = "|;&\n".contains(c) || !open && "(){}".contains(c);
        if cut || c == '<' || c == '>' {
            // After < and > comes a file.
            s.words = if cut { vec![] } else { vec![">".into()] };
            s.word.clear();
            (s.start, open) = (next, false);
            if cut {
                s.cmd = next;
            }
        } else if c.is_whitespace() {
            if std::mem::take(&mut open) {
                s.words.push(std::mem::take(&mut s.word));
            }
            s.start = next;
            if s.words.is_empty() {
                s.cmd = next;
            }
        } else {
            if !std::mem::replace(&mut open, true) {
                s.start = i;
            }
            match c {
                '"' | '\'' => s.quote = Some(c),
                '\\' if bash => s.word.extend(it.next().map(|n| n.1)),
                '`' if !bash => s.word.extend(it.next().map(|n| n.1)),
                _ => s.word.push(c),
            }
        }
    }
    s
}

/// `C:\x\git.exe` is `git`.
fn program(w: &str) -> String {
    let w = w.rsplit(['/', '\\']).next().unwrap_or(w).to_lowercase();
    [".exe", ".cmd", ".bat", ".ps1", ".com"].iter().find_map(|e| w.strip_suffix(e)).unwrap_or(&w).into()
}

/// Names that PowerShell uses for commands of its own. The flags of the Unix program would be wrong there.
fn alias(name: &str) -> bool {
    " cat cd clear compare cp curl diff echo fc foreach h help history kill ls man md mkdir more mount mv popd ps pushd pwd r rd rm rmdir sc set sleep sort start tee type wget where write ".contains(&format!(" {name} "))
}

/// What can stand at a place, and which lookups are needed for the rest.
#[derive(Default)]
pub struct Found {
    /// The word without its quotes, where it starts, and its open quote.
    pub word: String,
    pub start: usize,
    pub quote: Option<char>,
    /// Where the command starts.
    pub cmd: usize,
    /// The word is the name of a program.
    pub program: bool,
    pub items: Vec<Item>,
    /// 1 = files, 2 = folders only.
    pub files: u8,
    pub live: Vec<Live>,
    /// Question for the shell's own `Tab`.
    pub shell: Option<String>,
    bash: bool,
    remote: bool,
    own: bool,
    words: Vec<String>,
}

/// Looks at `t`, the text up to the cursor. `own`: Swishell can list the files itself, which is much faster than asking Git Bash.
pub fn find(t: &str, bash: bool, remote: bool, own: bool) -> Found {
    let s = spot(t, bash);
    let mut f = Found { word: s.word, start: s.start, quote: s.quote, cmd: s.cmd, bash, remote, own, ..Default::default() };
    // NAME=value command
    let n = s.words.iter().take_while(|w| bash && w.split_once('=').is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_'))).count();
    f.command(&s.words[n..], t);
    f
}

impl Found {
    fn command(&mut self, words: &[String], t: &str) {
        self.program = words.is_empty();
        self.words = words.to_vec();
        // Bash wants the words, PowerShell the whole text.
        let ask = if self.bash {
            words.iter().chain([&self.word]).map(|w| format!("={}", w.replace(['\n', '\u{1f}'], " "))).collect::<Vec<_>>().join("\u{1f}")
        } else if words.is_empty() {
            self.word.clone()
        } else {
            t.into()
        };
        let Some(first) = words.first() else {
            self.files = (self.own && self.word.contains(['/', '\\'])) as u8;
            self.shell = Some(ask);
            return;
        };
        let name = program(first);
        // Variables and the like are PowerShell's own business.
        let odd = !self.bash && self.word.starts_with(['$', '@', '[', '(']);
        match load(&name).filter(|_| !odd) {
            Some(n) if !self.bash && alias(&name) => {
                self.files = if self.word.starts_with('-') { 0 } else { n.a.last().map_or(0, |a| a.f) };
                if self.files == 0 {
                    self.shell = Some(ask);
                }
            }
            Some(n) => {
                if !self.own {
                    self.shell = Some(ask);
                }
                self.walk(&n, &name, &[], words, t);
            }
            None => (self.shell, self.files) = (Some(ask).filter(|_| self.bash || first != ">"), 1),
        }
    }

    /// Follows the words through the data. `up` holds flags of outer commands that stay valid.
    fn walk(&mut self, node: &Node, cmd: &str, up: &[&Node], words: &[String], t: &str) {
        if let Some((l, other)) = node.l.as_ref().and_then(|l| Some((l, load(l)?))) {
            return self.walk(&other, l, up, words, t);
        }
        let (mut i, mut k, mut flags, mut last, mut open) = (1, 0, true, "", None);
        let flag = |w: &str| {
            let find = |w: &str| node.o.iter().chain(up.iter().copied()).find(|o| o.n.iter().any(|n| n == w));
            // In -xvf only the last letter can take a value.
            find(w).or_else(|| w.chars().last().filter(|_| node.x == 0 && w.len() > 2 && !w.starts_with("--")).and_then(|c| find(&format!("-{c}"))))
        };
        let arg = |k: usize| node.a.get(k).or(node.a.last().filter(|a| a.v == 1));
        while i < words.len() {
            let w = &words[i];
            i += 1;
            if flags && w == "--" {
                flags = false;
            } else if flags && w.len() > 1 && w.starts_with('-') {
                let mut values = flag(w).filter(|o| o.e.is_none()).map_or([].iter(), |o| o.a.iter());
                while let Some(a) = values.as_slice().first() {
                    if i == words.len() {
                        open = Some(a);
                        break;
                    } else if words[i].starts_with('-') {
                        break;
                    } else if a.c == 1 {
                        return self.command(&words[i..], t);
                    }
                    i += 1;
                    if a.v == 0 {
                        values.next();
                    }
                }
            } else if let Some(s) = node.s.iter().filter(|_| k == 0).find(|s| s.n.iter().any(|n| n == w)) {
                let up: Vec<&Node> = up.iter().copied().chain(node.o.iter().filter(|o| o.p == 1)).collect();
                return self.walk(s, cmd, &up, &words[i - 1..], t);
            } else {
                if arg(k).is_some_and(|a| a.c == 1) {
                    return self.command(&words[i - 1..], t);
                }
                (k, last) = (k + 1, w);
            }
        }

        let word = self.word.clone();
        let dash = flags && word.starts_with('-');
        if let Some(a) = open.filter(|_| !dash) {
            self.value(a, cmd, last, t);
            if a.q == 0 {
                return;
            }
        }
        if dash && let Some((name, value)) = word.split_once('=') {
            (self.start, self.word) = (self.start + name.len() + 1, value.into());
            if let Some(a) = flag(name).and_then(|o| o.a.first()) {
                self.value(a, cmd, last, t);
            }
            return;
        }
        if !dash {
            if k == 0 {
                self.items.extend(node.s.iter().filter(|s| s.h == 0).map(|s| Item::from(s, Kind::Command, &word)));
            }
            if let Some(a) = arg(k) {
                self.value(a, cmd, last, t);
            }
            self.items.extend(node.w.iter().map(|w| Item::from(w, Kind::Value, &word)));
        }
        if flags && (dash || word.is_empty()) {
            let new = |o: &&Node| o.h == 0 && (o.m == 1 || !self.words.iter().any(|w| o.n.contains(w)));
            let more: Vec<Item> = node.o.iter().chain(up.iter().copied()).filter(new).map(|o| Item::from(o, Kind::Flag, &word)).collect();
            self.items.extend(more);
        }
    }

    fn value(&mut self, a: &Node, cmd: &str, last: &str, t: &str) {
        if a.c == 1 {
            self.command(&[], t);
        }
        if a.f > 0 {
            self.files = if self.files == 0 { a.f } else { self.files.min(a.f) };
        }
        let word = self.word.clone();
        self.items.extend(a.w.iter().map(|v| Item::from(v, Kind::Value, &word)));
        for l in a.g.iter().flat_map(|g| Live::find(cmd, g, &self.words, last, self.remote)).collect::<Vec<_>>() {
            if !self.live.contains(&l) {
                self.live.push(l);
            }
        }
    }
}

// ---- live values ----

#[derive(Clone, PartialEq, Debug)]
pub enum Live {
    /// Program, arguments, description. Each line of its output is a value, after a tab its own description.
    Run(Vec<String>, &'static str),
    /// Scripts from the nearest package.json.
    Scripts,
    /// Programs of pm2. Its list also holds their environment variables, so the names are picked out on the server.
    Programs,
}

const NAMES: &str = r#"jsonpath={range .items[*]}{.metadata.name}{"\t"}{.status.phase}{"\n"}{end}"#;

/// Command, names in the completion data, what to run, description. Nothing in here may use the internet.
/// ponytail: only the tools that are used most. More are one line each here and one in the packing script.
const LIVE: &[(&str, &str, &str, &str)] = &[
    ("git gh", "branches", "git for-each-ref --sort=-committerdate --format=%(refname:strip=2) refs/heads", "branch"),
    ("git gh", "remote_branches", "git for-each-ref --sort=-committerdate --format=%(refname:strip=2) refs/remotes", "remote branch"),
    ("git", "tags", "git for-each-ref --sort=-creatordate --format=%(refname:strip=2) refs/tags", "tag"),
    ("git", "commits", "git log -n 100 --format=%h%x09%s", "commit"),
    ("git", "stashes", "git stash list --format=%gd%x09%s", "stash"),
    ("git", "remotes", "git remote", "remote"),
    ("git", "changed", "git ls-files -m -o --directory --exclude-standard", "changed file"),
    ("git", "staged", "git diff --cached --name-only --relative", "staged file"),
    ("docker", "containers", r"docker ps --format {{.Names}}\t{{.Image}}", "container"),
    ("docker", "all_containers", r"docker ps -a --format {{.Names}}\t{{.Status}}", "container"),
    ("docker", "paused_containers", "docker ps --filter status=paused --format {{.Names}}", "paused container"),
    ("docker", "images", r"docker images --format {{.Repository}}:{{.Tag}}\t{{.Size}}", "image"),
    ("docker", "volumes", "docker volume ls --format {{.Name}}", "volume"),
    ("docker", "networks", "docker network ls --format {{.Name}}", "network"),
    ("docker", "contexts", "docker context ls --format {{.Name}}", "context"),
    ("docker-compose", "services", "docker compose config --services", "service"),
    ("kubectl", "kube_contexts", "kubectl config get-contexts -o name", "context"),
    // These ask the cluster, so they only run on a server.
    ("kubectl", "pods", "kubectl get pods", "pod"),
    ("kubectl", "resources", "kubectl get", ""),
    ("kubectl", "deployments", "kubectl get deployments", "deployment"),
    ("kubectl", "nodes", "kubectl get nodes", "node"),
    ("kubectl", "namespaces", "kubectl get namespaces", "namespace"),
];

impl Live {
    fn find(cmd: &str, g: &str, words: &[String], last: &str, remote: bool) -> Vec<Live> {
        let has = |list: &str, x: &str| list.split(' ').any(|l| l == x);
        match (cmd, g) {
            ("npm" | "yarn" | "pnpm" | "bun", "scripts") => return vec![Live::Scripts],
            ("pm2", "programs") if remote => return vec![Live::Programs],
            _ => {}
        }
        LIVE.iter().filter(|l| has(l.0, cmd) && l.1 == g).filter_map(|l| {
            let mut run: Vec<String> = l.2.split(' ').map(|w| w.into()).collect();
            match run[0].as_str() {
                // Settings of a foreign repository must not start programs.
                "git" => drop(run.splice(1..1, ["--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "log.showSignature=false", "-c", "core.quotePath=false"].map(String::from))),
                "kubectl" if run[1] == "get" => {
                    if !remote || g == "resources" && last.is_empty() {
                        return None;
                    }
                    if g == "resources" {
                        run.push(last.into());
                    }
                    run.extend(["-o".into(), NAMES.into()]);
                    // Same namespace and cluster as the command itself.
                    for (i, w) in words.iter().enumerate() {
                        if ["-n", "--namespace", "--context", "--kubeconfig"].contains(&w.as_str()) {
                            run.extend(words[i..].iter().take(2).cloned());
                        } else if ["-n=", "--namespace=", "--context=", "--kubeconfig="].iter().any(|o| w.starts_with(o)) {
                            run.push(w.clone());
                        }
                    }
                }
                _ => {}
            }
            Some(Live::Run(run, l.3))
        }).collect()
    }

    /// As a line for Bash on a server.
    pub fn line(&self) -> String {
        match self {
            Live::Run(w, _) => w.iter().map(|w| format!("'{}'", w.replace('\'', r"'\''"))).collect::<Vec<_>>().join(" "),
            Live::Scripts => "until [[ -f package.json || $PWD = / ]]; do cd ..; done; cat package.json".into(),
            Live::Programs => r#"pm2 jlist | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>JSON.parse(s.slice(s.indexOf("[{"))).forEach(p=>console.log(p.name+"\t"+p.pm2_env.status)))'"#.into(),
        }
    }

    /// Looks it up on this PC. `place` as in `read`.
    pub fn here(&self, dir: &Path, place: usize) -> Vec<Item> {
        match self {
            Live::Run(w, _) => {
                let out = crate::app::quiet(Command::new(&w[0]).args(&w[1..]).current_dir(dir), Duration::from_secs(1), &AtomicBool::new(false), |_| ());
                out.map_or(vec![], |o| self.read(&o.1, place))
            }
            Live::Scripts => dir.ancestors().find_map(|d| fs::read_to_string(d.join("package.json")).ok()).map_or(vec![], |t| self.read(&t, place)),
            Live::Programs => vec![],
        }
    }

    /// Values from the output. `place` keeps branches before tags, whichever answers first.
    pub fn read(&self, out: &str, place: usize) -> Vec<Item> {
        if *self == Live::Scripts {
            let v: serde_json::Value = serde_json::from_str(out.trim_start_matches('\u{feff}')).unwrap_or_default();
            return v["scripts"].as_object().map_or(vec![], |s| s.iter().map(|(k, v)| Item::new(k, v.as_str().unwrap_or(""), Kind::Value)).collect());
        }
        let note = if let Live::Run(_, n) = self { n } else { "" };
        out.lines().filter(|l| !l.trim().is_empty() && *l != "origin/HEAD").map(|l| {
            let (t, d) = l.split_once('\t').unwrap_or((l, note));
            let kind = if t.ends_with('/') { Kind::Folder } else if note.ends_with(" file") { Kind::File } else { Kind::Value };
            Item { rank: 90 - place as i32, ..Item::new(t.trim(), if d.is_empty() { note } else { d }, kind) }
        }).collect()
    }
}

// ---- files ----

/// Files that the word may mean, seen from the folder `dir`. `slash` ends the names of folders.
pub fn files(dir: &Path, word: &str, folders: bool, slash: char) -> Vec<Item> {
    let (head, name) = word.split_at(word.rfind(['/', '\\']).map_or(0, |i| i + 1));
    let from = match head.strip_prefix('~') {
        Some(rest) => store::home().join(rest.trim_start_matches(['/', '\\'])),
        None => dir.join(crate::app::windows_path(head)),
    };
    let slash = if head.contains('/') { '/' } else { slash };
    let Ok(list) = fs::read_dir(from) else { return vec![] };
    let mut v: Vec<Item> = list.flatten().take(5000).filter_map(|e| {
        let n = e.file_name().into_string().ok()?;
        let m = e.metadata().ok()?;
        let folder = m.is_dir() || m.is_symlink() && e.path().is_dir();
        // Hidden ones only when their name is typed.
        if folders && !folder || n.starts_with('.') && !name.starts_with('.') || m.file_attributes() & 2 != 0 && name.is_empty() {
            return None;
        }
        let n = if folder { format!("{n}{slash}") } else { n };
        Some(Item { label: n.clone(), ..Item::new(format!("{head}{n}"), "", if folder { Kind::Folder } else { Kind::File }) })
    }).collect();
    v.sort_by_cached_key(|i| i.label.to_lowercase());
    v
}

// ---- answers of the shell ----

/// Reads what the shell's own `Tab` offers for `word`. `name` and `files` as in `Found`.
pub fn answer(a: &str, word: &str, bash: bool, name: bool, files: u8) -> Vec<Item> {
    if bash {
        return a.lines().filter_map(|l| {
            let file = l.starts_with('\u{1f}');
            let l = l.trim_start_matches('\u{1f}').trim_end();
            let l = if name && l.to_ascii_lowercase().ends_with(".exe") { &l[..l.len() - 4] } else { l };
            let folder = l.ends_with('/');
            if l.is_empty() || file && (files == 0 || files == 2 && !folder) {
                return None;
            }
            let kind = if folder { Kind::Folder } else if file { Kind::File } else if name { Kind::Command } else if l.starts_with('-') { Kind::Flag } else { Kind::Value };
            let label = if file || folder { &l[l.trim_end_matches('/').rfind('/').map_or(0, |i| i + 1)..] } else { l };
            if file && label.starts_with('.') && !tail(word).starts_with('.') {
                return None;
            }
            let note = if name { about(l).unwrap_or_default() } else { String::new() };
            Some(Item { label: label.into(), rank: if note.is_empty() { 40 } else { 50 }, ..Item::new(l, note, kind) })
        }).collect();
    }
    a.lines().skip(1).filter_map(|l| {
        let mut p = l.split('\u{1f}');
        let (text, label, sort, tip) = (p.next()?, p.next()?, p.next()?, p.next().unwrap_or(""));
        let bare = text.trim_matches(['\'', '"']).replace("''", "'");
        Some(match sort {
            "ProviderItem" => Item { label: label.into(), rank: 40, ..Item::new(bare, "", Kind::File) },
            "ProviderContainer" => Item { label: label.into(), rank: 40, ..Item::new(bare + "\\", "", Kind::Folder) },
            "Command" => {
                let stem = program(text);
                let t = if text.contains(['\\', '\'', ' ']) || alias(&stem) || stem.len() == text.len() { text } else { &text[..stem.len()] };
                let note = about(t).filter(|_| !alias(t));
                Item { raw: true, rank: if note.is_some() { 50 } else { 40 }, ..Item::new(t, note.unwrap_or_else(|| tip.into()), Kind::Command) }
            }
            _ => Item { label: if text.starts_with(['\'', '"']) { label } else { text }.into(), raw: true, ..Item::new(text, tip, if sort == "ParameterName" { Kind::Flag } else { Kind::Value }) },
        })
    }).collect()
}

// ---- choosing ----

/// Last part of a path.
pub fn tail(word: &str) -> &str {
    &word[word.rfind(['/', '\\']).map_or(0, |i| i + 1)..]
}

/// Entries that fit the word, best first, each once. `used` says how often each was used here before.
pub fn sort(all: &[Item], word: &str, used: &HashMap<&str, u32>) -> Vec<Item> {
    let (w, end) = (word.to_ascii_lowercase(), tail(word).to_ascii_lowercase());
    let starts = |i: &&Item| i.text.to_ascii_lowercase().starts_with(&w) || i.label.to_ascii_lowercase().split(", ").any(|l| l.starts_with(&end));
    let part = end.trim_start_matches('-');
    let holds = |i: &&Item| !part.is_empty() && i.label.to_ascii_lowercase().contains(part);
    let mut v: Vec<Item> = all.iter().filter(starts).cloned().collect();
    if v.is_empty() {
        v = all.iter().filter(holds).cloned().collect();
    }
    let group = |k: Kind| match k { Kind::Command | Kind::Value => 0, Kind::File | Kind::Folder => 1, Kind::Flag => 2 };
    v.sort_by_key(|i| (group(i.kind), Reverse(i.text.split(' ').next().and_then(|t| used.get(t)).copied().unwrap_or(0)), Reverse(i.rank)));
    // The shell offers much of the same again.
    let mut seen = HashSet::new();
    v.retain(|i| i.label.split(", ").map(|n| seen.insert(n.trim_end_matches(['/', '\\', '=']).to_ascii_lowercase())).fold(false, |a, b| a | b));
    v
}

/// Text for the input box, and where the cursor stands in it.
pub fn insertion(i: &Item, quote: Option<char>, bash: bool) -> (String, usize) {
    if let Some(at) = i.text.find("{cursor}") {
        return (i.text.replacen("{cursor}", "", 1), at);
    }
    if i.raw {
        return (format!("{}{}", i.text, i.end), i.text.len() + i.end.len());
    }
    let t = quoted(&i.text, quote, bash);
    // Inside the quotes, so that the path can go on.
    let at = if i.kind == Kind::Folder && t.ends_with(['\'', '"']) { t.len() - 1 } else { t.len() + i.end.len() };
    (t + i.end, at)
}

fn quoted(t: &str, quote: Option<char>, bash: bool) -> String {
    let fine = |c: char| c.is_alphanumeric() || "_-./:%+=~^".contains(c) || c == if bash { ',' } else { '\\' };
    let q = quote.or_else(|| t.char_indices().any(|(i, c)| !fine(c) && !(c == '@' && i > 0)).then_some('\''));
    match q {
        None => t.into(),
        // ~ only works outside of quotes.
        Some('\'') if quote.is_none() && t.starts_with(['~']) && t[1..].starts_with(['/', '\\']) => t[..2].to_string() + &quoted(&t[2..], Some('\''), bash),
        Some('"') => format!("\"{}\"", t.chars().flat_map(|c| [if bash { '\\' } else { '`' }].into_iter().filter(move |b| "\"$`".contains(c) || c == *b).chain([c])).collect::<String>()),
        Some(_) => format!("'{}'", t.replace('\'', if bash { r"'\''" } else { "''" })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: &str, bash: bool) -> (Found, Vec<String>) {
        let f = find(t, bash, bash, !bash);
        let v = sort(&f.items, &f.word, &HashMap::new()).into_iter().map(|i| i.label).collect();
        (f, v)
    }

    #[test]
    fn reads_the_whole_data_file() {
        let names: Vec<String> = data().lock().unwrap().all.keys().cloned().collect();
        assert!(names.len() > 700);
        let bad: Vec<&String> = names.iter().filter(|n| load(n).is_none()).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn follows_a_command() {
        let (f, v) = at("cd x; git che", false);
        assert_eq!((v[0].as_str(), f.cmd, f.start, f.shell.is_none()), ("checkout", 6, 10, true));
        assert!(at("git ", false).1.contains(&"commit".into()));
        let (f, v) = at("git commit --am", false);
        assert_eq!((v, f.word.as_str()), (vec!["--amend".to_string()], "--am"));
        assert!(!at("git commit --amend --", false).1.contains(&"--amend".into()));
        // A message is free text, so nothing is offered.
        let (f, v) = at("git commit -m \"fix", false);
        assert!(v.is_empty() && f.files == 0 && f.live.is_empty() && f.quote == Some('"') && f.word == "fix");
        assert!(matches!(&at("git switch ", false).0.live[0], Live::Run(w, "branch") if w[0] == "git" && w.contains(&"refs/heads".into())));
        assert_eq!(at("npm run ", false).0.live, [Live::Scripts]);
        assert_eq!((at("cd ", false).0.files, at("nano ", true).0.files, at("echo x > ", false).0.files), (2, 1, 1));
        let f = at("git --git-dir=.g", false).0;
        assert_eq!((f.word.as_str(), f.start), (".g", 14));
    }

    #[test]
    fn follows_commands_on_servers() {
        assert_eq!(at("sudo systemctl rest", true).1[0], "restart");
        assert!(at("sudo ", true).0.program && at("A=1 ", true).0.program);
        let run = |t: &str| at(t, true).0.live.first().map(|l| l.line()).unwrap_or_default();
        assert!(run("kubectl -n prod logs ").ends_with("'-n' 'prod'"));
        assert!(run("kubectl get pods -n 'a b' ").contains("'get' 'pods' '-o'"));
        assert!(run("pm2 restart ").starts_with("pm2 jlist"));
        assert!(at("kubectl get po", true).1.contains(&"pods, po".into()));
        assert!(find("kubectl logs ", false, false, true).live.is_empty());
        assert_eq!(at("ls 'my dir'/a\\ b", true).0.shell.unwrap(), "=ls\u{1f}=my dir/a b");
    }

    #[test]
    fn leaves_powershell_its_own_names() {
        let f = at("ls -", false).0;
        assert!(f.items.is_empty() && f.shell.as_deref() == Some("ls -"));
        assert_eq!(at("Get-Content ", false).0.files, 1);
        assert_eq!(at("git log $env:US", false).0.shell.unwrap(), "git log $env:US");
        let a = "0 2\nnpm.cmd\u{1f}npm.cmd\u{1f}Command\u{1f}C:\\x\\npm.cmd\nsc.exe\u{1f}sc.exe\u{1f}Command\u{1f}C:\\sc.exe\n'.\\a b'\u{1f}a b\u{1f}ProviderContainer\u{1f}C:\\a b";
        let v = answer(a, "", false, true, 0);
        assert_eq!(v.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["npm", "sc.exe", ".\\a b\\"]);
        assert!(!v[0].note.contains('\\'));
    }

    #[test]
    fn sorts_and_inserts() {
        let i = |t: &str, k| Item::new(t, "", k);
        let all = [i("--all", Kind::Flag), i("src\\", Kind::Folder), i("status", Kind::Value), i("stash", Kind::Value), i("src", Kind::File)];
        let v = sort(&all, "", &HashMap::from([("stash", 3)]));
        assert_eq!(v.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["stash", "status", "src\\", "--all"]);
        assert_eq!(sort(&[i("feature/login", Kind::Value)], "log", &HashMap::new()).len(), 1);
        assert_eq!(insertion(&i("a b\\", Kind::Folder), None, false), ("'a b\\'".into(), 5));
        assert_eq!(insertion(&i("it's", Kind::File), None, true), (r"'it'\''s' ".into(), 10));
        assert_eq!(insertion(&i("~/a b", Kind::File), None, true).0, "~/'a b' ");
        assert_eq!(insertion(&i("a$b", Kind::File), Some('"'), false).0, "\"a`$b\" ");
        assert_eq!(insertion(&i("stash@{0}", Kind::Value), None, false).0, "'stash@{0}' ");
        let m = find("git commit -m", false, false, true);
        assert_eq!(insertion(&sort(&m.items, "-m", &HashMap::new())[0], None, false), ("-m ''".into(), 4));
    }

    #[test]
    fn lists_files_and_scripts() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"));
        // Git Bash on this PC: no question to the shell where the data knows the command.
        assert!(find("cat x", true, false, true).shell.is_none() && find("mytool x", true, false, true).shell.is_some());
        let v = files(d, "src/a", false, '\\');
        assert!(v.iter().any(|i| i.text == "src/app.rs" && i.label == "app.rs"));
        assert!(files(d, "", true, '/').iter().all(|i| i.kind == Kind::Folder));
        assert_eq!(Live::Scripts.read(r#"{"scripts":{"dev":"vite"}}"#, 0), [Item::new("dev", "vite", Kind::Value)]);
        assert_eq!(answer("\u{1f}src/\n\u{1f}.git/\n\u{1f}a.txt\npods ", "", true, false, 2).iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["src/", "pods"]);
    }
}
