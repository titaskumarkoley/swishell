//! What the window holds and how it reacts: tabs, keys, mouse, menus, dialogs.

use crate::{
    action::{self, Palette},
    block::{self, Block, Pos},
    complete::{self, Item, Live},
    editor::Editor,
    keys::{self, Key, Press},
    notify::{self, Said},
    paint::{Canvas, Fonts, Image, Rect},
    paste, safety,
    session::{self, Happened, Phase, Screen, Session, Start},
    ssh::{self, About, Question, Server, Step},
    settings::Settings,
    store::{self, Config, History, Snippet, State},
    theme::Theme,
};
use vt::term::TermMode;
use serde_json::Value;
use std::{
    collections::VecDeque,
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst},
        mpsc::{Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// The window, for threads that have something to tell it. 0 while it does not exist yet.
pub static WINDOW: AtomicIsize = AtomicIsize::new(0);

pub enum Ev {
    /// The program of a tab has started, or could not start.
    Started(u64, windows::core::Result<Session>),
    /// Something new in a tab.
    Shell(u64),
    /// Changed files in a repository.
    Changed(u64, String, usize),
    /// Entries for the `Tab` menu: tab, number of the menu, entries.
    Found(u64, u64, Vec<Item>),
    /// ssh.exe asks something, for a tab or (0) for a connection test.
    Ask(u64, Question),
    /// A connection test is over: version of Bash there, or what went wrong.
    Tested(u64, Result<String, String>, Duration),
    /// A key file was chosen.
    Picked(String),
    /// A value for a setting was chosen.
    Chosen(&'static str, String),
    /// Files of this tab are on their way to the server.
    Upload(u64, Step),
    /// A file came from the server of this tab: where it is now, and whether to open it for editing.
    Fetched(u64, Result<PathBuf, String>, Option<Remote>),
    History(History),
    #[cfg(feature = "drive")]
    Drive(String, Sender<String>),
}

#[derive(Clone)]
pub struct Post(pub Sender<Ev>);

impl Post {
    pub fn send(&self, e: Ev) {
        let _ = self.0.send(e);
        let w = WINDOW.load(SeqCst);
        if w != 0 {
            let _ = unsafe { PostMessageW(Some(HWND(w as _)), WM_APP, WPARAM(0), LPARAM(0)) };
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    PowerShell,
    Pwsh,
    GitBash,
    Cmd,
    /// A Linux distribution under Windows.
    Wsl(String),
    /// Added by the user: name and command.
    Own(store::Shell),
    Server,
}

impl Kind {
    pub fn name(&self) -> &str {
        match self {
            Kind::PowerShell => "Windows PowerShell",
            Kind::Pwsh => "PowerShell 7",
            Kind::GitBash => "Git Bash",
            Kind::Cmd => "Command Prompt",
            Kind::Wsl(n) => n,
            Kind::Own(s) => &s.name,
            Kind::Server => "SSH",
        }
    }

    /// Name in the settings file.
    pub fn id(&self) -> String {
        match self {
            Kind::PowerShell => "powershell".into(),
            Kind::Pwsh => "pwsh".into(),
            Kind::GitBash => "git-bash".into(),
            Kind::Cmd => "cmd".into(),
            Kind::Wsl(n) => format!("wsl:{n}"),
            Kind::Own(s) => s.name.clone(),
            Kind::Server => "ssh".into(),
        }
    }

    /// Program of this shell, if it is installed.
    pub fn program(&self) -> Option<PathBuf> {
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
        let p = match self {
            Kind::PowerShell => var("SystemRoot")?.join("System32\\WindowsPowerShell\\v1.0\\powershell.exe"),
            Kind::Pwsh => var("ProgramFiles")?.join("PowerShell\\7\\pwsh.exe"),
            Kind::GitBash => [var("ProgramFiles").map(|p| p.join("Git\\bin\\bash.exe")), var("LOCALAPPDATA").map(|p| p.join("Programs\\Git\\bin\\bash.exe"))].into_iter().flatten().find(|p| p.exists())?,
            Kind::Server => var("SystemRoot")?.join("System32\\OpenSSH\\ssh.exe"),
            Kind::Cmd => var("SystemRoot")?.join("System32\\cmd.exe"),
            Kind::Wsl(_) => var("SystemRoot")?.join("System32\\wsl.exe"),
            // Windows itself looks for the program when it starts.
            Kind::Own(_) => return Some(PathBuf::new()),
        };
        p.exists().then_some(p)
    }
}

/// Sign in the title of a tab.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    None,
    /// Something happened while the tab was in the background.
    Dot,
    /// A program is working and has no news yet.
    Working,
    /// A program waits for the user.
    Needs,
    Done,
    /// A command in the background has failed.
    Failed,
}

/// A pasted picture above the input box.
pub struct Shot {
    pub path: String,
    pub image: Image,
}

pub struct Find {
    pub ed: Editor,
    pub hits: Vec<(Pos, usize)>,
    pub at: usize,
}

pub struct Tab {
    pub id: u64,
    pub kind: Kind,
    pub dir: String,
    pub ses: Option<Session>,
    pub error: Option<String>,
    pub ed: Editor,
    /// Grey text after the cursor.
    pub hint: String,
    /// Pixels from the bottom.
    pub scroll: i32,
    pub total: i32,
    pub sel: Option<(Pos, Pos)>,
    pub picked: Option<usize>,
    pub name: Option<String>,
    pub mark: Mark,
    /// The user already knows that the program waits.
    told: bool,
    /// Last notification of this tab.
    popped: Option<Instant>,
    /// A command was entered here.
    pub used: bool,
    /// Entered before the shell was ready.
    pub queue: Option<String>,
    walk: Option<usize>,
    draft: String,
    pub shots: Vec<Shot>,
    pub find: Option<Find>,
    pub menu: Option<Menu>,
    /// Lookups that the shell has not answered yet: kind, number of the menu, what is looked up.
    asks: VecDeque<(char, u64, Option<(Live, usize)>)>,
    /// Saved server of this tab, and what answers the questions of its `ssh.exe`.
    pub server: Option<Server>,
    answers: Option<ssh::Answers>,
    /// Questions that wait until the user looks at this tab.
    asked: Vec<Question>,
    /// When the last question was answered.
    answered: Instant,
    /// Last password that was typed for this server, and what it opens. Only in memory, for uploads.
    pub pass: Option<(About, String)>,
    /// How to reach the server on which this tab stands.
    pub reach: Option<Reach>,
    pub up: Option<Up>,
    /// Password to keep once the sign-in has worked.
    keep: Option<String>,
    /// Blocks were on at least once.
    pub joined: bool,
    /// Commands from the history of the server.
    pub theirs: Option<History>,
    /// `ssh` was typed by hand and has signed in: offer to turn on blocks.
    pub offer: Option<Server>,
    offered: bool,
    /// Blocks from before the shell was started again.
    pub old: Vec<Block>,
    /// Number of changed files, and the folder it belongs to.
    pub changed: Option<(String, usize)>,
    /// Percent that a program reports, and whether it has failed.
    pub progress: Option<(u8, bool)>,
    /// Tabs with the same number are shown side by side.
    pub group: Option<u64>,
    /// A saved command with blanks is in the input box. `Tab` goes to the next one.
    pub filling: bool,
    /// When to connect again by itself after a lost connection, and how often that was tried.
    pub retry: Option<(Instant, u32)>,
    /// Folder on the server to go back to after that.
    pub back: Option<String>,
    born: Instant,
}

#[derive(Clone)]
pub struct Reach {
    /// Number of shells inside each other. Deeper ones are on another server.
    depth: usize,
    pub server: Server,
    /// Words of the `ssh` command and the folder where it ran, if the user typed it.
    pub typed: Option<(Vec<String>, String)>,
}

/// A file of a server that is open on this PC.
#[derive(Clone)]
pub struct Remote {
    pub tab: u64,
    pub path: PathBuf,
    /// Folder on the server.
    pub dir: String,
    pub reach: Reach,
    /// Last change that Swishell has seen.
    pub when: Option<std::time::SystemTime>,
    /// The user has agreed to replace the file on the server.
    pub yes: bool,
}

/// What it takes to open a tab again: shell or server, folder, name.
pub type Past = (String, String, String);

/// An upload.
pub struct Up {
    /// `None` while the user chooses files.
    pub percent: Option<u8>,
    stop: Arc<AtomicBool>,
    /// Folder and server, for messages.
    to: String,
}

impl Tab {
    /// Folder of the local shell, as Windows writes it.
    pub fn folder(&self) -> String {
        match &self.ses {
            Some(s) => {
                let sc = s.lock();
                if sc.host().is_none() && !sc.dir.is_empty() { windows_path(&sc.dir) } else { self.dir.clone() }
            }
            None => self.dir.clone(),
        }
    }
}

/// Entry of a small menu.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// One of `action::ACTIONS`.
    Do(&'static str),
    /// Puts a saved command into the input box.
    Snippet(usize),
    EditSnippet(usize),
    RemoveSnippet(usize),
    GoTab(u64),
    /// Changes a setting.
    Set(&'static str, Value),
    /// Page of the settings.
    Page(&'static str),
    /// Waits for keys: name of an action, or `hotkey`.
    Record(&'static str),
    /// Puts back the standard keys of an action.
    Standard(&'static str),
    /// Writes in a field of the settings page.
    Write(&'static str),
    /// Shows a text that comes with Swishell.
    Read(&'static str),
    /// Lets the user choose: a font, a folder.
    Choose(&'static str),
    /// Shows these choices below the control.
    List(Vec<(char, String, Act)>),
    /// Other buttons of the settings page.
    Press(&'static str),
    /// Opens a web address, folder or file.
    Open(String),
    RemoveShell(usize),
    Important(Server),
    AskAssistant,
    CopyMarkdown,
    SaveOutput,
    SaveCommand,
    NewTab(Kind),
    Copy,
    CopyCommand,
    CopyOutput,
    Again,
    Rename(usize),
    CloseTab(usize),
    Connect(Server),
    Edit(Server),
    Remove(Server),
    AddServer,
}

pub struct Pop {
    pub at: (i32, i32),
    pub items: Vec<(char, String, Act)>,
    pub sel: Option<usize>,
}

/// Something on the screen that reacts to the mouse.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// `Tab` menu: one entry, or the rest of it.
    Choice(usize),
    Menu,
    Tab(usize),
    CloseTab(usize),
    Plus,
    Arrow,
    /// Button in the title bar for one of `action::ACTIONS`.
    Do(&'static str),
    Min,
    Max,
    Quit,
    Text,
    Edit,
    CopyOutput(usize),
    Again(usize),
    More(usize),
    DropShot(usize),
    Item(usize),
    Bar,
    FindField,
    FindNext(bool),
    FindClose,
    /// Saved server in a new tab, by its place in the list. One past the last adds a new one.
    Server(usize),
    /// Bar after a typed `ssh`.
    TurnOn,
    SaveServer,
    Dismiss,
    /// Plus icon on a server.
    Upload,
    /// Button on a failed command.
    Assist(usize),
    /// Another pane, by its tab.
    Pane(usize),
    /// Something on the settings page, by its place in `App::ctl`.
    Ctl(usize),
    PageBar,
    /// Part of a dialog.
    Part(Part),
    Eye,
    Nothing,
}

/// The `Tab` menu, also used for `Ctrl+R`.
pub struct Menu {
    id: u64,
    /// The command in front of the word, and the word, when the lookups started.
    before: String,
    word: String,
    /// The word as it is now, where it starts, and its open quote.
    pub typed: String,
    start: usize,
    quote: Option<char>,
    program: bool,
    files: u8,
    /// Lookups without an answer so far.
    waits: usize,
    fixed: Vec<Item>,
    late: Vec<Item>,
    /// Opened just now: a single entry goes straight into the input box.
    fresh: bool,
    /// The entries are earlier commands.
    pub past: bool,
    since: Instant,
    pub seen: bool,
    moved: bool,
    pub items: Vec<Item>,
    pub sel: usize,
    pub top: usize,
}

impl Menu {
    /// Waits a moment for the lookups, so that the list does not jump.
    pub fn shown(&self) -> bool {
        !self.items.is_empty() && (self.waits == 0 || self.seen || self.since.elapsed() > SHORT)
    }

    fn step(&mut self, by: isize) {
        let n = self.items.len() as isize;
        // Single steps go around, larger ones stop at the ends.
        let to = self.sel as isize + by;
        self.sel = if by.abs() == 1 { to.rem_euclid(n) } else { to.clamp(0, n - 1) } as usize;
        self.moved = true;
    }
}

/// Something in a dialog that can have the focus.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Field(usize),
    Switch,
    Browse,
    Keep,
    Extra,
    Button(usize),
}

pub struct Field {
    pub label: &'static str,
    pub ed: Editor,
    pub hidden: bool,
    /// Grey text while it is empty.
    pub ghost: &'static str,
}

/// What a dialog is about.
pub enum Ask {
    /// A program still runs.
    CloseTab(u64),
    CloseWindow,
    /// Add a server, or change an old one. A running test ends when the flag is set.
    Edit { old: Option<Server>, test: Option<(u64, Arc<AtomicBool>)> },
    Remove(Server),
    Question { tab: u64, about: About, reply: Sender<Option<String>> },
    /// Write over files on the server.
    Replace { tab: u64, reply: Sender<bool> },
    /// Only tells something.
    Told,
    /// A command that destroys something: tabs where it runs.
    Run(Vec<u64>, String),
    /// Several lines for a program that runs each of them at once.
    Paste(u64, String),
    /// Asks for a name.
    Name(Want),
    /// Something else that needs a yes.
    Sure(&'static str),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Want {
    Download,
    EditRemote,
    /// Place of the saved command in the list. One past the last is a new one.
    Snippet(usize),
    Shell,
}

pub struct Dialog {
    pub title: String,
    pub text: String,
    pub fields: Vec<Field>,
    /// "Sign in with": true = key file.
    pub key: Option<bool>,
    /// Check box.
    pub keep: Option<bool>,
    /// Result: good, bad, or still running.
    pub said: Option<(Option<bool>, String)>,
    /// Button on the left.
    pub extra: Option<&'static str>,
    pub buttons: Vec<&'static str>,
    pub focus: Part,
    pub ask: Ask,
}

/// Not in Windows' icon font, so Swishell draws it.
pub const SERVER_ICON: char = '\u{1}';

/// Fields of the server dialog.
const NAME: usize = 0;
const SERVER: usize = 1;
const PORT: usize = 2;
const PASSWORD: usize = 3;
const KEY: usize = 4;

impl Dialog {
    pub fn new(title: impl Into<String>, text: impl Into<String>, buttons: &[&'static str], ask: Ask) -> Self {
        Dialog { title: title.into(), text: text.into(), fields: vec![], key: None, keep: None, said: None, extra: None, buttons: buttons.into(), focus: Part::Button(buttons.len() - 1), ask }
    }

    /// Everything that `Tab` visits, in order.
    pub fn parts(&self) -> Vec<Part> {
        let mut v = vec![];
        for i in 0..self.fields.len() {
            if self.key.is_some() && i == PASSWORD {
                v.push(Part::Switch);
            }
            // Either the password or the key file.
            if i < PASSWORD || self.key != Some(i == PASSWORD) {
                v.push(Part::Field(i));
            }
        }
        if self.key == Some(true) {
            v.push(Part::Browse);
        }
        if self.keep.is_some() {
            v.push(Part::Keep);
        }
        if self.extra.is_some() {
            v.push(Part::Extra);
        }
        v.extend((0..self.buttons.len()).map(Part::Button));
        v
    }

    /// Takes a pasted `ssh` command in the server field apart into the other fields.
    fn spread(&mut self) {
        if self.key.is_none() {
            return;
        }
        let t = self.fields[SERVER].ed.text.trim().to_string();
        if let Some(s) = ssh::read(&t).filter(|s| !s.user.is_empty() && s.at() != t) {
            self.fields[SERVER].ed.set(&s.at());
            self.fields[PORT].ed.set(&s.port.to_string());
            if !s.key.is_empty() {
                self.fields[KEY].ed.set(&s.key);
                self.key = Some(true);
            }
        }
    }

    /// The server from the fields, and the password.
    fn server(&mut self) -> Result<(Server, String), String> {
        self.spread();
        let f = |i: usize| self.fields[i].ed.text.trim().to_string();
        let s = ssh::read(&f(SERVER)).ok_or("Write the server as user@address.")?;
        let s = Server { name: f(NAME), port: f(PORT).parse().unwrap_or(0), key: if self.key == Some(true) { f(KEY) } else { String::new() }, ..s };
        if self.key == Some(true) && s.key.is_empty() {
            return Err("Choose a key file.".into());
        }
        s.check()?;
        Ok((s, if self.key == Some(true) { String::new() } else { self.fields[PASSWORD].ed.text.clone() }))
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Drag {
    None,
    Page(i32),
    Text,
    Edit,
    Tab(usize, i32),
    Scroll(i32),
    Program(u8),
}

/// Place of a block on the screen: number, top, height.
pub type Place = (usize, i32, i32);

pub struct App {
    pub hwnd: HWND,
    pub cv: Canvas,
    pub f: Fonts,
    pub tabs: Vec<Tab>,
    pub at: usize,
    pub hits: Vec<(Rect, Hit)>,
    pub places: Vec<Place>,
    /// Place of the current pane: output and input box.
    pub view: Rect,
    pub area: Rect,
    pub edit: Rect,
    pub edit_top: i32,
    pub thumb: Rect,
    /// Cursor on the screen, for the input window of Chinese, Japanese and Korean.
    pub caret: (i32, i32),
    pub compose: String,
    pub mouse: (i32, i32),
    pub hover: Option<Hit>,
    /// Since when, and whether the name of that button has had its chance to appear.
    pub since: Instant,
    pub told: bool,
    /// Button that was clicked. Its name stays away until the mouse has left it.
    pub clicked: Option<Hit>,
    pub pop: Option<Pop>,
    /// Open dialogs. Only the last one can be used.
    pub dlg: Vec<Dialog>,
    pub servers: Vec<Server>,
    pub rename: Option<(usize, Editor)>,
    pub note: Option<(String, Instant)>,
    pub front: bool,
    pub zoomed: bool,
    pub cfg: Config,
    /// Time of the settings file when Swishell last read or wrote it.
    pub stamp: Option<std::time::SystemTime>,
    pub themes: Vec<Theme>,
    pub snippets: Vec<Snippet>,
    pub palette: Option<Palette>,
    pub page: Option<Settings>,
    /// What the controls on the settings page do.
    pub ctl: Vec<Act>,
    /// Pane groups: number, and whether the panes stand on top of each other.
    pub groups: Vec<(u64, bool)>,
    /// Commands run in all panes of this group.
    pub cast: Option<u64>,
    pub closed: Vec<Past>,
    pub remotes: Vec<Remote>,
    /// Last progress in the taskbar.
    pub bar: Option<(u8, bool)>,
    pub full: bool,
    pub state: State,
    pub hist: History,
    pub post: Post,
    rx: Receiver<Ev>,
    pub painted: Instant,
    /// A new picture is due when the last one is `FRAME` old.
    pub soon: bool,
    drag: Drag,
    clicks: (Instant, i32, i32, u8),
    pub next: u64,
    pub here: PathBuf,
    pub quit: bool,
}

/// Title bar, with the line below it.
pub const TITLE: f32 = 41.0;
/// Space left and right of the text.
pub const SIDE: f32 = 16.0;

impl App {
    pub fn new(cfg: Config, state: State, f: Fonts, size: (i32, i32), post: Post, rx: Receiver<Ev>, here: PathBuf) -> Self {
        App {
            hwnd: HWND::default(), cv: Canvas::new(size.0, size.1), f, tabs: vec![], at: 0, hits: vec![], places: vec![], view: Rect::new(0, 0, size.0, size.1), area: Rect::default(), edit: Rect::default(), edit_top: 0, thumb: Rect::default(),
            caret: (0, 0), compose: String::new(), mouse: (-1, -1), hover: None, since: Instant::now(), told: true, clicked: None, pop: None, dlg: vec![], servers: ssh::list(), rename: None, note: None, front: true, zoomed: false, cfg, stamp: store::stamp(), themes: vec![], snippets: store::snippets(), palette: None, page: None, ctl: vec![], groups: vec![], cast: None, closed: vec![], remotes: vec![], bar: None, full: false, state, hist: History::default(), post, rx,
            painted: Instant::now(), soon: false, drag: Drag::None, clicks: (Instant::now(), 0, 0, 0), next: 1, here, quit: false,
        }
    }

    pub fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.at]
    }

    pub fn redraw(&self) {
        crate::paint::repaint(self.hwnd);
    }

    /// For output and mouse moves, which can come thousands of times per second.
    fn redraw_soon(&mut self) {
        if self.painted.elapsed() < FRAME {
            self.soon = true;
        } else {
            self.redraw();
        }
    }

    pub fn say(&mut self, t: impl Into<String>) {
        self.note = Some((t.into(), Instant::now()));
        self.redraw();
    }

    /// Columns and rows that a program in a tab gets.
    pub fn grid(&self, i: usize) -> (usize, usize) {
        let v = self.view_of(i);
        let (w, h) = (v.w - 2 * self.f.s(SIDE), v.h - self.f.s(8.0));
        ((w / self.f.cw).clamp(10, 1000) as usize, (h / self.f.ch).clamp(3, 500) as usize)
    }

    // ---- tabs ----

    pub fn open(&mut self, kind: Kind, dir: Option<String>) {
        let dir = dir.or_else(|| self.tabs.get(self.at).filter(|t| t.kind != Kind::Server).map(|t| t.folder())).unwrap_or_else(|| store::home().to_string_lossy().into());
        let at = if self.tabs.is_empty() { 0 } else { self.at + 1 };
        self.insert(at, kind, dir, None);
    }

    /// Opens a saved server. A tab that nobody has used yet makes room for it.
    pub fn connect(&mut self, s: Server) {
        let t = &self.tabs[self.at];
        let free = !t.used && t.kind != Kind::Server && t.ed.text.is_empty();
        let dir = store::home().to_string_lossy().into_owned();
        self.insert(self.at + 1, Kind::Server, dir, Some(s));
        if free {
            self.close(self.at - 1, true);
        }
    }

    pub fn insert(&mut self, at: usize, kind: Kind, dir: String, server: Option<Server>) {
        self.focus_program(false);
        let id = self.next;
        self.next += 1;
        let tab = Tab {
            progress: None, group: None, filling: false, retry: None, back: None, id, kind, dir, ses: None, error: None, ed: Editor::default(), hint: String::new(), scroll: 0, total: 0, sel: None, picked: None, name: None, mark: Mark::None, told: false, popped: None, used: false, queue: None, walk: None,
            draft: String::new(), shots: vec![], find: None, menu: None, asks: VecDeque::new(), server, answers: None, asked: vec![], answered: Instant::now(), pass: None, reach: None, up: None, keep: None, joined: false, theirs: None, offer: None, offered: false, old: vec![], changed: None, born: Instant::now(),
        };
        self.at = at;
        (self.pop, self.page) = (None, None);
        self.tabs.insert(at, tab);
        self.start(at);
        self.redraw();
    }

    /// Starts the program of a tab on another thread, so that the window never waits for it.
    pub fn start(&mut self, i: usize) {
        let size = self.grid(i);
        let t = &mut self.tabs[i];
        (t.born, t.answered, t.joined) = (Instant::now(), Instant::now(), false);
        t.asks.clear();
        t.reach = None;
        let Some(p) = t.kind.program() else {
            t.error = Some(if t.kind == Kind::Server { ssh::MISSING.into() } else { format!("{} is not installed on this PC.", t.kind.name()) });
            return;
        };
        let p = session::quote(&p.to_string_lossy());
        let (id, post, here) = (t.id, self.post.clone(), self.here.clone());
        let (mut env, mut pid) = (vec![], None);
        let (line, script) = match (&t.kind, &t.server) {
            (Kind::Server, Some(s)) => {
                let (own, to) = (s.clone(), post.clone());
                match ssh::Answers::new(s.clone(), move |_| ssh::kept(&own), move |q| to.send(Ev::Ask(id, q))) {
                    Ok(a) => {
                        (env, pid) = (a.env(), Some(a.ssh.clone()));
                        t.answers = Some(a);
                    }
                    Err(e) => {
                        t.error = Some(format!("SSH could not start: {}", e.message()));
                        return;
                    }
                }
                (s.args(None).iter().fold(p, |l, a| l + " " + &session::quote(a)), None)
            }
            (Kind::PowerShell | Kind::Pwsh, _) => (format!("{p} -NoLogo -NoExit"), Some(include_str!("../shell/init.ps1"))),
            (Kind::Wsl(n), _) => (format!("{p} -d {} --cd ~", session::quote(n)), None),
            (Kind::Own(s), _) => (s.command.clone(), None),
            (Kind::Cmd, _) => (p, None),
            _ => (format!("{p} --login -i"), Some(include_str!(concat!(env!("OUT_DIR"), "/init.sh")))),
        };
        let s = Start { line, dir: t.dir.clone(), env, script, bash: t.kind == Kind::GitBash, size };
        thread::spawn(move || {
            let p = post.clone();
            let r = Session::new(s, &here, move || p.send(Ev::Shell(id)));
            if let (Ok(s), Some(pid)) = (&r, pid) {
                pid.store(s.pid, SeqCst);
            }
            post.send(Ev::Started(id, r));
        });
    }

    pub fn select(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.page.take().is_some() {
            self.redraw();
        }
        if i == self.at {
            return;
        }
        self.focus_program(false);
        self.at = i;
        self.seen();
        self.pop = None;
        self.focus_program(true);
        self.next_question();
        self.redraw();
    }

    fn focus_program(&mut self, on: bool) {
        if let Some(t) = self.tabs.get_mut(self.at).filter(|_| !on) {
            t.menu = None;
        }
        if let Some(s) = self.tabs.get(self.at).and_then(|t| t.ses.as_ref()) {
            let sc = s.lock();
            if sc.busy() && sc.wants_focus() {
                sc.send(if on { "\x1b[I" } else { "\x1b[O" });
            }
        }
    }

    pub fn focus(&mut self, on: bool) {
        self.front = on;
        self.focus_program(on);
        if on {
            self.seen();
            self.reread();
        }
        if !on {
            self.pop = None;
        }
        self.redraw();
    }

    /// The user looks at the current tab now.
    fn seen(&mut self) {
        if let Some(t) = self.tabs.get_mut(self.at)
            && t.mark != Mark::Working
        {
            t.mark = Mark::None;
        }
    }

    /// The user clicked a notification.
    pub fn show_tab(&mut self, id: u64) {
        if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
            self.select(i);
            self.seen();
        }
    }

    /// A program runs in the tab that would be lost.
    fn working(&self, i: usize) -> bool {
        self.sending(i) || self.tabs[i].ses.as_ref().is_some_and(|s| s.lock().phase == Phase::Running)
    }

    pub fn close(&mut self, i: usize, sure: bool) {
        if !sure && self.cfg.confirm_close && self.working(i) {
            let text = if self.sending(i) { "Files are still being uploaded. Closing the tab stops that.".into() } else { format!("\"{}\" is still running. Closing the tab ends it.", self.title(i)) };
            self.dlg.push(Dialog::new("Close this tab?", text, &["Cancel", "Close tab"], Ask::CloseTab(self.tabs[i].id)));
            self.redraw();
            return;
        }
        let id = self.tabs[i].id;
        crate::notify::forget(self.hwnd, id as u32);
        self.drop_questions(id);
        if let Some(u) = &self.tabs[i].up {
            u.stop.store(true, SeqCst);
        }
        if self.tabs.len() == 1 {
            // The window ends with it, so it counts as a tab of the last window.
            self.quit = true;
            return;
        }
        if let Some(p) = self.past(i) {
            self.closed.push(p);
        }
        let group = self.tabs.remove(i).group;
        self.remotes.retain(|r| r.tab != id);
        self.leave(group);
        if self.at > i || self.at >= self.tabs.len() {
            self.at = self.at.saturating_sub(1);
        }
        self.seen();
        self.next_question();
        self.resized();
    }

    /// Asks first if a program would be lost.
    pub fn close_window(&mut self) {
        let n = (0..self.tabs.len()).filter(|i| self.working(*i)).count();
        if n == 0 || !self.cfg.confirm_close {
            self.quit = true;
            return;
        }
        let text = if n == 1 { "A program is still running in one tab. Closing the window ends it.".to_string() } else { format!("Programs are still running in {n} tabs. Closing the window ends them.") };
        self.dlg.push(Dialog::new("Close the window?", text, &["Cancel", "Close window"], Ask::CloseWindow));
        self.redraw();
    }

    pub fn title(&self, i: usize) -> String {
        let t = &self.tabs[i];
        if let Some(n) = &t.name {
            return n.clone();
        }
        if let Some(s) = &t.server {
            return s.label().into();
        }
        let Some(s) = &t.ses else { return t.kind.name().into() };
        let sc = s.lock();
        if sc.busy() {
            // Windows itself puts the path of a program into the title. That says less than the command.
            if let Some(n) = sc.title.as_ref().filter(|n| !n.trim().is_empty() && n.get(1..3) != Some(":\\") && !n.contains("Windows PowerShell")) {
                return n.trim().into();
            }
            if let Some(b) = sc.blocks.last().filter(|b| !b.text.is_empty()) {
                return b.text.lines().next().unwrap_or("").into();
            }
        }
        if sc.dir.is_empty() { t.kind.name().into() } else { sc.short(&sc.dir) }
    }

    // ---- news from other threads ----

    pub fn news(&mut self) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Ev::Started(id, r) => {
                    let size = self.tabs.iter().position(|t| t.id == id).map_or((80, 24), |i| self.grid(i));
                    let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { continue };
                    match r {
                        Ok(s) => {
                            s.resize(size);
                            if !s.ordered {
                                self.note = Some(("conpty.dll or OpenConsole.exe is missing next to swishell.exe. This works as a plain terminal without blocks.".into(), Instant::now()));
                            }
                            s.lock().adopt(std::mem::take(&mut t.old));
                            if matches!(t.kind, Kind::Cmd | Kind::Own(_)) {
                                s.lock().plain();
                                crate::READY.store(true, SeqCst);
                            }
                            t.ses = Some(s);
                        }
                        Err(e) => t.error = Some(format!("{} could not start: {}", t.kind.name(), e.message())),
                    }
                    self.shell(id);
                }
                Ev::Shell(id) => {
                    self.shell(id);
                    self.redraw_soon();
                    continue;
                }
                Ev::Changed(id, dir, n) => {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                        t.changed = Some((dir, n));
                    }
                }
                Ev::Found(tab, id, v) => {
                    if let Some(i) = self.tabs.iter().position(|t| t.id == tab) {
                        self.found(i, id, v);
                    }
                }
                Ev::Ask(id, q) => {
                    if id == 0 {
                        // Only while the dialog of the test is open. Otherwise the question is dropped, which refuses it.
                        if matches!(self.dlg.last(), Some(Dialog { ask: Ask::Edit { test: Some(_), .. }, .. })) {
                            self.ask(0, q);
                        }
                    } else if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                        self.tabs[i].asked.push(q);
                        if i != self.at || !self.front {
                            self.tabs[i].mark = Mark::Needs;
                        }
                        self.next_question();
                    }
                }
                Ev::Tested(id, r, took) => {
                    if let Some(d) = self.dlg.iter_mut().find(|d| matches!(&d.ask, Ask::Edit { test: Some((n, _)), .. } if *n == id)) {
                        if let Ask::Edit { test, .. } = &mut d.ask {
                            *test = None;
                        }
                        let new = |v: &str| { let mut n = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0)); (n.next().unwrap_or(0), n.next().unwrap_or(0)) >= (4, 4) };
                        d.said = Some(match r {
                            Ok(v) => (Some(true), format!("Connected in {:.1} s. {}", took.as_secs_f32(), if new(&v) { "Blocks and autocomplete will work on this server." } else { "It has no Bash 4.4 or newer, so it will be an ordinary terminal without blocks." })),
                            Err(e) => (Some(false), e),
                        });
                    }
                }
                Ev::Upload(id, step) => self.sent(id, step),
                Ev::Fetched(id, r, edit) => self.fetched(id, r, edit),
                Ev::Chosen(key, v) => self.set(key, Value::String(v)),
                Ev::Picked(p) => {
                    if let Some(d) = self.dlg.iter_mut().find(|d| d.key == Some(true)) {
                        d.fields[KEY].ed.set(&p);
                    }
                }
                Ev::History(h) => {
                    // Commands from the first moments are already in the list.
                    let early = std::mem::replace(&mut self.hist, h);
                    self.hist.all.extend(early.all);
                }
                #[cfg(feature = "drive")]
                Ev::Drive(l, to) => {
                    let _ = to.send(crate::drive::step(self, &l));
                }
            }
            self.redraw();
        }
    }

    fn shell(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let Some(s) = &self.tabs[i].ses else { return };
        s.dirty.store(false, SeqCst);
        let news = std::mem::take(&mut s.lock().happened);
        for h in news {
            self.react(i, h);
            if self.tabs.get(i).is_none_or(|t| t.id != id) {
                return;
            }
        }
        if self.at == i && self.tabs[i].find.is_some() {
            self.look(None);
        }
    }

    fn react(&mut self, i: usize, h: Happened) {
        let away = i != self.at || !self.front;
        let t = &mut self.tabs[i];
        match h {
            Happened::Ready => {
                t.walk = None;
                crate::READY.store(true, SeqCst);
                if t.theirs.is_none()
                    && let Some(s) = &t.ses
                {
                    let sc = s.lock();
                    if sc.host().is_some() {
                        sc.ask('H', "", 0);
                        t.theirs = Some(History::default());
                    }
                }
                let back = t.back.take().filter(|_| t.ses.as_ref().is_some_and(|s| s.lock().host().is_some()));
                if let Some(d) = back {
                    t.retry = None;
                    if t.ses.as_ref().is_some_and(|s| s.lock().dir != d) {
                        return self.run(i, &format!("cd '{}'", d.replace('\'', r"'\''")));
                    }
                }
                let t = &mut self.tabs[i];
                if let Some(c) = t.queue.take() {
                    self.run(i, &c);
                } else {
                    self.count(i);
                    self.suggest(i);
                }
            }
            Happened::Unfinished(c) => {
                let more = t.ed.text.clone();
                t.ed.set(&format!("{c}\n{more}"));
                t.queue = None;
            }
            Happened::Ended(n) => {
                let sc = t.ses.as_ref().unwrap();
                let mut sc = sc.lock();
                let (line, took, failed) = (sc.blocks[n].text.lines().next().unwrap_or("").trim().to_string(), sc.blocks[n].took, sc.blocks[n].failed());
                let cmd = line.to_lowercase();
                if ["clear", "cls", "clear-host"].contains(&cmd.as_str()) {
                    sc.clear();
                }
                drop(sc);
                // Whatever the program had reported is over. So is a typed `ssh`.
                let t = &mut self.tabs[i];
                (t.mark, t.offer, t.offered, t.progress) = (Mark::None, None, false, None);
                if away && took.is_some_and(|d| d > Duration::from_millis(500)) {
                    t.mark = if i == self.at { Mark::None } else if failed { Mark::Failed } else { Mark::Done };
                    if self.cfg.notify_long && took.is_some_and(|d| d > Duration::from_secs(self.cfg.long_after as u64)) {
                        let text = format!("{}  {}", if self.cfg.hide_secrets { safety::masked(&line) } else { line }, crate::view::took(took.unwrap()));
                        notify::show(self.hwnd, t.id as u32, if failed { "Command failed" } else { "Command finished" }, &text);
                    }
                }
            }
            Happened::Typed(s) => {
                let s = s.trim_end_matches('\n').to_string();
                t.ed.insert(&s);
                self.suggest(i);
            }
            Happened::Bell if away => {
                t.mark = Mark::Dot;
                if !self.front {
                    crate::window::flash(self.hwnd);
                }
            }
            Happened::Copy(s) => {
                paste::put(self.hwnd, &s);
            }
            Happened::Note(n) => {
                let host = t.ses.as_ref().and_then(|s| s.lock().host().cloned());
                match notify::read(&n) {
                    Some(Said { mark, title, text, again }) if !(again && t.told) => {
                        (t.mark, t.told, t.progress) = (if away { mark } else { Mark::None }, true, None);
                        // A program must not be able to flood the user.
                        if away && self.cfg.notify_agent && t.popped.is_none_or(|p| p.elapsed() > Duration::from_secs(2)) {
                            t.popped = Some(Instant::now());
                            notify::show(self.hwnd, t.id as u32, &host.map_or(title.clone(), |h| format!("{h}: {title}")), &text);
                            if !self.front {
                                crate::window::flash(self.hwnd);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Happened::Progress(state, percent) => match state {
                // Work of unknown length.
                3 => (t.mark, t.told, t.progress) = (Mark::Working, false, None),
                0 => {
                    t.progress = None;
                    if t.mark == Mark::Working {
                        t.mark = Mark::None;
                    }
                }
                _ => t.progress = Some((percent, state == 2)),
            },
            Happened::Joined => {
                (t.theirs, t.joined, t.offer) = (None, true, None);
                if let (None, Some(s)) = (&t.reach, &t.server) {
                    t.reach = Some(Reach { depth: t.ses.as_ref().map_or(1, |s| s.lock().levels.len()), server: s.clone(), typed: None });
                }
            }
            Happened::Left => {
                t.theirs = None;
                // This text was meant for the server. Ctrl+Z brings it back.
                if !t.ed.text.is_empty() {
                    t.ed.set("");
                }
                t.queue = None;
            }
            Happened::Answer(k @ ('T' | 'G'), a) => {
                let Some((_, id, live)) = t.asks.iter().position(|x| x.0 == k).and_then(|p| t.asks.remove(p)) else { return };
                let bash = t.ses.as_ref().is_some_and(|s| s.lock().bash());
                let Some(m) = t.menu.as_ref().filter(|m| m.id == id) else { return };
                let v = live.map_or_else(|| complete::answer(&a, &m.word, bash, m.program, m.files), |(l, n)| l.read(&a, n));
                self.found(i, id, v);
            }
            Happened::Answer('H', a) => {
                if let Some(h) = &mut t.theirs {
                    let mut all = store::theirs(&a);
                    all.append(&mut h.all);
                    h.all = all;
                }
            }
            Happened::Unsuitable(why) => {
                self.hand_over(i);
                self.say(why);
            }
            Happened::Exit(code) if t.kind == Kind::Server => {
                let sc = t.ses.as_ref().unwrap();
                let mut sc = sc.lock();
                sc.end();
                let said = sc.blocks.iter().rev().take(2).rev().map(|b| b.output()).collect::<Vec<_>>().join("\n");
                drop(sc);
                t.answers = None;
                let (id, joined) = (t.id, t.joined);
                // A connection that broke comes back by itself, as long as no question is needed for it.
                let again = code == 255 && self.cfg.reconnect && t.server.as_ref().is_some_and(|s| !s.key.is_empty() || ssh::kept(s).is_some());
                let tries = if joined { 0 } else { t.retry.map_or(0, |r| r.1) };
                if again && (joined || t.retry.is_some()) && tries < 6 {
                    let wait = [2, 5, 10, 20, 30, 60][tries as usize];
                    if joined {
                        let sc = t.ses.as_ref().unwrap().lock();
                        // Only the folder on this server, not one behind a further `ssh`.
                        if t.reach.as_ref().is_some_and(|r| r.depth == sc.levels.len()) {
                            t.back = Some(sc.dir.clone());
                        }
                    }
                    t.retry = Some((Instant::now() + Duration::from_secs(wait), tries + 1));
                    t.error = Some(format!("The connection to {} was lost. Swishell connects again in {wait} seconds. Press Enter to do it now.", t.server.as_ref().unwrap().label()));
                    self.drop_questions(id);
                } else if code == 255 || code != 0 && !joined {
                    t.retry = None;
                    let s = t.server.as_ref().unwrap();
                    t.error = Some(if joined { format!("The connection to {} was lost. Press Enter to connect again.", s.label()) } else { ssh::why(&said, s) + " Press Enter to try again." });
                    self.drop_questions(id);
                } else if self.sending(i) {
                    self.tabs[i].error = Some("Signed out. The upload goes on. Press Enter to connect again.".into());
                } else {
                    self.close(i, true);
                }
            }
            Happened::Exit(code) => {
                let sc = t.ses.as_ref().unwrap();
                let mut sc = sc.lock();
                let crashed = code != 0 && sc.phase != Phase::Ended && !sc.blocks.iter().rev().take(2).any(|b| b.text.trim_start().starts_with("exit"));
                sc.end();
                drop(sc);
                if crashed {
                    t.error = Some(format!("The shell has ended with code {}. Press Enter to start a new one.", if code > 0xFFFF { format!("0x{code:X}") } else { code.to_string() }));
                } else if self.sending(i) {
                    self.tabs[i].error = Some("The shell has ended. The upload goes on. Press Enter to start a new one.".into());
                } else {
                    self.close(i, true);
                }
            }
            _ => {}
        }
    }

    /// Counts changed files in the background. Only in repositories where the user ran git here before:
    /// the settings of a repository can make `git status` start other programs.
    fn count(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        let Some(s) = &t.ses else { return };
        let sc = s.lock();
        if sc.host().is_some() || sc.branch.is_empty() {
            t.changed = None;
            return;
        }
        let dir = windows_path(&sc.dir);
        drop(sc);
        let root = session::branch(&dir).0;
        if t.changed.as_ref().is_some_and(|c| c.0 != root) {
            t.changed = None;
        }
        if root.is_empty() || !self.state.repos.contains(&root) {
            return;
        }
        let (id, post) = (t.id, self.post.clone());
        thread::spawn(move || {
            let mut c = Command::new("git");
            c.args(["--no-optional-locks", "-c", "core.fsmonitor=false", "status", "--porcelain"]).current_dir(&root);
            if let Some((0, o, _)) = quiet(&mut c, Duration::from_secs(1), &AtomicBool::new(false), |_| ()) {
                post.send(Ev::Changed(id, root, o.lines().count()));
            }
        });
    }

    // ---- servers ----

    /// Blocks cannot be turned on. What was typed so far goes to the program, without Enter.
    fn hand_over(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        let Some(s) = &t.ses else { return };
        let sc = s.lock();
        if sc.phase == Phase::Plain {
            let text = t.queue.take().unwrap_or_default() + &std::mem::take(&mut t.ed).text;
            sc.send(session::clean(&text).lines().next().unwrap_or(""));
        }
    }

    /// Shows the next question of the current tab. Questions of other tabs wait.
    pub fn next_question(&mut self) {
        if self.dlg.is_empty()
            && let Some(t) = self.tabs.get_mut(self.at)
            && !t.asked.is_empty()
        {
            let (id, q) = (t.id, t.asked.remove(0));
            self.ask(id, q);
        }
    }

    /// Dropping a question refuses it.
    pub fn drop_questions(&mut self, id: u64) {
        self.dlg.retain(|d| !matches!(d.ask, Ask::Question { tab, .. } | Ask::Replace { tab, .. } | Ask::Paste(tab, _) if tab == id));
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
            t.asked.clear();
        }
    }

    fn ask(&mut self, tab: u64, q: Question) {
        let server = if tab == 0 { None } else { self.tabs.iter().find(|t| t.id == tab).and_then(|t| t.server.clone()) };
        let said = session::clean(&q.text);
        let ask = Ask::Question { tab, about: q.about, reply: q.reply };
        let name = server.map_or(String::new(), |s| s.label().to_string());
        let mut d = match q.about {
            About::Trust => {
                let about = said.lines().take_while(|l| !l.contains("(yes/no")).map(str::trim).collect::<Vec<_>>().join("\n");
                Dialog::new("Trust this server?", format!("{about}\n\nCompare the fingerprint with the one from your provider if you can. From now on the key is checked at every connection."), &["Cancel", "Trust and connect"], ask)
            }
            About::Password if q.refused => Dialog::new("The server refused the saved password", "Enter the new one.", &["Cancel", "Sign in"], ask),
            About::Password => Dialog::new(if name.is_empty() { "Password".into() } else { format!("Password for {name}") }, said.trim_end_matches([' ', ':']), &["Cancel", "Sign in"], ask),
            About::Key => Dialog::new("Password of the key file", said.trim(), &["Cancel", "Sign in"], ask),
            About::Other => Dialog::new("The server asks", said.trim(), &["Cancel", "Send"], ask),
        };
        if q.about != About::Trust {
            // One-time codes are easier to type when they can be seen.
            let open = ["code", "otp", "token"].iter().any(|w| said.to_lowercase().contains(w));
            d.fields.push(Field { label: if q.about == About::Other { "Answer" } else { "Password" }, ed: Editor::default(), hidden: q.about != About::Other || !open, ghost: "" });
            d.focus = Part::Field(0);
            // A password from a test stays in its dialog and is kept with "Save".
            if q.about != About::Other && tab != 0 {
                d.keep = Some(q.refused);
            }
        }
        self.dlg.push(d);
        self.redraw();
    }

    /// Dialog to add a server, or to change `old`. `from` fills in the fields.
    pub fn edit_server(&mut self, old: Option<Server>, from: Option<Server>) {
        let f = |label, t: String, hidden, ghost| { let mut ed = Editor::new(&t); ed.go(t.len(), false); Field { label, ed, hidden, ghost } };
        let has = old.as_ref().is_some_and(|s| s.key.is_empty() && ssh::kept(s).is_some());
        let s = old.clone().or(from).unwrap_or(Server { port: 22, ..Default::default() });
        let mut d = Dialog::new(if old.is_some() { "Edit SSH connection" } else { "Add SSH connection" }, "", &["Cancel", "Save"], Ask::Edit { old, test: None });
        let at = if s.host.is_empty() { String::new() } else { s.at() };
        d.key = Some(!s.key.is_empty());
        d.focus = Part::Field(if at.is_empty() || s.name.is_empty() { NAME } else { SERVER });
        d.fields = vec![f("Name", s.name, false, "Optional"), f("Server", at, false, "user@address, or a whole ssh command"), f("Port", s.port.to_string(), false, ""), f("Password", String::new(), true, if has { "Saved" } else { "Empty: ask each time" }), f("Key file", s.key, false, "Path of the private key")];
        d.extra = Some("Test connection");
        self.dlg.push(d);
        self.redraw();
    }

    fn test_server(&mut self) {
        let Some(d) = self.dlg.last_mut() else { return };
        let (s, typed) = match d.server() {
            Ok(v) => v,
            Err(e) => {
                d.said = Some((Some(false), e));
                return;
            }
        };
        let Ask::Edit { old, test } = &mut d.ask else { return };
        if let Some((_, stop)) = test.take() {
            stop.store(true, SeqCst);
        }
        let id = self.next;
        self.next += 1;
        let stop = Arc::new(AtomicBool::new(false));
        *test = Some((id, stop.clone()));
        // The saved password may be tried only if the server is still the same one.
        let saved = typed.is_empty() && old.as_ref().is_some_and(|o| (&o.user, &o.host, o.port) == (&s.user, &s.host, s.port));
        d.said = Some((None, format!("Connecting to {} ...", s.host)));
        let post = self.post.clone();
        thread::spawn(move || {
            let (own, to) = (s.clone(), post.clone());
            let start = Instant::now();
            let secret = move |_| if saved { ssh::kept(&own) } else { Some(typed.clone()).filter(|t| !t.is_empty()) };
            let r = ssh::Answers::new(s.clone(), secret, move |q| to.send(Ev::Ask(0, q))).map_err(|e| e.message()).and_then(|a| ssh::test(&s, &a, &stop));
            post.send(Ev::Tested(id, r, start.elapsed()));
        });
    }

    /// Lets the user choose a key file in Windows' own dialog. It runs on its own thread and reports back.
    fn browse_key(&self) {
        let (post, w) = (self.post.clone(), self.hwnd.0 as isize);
        thread::spawn(move || {
            if let Some(p) = crate::window::choose(w, "Choose a key file", Some(&store::home().join(".ssh")), false).first() {
                post.send(Ev::Picked(p.to_string_lossy().into()));
            }
        });
    }

    /// Files of this tab are being sent.
    pub fn sending(&self, i: usize) -> bool {
        self.tabs[i].up.as_ref().is_some_and(|u| u.percent.is_some())
    }

    /// The plus icon: `None` hides it, `Some(None)` shows it, a number is the progress in percent.
    pub fn upload_mark(&self) -> Option<Option<u8>> {
        let t = &self.tabs[self.at];
        if let Some(p) = t.up.as_ref().and_then(|u| u.percent) {
            return Some(Some(p));
        }
        let (r, s) = (t.reach.as_ref()?, t.ses.as_ref()?.lock());
        // Behind a further `ssh` stands another server, and its folder means nothing to this one.
        (s.host().is_some() && s.levels.len() == r.depth).then_some(None)
    }

    /// Click on the plus icon: lets the user choose files and sends them into the current folder on the server.
    /// While files are on their way, a click stops them.
    pub fn upload(&mut self) {
        match (self.upload_mark(), &self.tabs[self.at].up) {
            (Some(_), None) => {}
            (Some(Some(_)), Some(u)) => return u.stop.store(true, SeqCst),
            _ => return,
        }
        let t = &self.tabs[self.at];
        let (Some(r), Some(s)) = (t.reach.clone(), &t.ses) else { return };
        let dir = s.lock().dir.clone();
        self.send_files(self.at, vec![], dir, r);
    }

    /// Sends files into `dir` on the server. Without files the user chooses them first.
    pub fn send_files(&mut self, i: usize, files: Vec<PathBuf>, dir: String, r: Reach) {
        let (post, w) = (self.post.clone(), self.hwnd.0 as isize);
        let t = &mut self.tabs[i];
        let (server, typed, pass, id, stop) = (r.server, r.typed, t.pass.clone(), t.id, Arc::new(AtomicBool::new(false)));
        let to = format!("{} on {}", t.ses.as_ref().map_or(dir.clone(), |s| s.lock().short(&dir)), server.label());
        t.up = Some(Up { percent: None, stop: stop.clone(), to: to.clone() });
        thread::spawn(move || {
            let files = if files.is_empty() { crate::window::choose(w, &format!("Upload to {to}"), None, true) } else { files };
            if files.is_empty() {
                return post.send(Ev::Upload(id, Step::Ended(Ok(0))));
            }
            post.send(Ev::Upload(id, Step::At(0)));
            let (own, ask, code) = (server.clone(), post.clone(), session::random());
            let secret = move |about| ssh::kept(&own).or_else(|| pass.clone().filter(|p| p.0 == about).map(|p| p.1));
            let r = ssh::Answers::new(server.clone(), secret, move |q| ask.send(Ev::Ask(id, q))).map_err(|e| e.message()).and_then(|a| {
                let c = ssh::carrier(&server, typed.as_ref(), &a, ssh::take(&dir, &code))?;
                ssh::upload(c, &server, &code, &files, &stop, |pid| a.ssh.store(pid, SeqCst), |s| post.send(Ev::Upload(id, s)))
            });
            post.send(Ev::Upload(id, Step::Ended(r)));
        });
    }

    /// News about an upload.
    fn sent(&mut self, id: u64, step: Step) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        let Some(u) = &mut t.up else { return };
        match step {
            Step::At(p) => u.percent = Some(p),
            // A file that is being edited: the user has agreed to replace it before.
            Step::Exists(names, reply) if names.len() == 1 && self.remotes.iter().any(|r| r.tab == id && r.yes && r.path.file_name().is_some_and(|n| n.to_string_lossy() == names[0])) => {
                let _ = reply.send(true);
            }
            Step::Exists(names, reply) => {
                let more = names.len().saturating_sub(8);
                let list = names[..names.len() - more].iter().map(|n| session::clean(n)).collect::<Vec<_>>().join("\n\t") + &if more > 0 { format!("\n\tand {more} more") } else { String::new() };
                let mut d = Dialog::new("Replace files on the server?", format!("These are already in {}:\n\n\t{list}\n\nThe old content is lost.", u.to), &["Cancel", "Replace"], Ask::Replace { tab: id, reply });
                d.focus = Part::Button(0);
                self.dlg.push(d);
            }
            Step::Ended(r) => {
                let to = t.up.take().map_or(String::new(), |u| u.to);
                match r {
                    Ok(0) => {}
                    Ok(n) => {
                        if let (Some(p), Some(r)) = (t.keep.take(), &t.reach) {
                            ssh::keep(&r.server, &p);
                        }
                        self.say(format!("{} uploaded to {to}", if n == 1 { "1 file".into() } else { format!("{n} files") }));
                    }
                    Err(e) if e.is_empty() => self.say("Upload stopped"),
                    Err(e) => self.dlg.push(Dialog::new("Upload failed", e, &["Close"], Ask::Told)),
                }
            }
        }
    }

    /// "Save" in the server dialog. Gives the dialog back if something is wrong.
    fn save_server(&mut self, d: &mut Dialog) -> Result<(), String> {
        let (mut s, typed) = d.server()?;
        let Ask::Edit { old, .. } = &d.ask else { return Ok(()) };
        s.important = old.as_ref().is_some_and(|o| o.important);
        let mut list = self.servers.clone();
        match old.as_ref().and_then(|o| list.iter().position(|x| x == o)) {
            Some(i) => list[i] = s.clone(),
            None => list.push(s.clone()),
        }
        ssh::save(&list).map_err(|e| format!("The connection could not be saved: {e}"))?;
        self.servers = list;
        // A password belongs to one user, address and port. After a change of these or of the way to sign in, it must not stay.
        if let Some(o) = old
            && ((&o.user, &o.host, o.port) != (&s.user, &s.host, s.port) || o.key.is_empty() != s.key.is_empty())
            && !self.servers.iter().any(|x| (&o.user, &o.host, o.port) == (&x.user, &x.host, x.port) && x.key.is_empty() == o.key.is_empty())
        {
            ssh::forget(o);
        }
        if !typed.is_empty() && !ssh::keep(&s, &typed) {
            self.say("Windows did not store the password. Swishell will ask for it.");
        }
        Ok(())
    }

    // ---- commands ----

    fn submit(&mut self) {
        let i = self.at;
        let t = &mut self.tabs[i];
        if t.error.is_some() {
            return self.again(i);
        }
        let c = t.ed.text.clone();
        if c.trim().is_empty() {
            return;
        }
        let to = if self.casting() { self.panes() } else { vec![i] };
        if let Some(why) = self.risk(&to, &c) {
            let place = to.iter().map(|i| self.place(*i)).collect::<Vec<_>>().join(", ");
            let ids = to.iter().map(|i| self.tabs[*i].id).collect();
            let mut d = Dialog::new(format!("Run this on {place}?"), format!("\t{}\n\n{why}", if self.cfg.hide_secrets { safety::masked(&c) } else { c.clone() }.replace('\n', "\n\t")), &["Cancel", "Run it"], Ask::Run(ids, c));
            d.focus = Part::Button(0);
            self.dlg.push(d);
            return self.redraw();
        }
        self.launch(&to, &c);
    }

    /// Runs what stands in the input box, in these tabs.
    pub fn launch(&mut self, to: &[usize], c: &str) {
        let t = self.tab();
        (t.ed, t.menu, t.filling) = (Editor::default(), None, false);
        t.shots.clear();
        t.hint.clear();
        for i in to {
            self.run(*i, c);
        }
    }

    // ---- Tab menu ----

    /// `Tab` opens the menu. After each change of the text it is brought up to date, or closes.
    fn complete(&mut self, open: bool) {
        let (at, id) = (self.at, self.next);
        let t = &mut self.tabs[at];
        let old = t.menu.take();
        if old.as_ref().is_some_and(|m| m.past && !open) {
            t.menu = old;
            return self.fill(at);
        }
        let text = t.ed.text[..t.ed.cur].to_string();
        let dir = PathBuf::from(t.folder());
        let Some(ses) = t.ses.as_ref().filter(|_| (open || old.is_some()) && !text.trim().is_empty()) else { return };
        let sc = ses.lock();
        let (bash, remote) = (sc.bash(), sc.host().is_some());
        // Paths like /tmp/x only exist inside Git Bash.
        let own = !remote && dir.has_root() && dir.components().next().is_some_and(|c| matches!(c, std::path::Component::Prefix(_)));
        let f = complete::find(&text, bash, remote, own);
        let before = &text[f.cmd..f.start];
        let mut m = match old.filter(|_| !open) {
            // The next word: `Tab` opens the menu again.
            Some(m) if m.before != before => return,
            // The same word, only longer: what was found still counts.
            Some(m) if f.word.starts_with(&m.word) && !f.word[m.word.len()..].contains(['/', '\\']) => m,
            old => {
                self.next += 1;
                let mut waits = 0;
                let mut look = |find: Box<dyn FnOnce() -> Vec<Item> + Send>| {
                    waits += 1;
                    let (post, tab) = (self.post.clone(), t.id);
                    thread::spawn(move || post.send(Ev::Found(tab, id, find())));
                };
                if f.files > 0 && own {
                    let (dir, word, folders) = (dir.clone(), f.word.clone(), f.files == 2);
                    look(Box::new(move || complete::files(&dir, &word, folders, if bash { '/' } else { '\\' })));
                }
                let mut asks = vec![];
                for (n, l) in f.live.into_iter().enumerate() {
                    if remote {
                        asks.push(('G', l.line(), Some((l, n))));
                    } else {
                        let dir = dir.clone();
                        look(Box::new(move || l.here(&dir, n)));
                    }
                }
                asks.extend(f.shell.map(|q| ('T', q, None)));
                for (k, q, l) in asks {
                    if sc.ask(k, &q, q.encode_utf16().count()) {
                        waits += 1;
                        t.asks.push_back((k, id, l));
                    }
                }
                let (since, seen) = old.map_or((Instant::now(), false), |m| (m.since, m.seen));
                Menu { id, before: before.into(), word: f.word.clone(), typed: String::new(), start: 0, quote: None, program: f.program, files: f.files, waits, fixed: vec![], late: vec![], fresh: open, past: false, since, seen, moved: false, items: vec![], sel: 0, top: 0 }
            }
        };
        (m.fixed, m.typed, m.start, m.quote, m.fresh) = (f.items, f.word, f.start, f.quote, open);
        drop(sc);
        t.menu = Some(m);
        self.fill(at);
    }

    /// `Ctrl+R`: earlier commands that hold the words in the input box.
    pub fn recall(&mut self) {
        let t = &mut self.tabs[self.at];
        match &mut t.menu {
            Some(m) if m.past && m.shown() => return m.step(1),
            m => *m = Some(Menu { id: 0, before: String::new(), word: String::new(), typed: String::new(), start: 0, quote: None, program: false, files: 0, waits: 0, fixed: vec![], late: vec![], fresh: true, past: true, since: Instant::now(), seen: false, moved: false, items: vec![], sel: 0, top: 0 }),
        }
        self.fill(self.at);
    }

    /// An answer to a lookup.
    fn found(&mut self, i: usize, id: u64, v: Vec<Item>) {
        if let Some(m) = self.tabs[i].menu.as_mut().filter(|m| m.id == id) {
            m.waits = m.waits.saturating_sub(1);
            m.late.extend(v);
            self.fill(i);
        }
    }

    /// Chooses and sorts the entries for the word as it is now.
    fn fill(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        let Some(m) = &mut t.menu else { return };
        let hist = t.theirs.as_ref().unwrap_or(&self.hist);
        let keep = m.items.get(m.sel).filter(|_| m.moved).map(|x| x.text.clone());
        m.items = if m.past {
            m.typed = t.ed.text.trim().into();
            let dir = t.ses.as_ref().map_or(String::new(), |s| s.lock().dir.clone());
            hist.search(&t.ed.text, &dir).into_iter().map(|e| Item::line(&e.cmd, &e.dir)).collect()
        } else {
            let all: Vec<Item> = m.fixed.iter().chain(&m.late).cloned().collect();
            complete::sort(&all, &m.typed, &hist.after(&m.before))
        };
        m.sel = keep.and_then(|k| m.items.iter().position(|x| x.text == k)).unwrap_or(0);
        if m.waits == 0 && m.fresh {
            match m.items.len() {
                0 => t.menu = None,
                1 if !m.past => return self.accept(i),
                _ => m.fresh = false,
            }
        }
    }

    /// Puts the selected entry into the input box.
    fn accept(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        let bash = t.ses.as_ref().is_some_and(|s| s.lock().bash());
        let Some(m) = t.menu.take() else { return };
        let Some(item) = m.items.get(m.sel) else { return };
        if m.past {
            t.ed.set(&item.text);
        } else {
            let (mut text, at) = complete::insertion(item, m.quote, bash);
            // A closing quote or a space that is already there is not doubled.
            let end = t.ed.cur + m.quote.filter(|q| t.ed.text[t.ed.cur..].starts_with(*q)).map_or(0, |q| q.len_utf8());
            if text.ends_with(' ') && t.ed.text[end..].starts_with(' ') {
                text.pop();
            }
            t.ed.replace(m.start..end, &text);
            t.ed.go(m.start + at, false);
        }
        self.edited();
    }

    pub fn run(&mut self, i: usize, cmd: &str) {
        let t = &mut self.tabs[i];
        (t.used, t.scroll, t.sel, t.picked, t.walk) = (true, 0, None, None, None);
        t.hint.clear();
        let Some(s) = &t.ses else {
            t.queue = Some(cmd.into());
            return;
        };
        let mut sc = s.lock();
        if !sc.run(cmd) {
            drop(sc);
            t.queue = Some(cmd.into());
            return;
        }
        let (dir, local) = (sc.dir.clone(), sc.host().is_none());
        drop(sc);
        if let Some(h) = &mut t.theirs
            && !store::secret(cmd)
        {
            h.all.push(store::Entry { cmd: cmd.trim_end().into(), dir: dir.clone() });
        }
        if local {
            self.hist.add(cmd, &dir, self.cfg.save_history);
            if cmd.trim_start().starts_with("git ") {
                let root = session::branch(&windows_path(&dir)).0;
                if !root.is_empty() && !self.state.repos.contains(&root) {
                    self.state.repos.push(root);
                    self.save_state();
                }
            }
        }
        self.redraw();
    }

    pub fn save_state(&self) {
        let _ = store::save("state.json", &serde_json::to_string(&self.state).unwrap());
    }

    /// Finds the grey text for what stands in the input box.
    pub fn suggest(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        t.hint.clear();
        if t.ed.text.trim().is_empty() || t.ed.cur != t.ed.text.len() || t.ed.text.contains('\n') {
            return;
        }
        let Some(s) = &t.ses else { return };
        let dir = s.lock().dir.clone();
        if let Some(c) = t.theirs.as_ref().unwrap_or(&self.hist).suggest(&t.ed.text, &dir).filter(|c| !c.contains('\n')) {
            t.hint = c[t.ed.text.len()..].into();
        }
    }

    /// Goes through older and newer commands.
    fn history(&mut self, up: bool) {
        let t = &mut self.tabs[self.at];
        // Commands of one machine are never offered on another.
        let all = &t.theirs.as_ref().unwrap_or(&self.hist).all;
        let n = all.len();
        if t.walk.is_none() {
            t.draft = t.ed.text.clone();
        }
        let mut at = t.walk.unwrap_or(n);
        loop {
            if up && at == 0 || !up && at >= n {
                if up || t.walk.is_none() {
                    return;
                }
                break;
            }
            at = if up { at - 1 } else { at + 1 };
            // Skip what is already shown, and commands that do not start with what was typed first.
            if at == n || all[at].cmd != t.ed.text && all[at].cmd.starts_with(&t.draft) {
                break;
            }
        }
        let c = if at >= n { t.draft.clone() } else { all[at].cmd.clone() };
        t.walk = (at < n).then_some(at);
        t.ed.set(&c);
        t.hint.clear();
    }

    // ---- keys ----

    pub fn key(&mut self, k: Key) {
        if k.up {
            if self.dlg.is_empty() && self.pop.is_none() && self.palette.is_none() && self.page.is_none() && self.rename.is_none() && self.tab().find.is_none() {
                self.to_program(&k);
            }
            return;
        }
        self.redraw();
        if !self.dlg.is_empty() {
            return self.dialog_key(&k);
        }
        if self.rename.is_some() {
            return self.rename_key(&k);
        }
        if self.pop.is_some() {
            return self.pop_key(&k);
        }
        if self.palette.is_some() {
            return self.palette_key(&k);
        }
        if self.page.is_some() && self.page_key(&k) {
            return;
        }
        if self.shortcut(&k) || self.page.is_some() {
            return;
        }
        if self.tab().find.is_some() && !k.ctrl {
            return self.find_key(&k);
        }
        if self.busy() {
            let t = self.tab();
            t.sel = None;
            t.scroll = 0;
            // This stops most programs, and they do not report that. If one goes on, its next message says so.
            if k.is(VK_ESCAPE) && t.mark == Mark::Working {
                t.mark = Mark::None;
            }
            self.to_program(&k);
        } else {
            self.edit_key(&k);
        }
    }

    pub fn busy(&self) -> bool {
        self.tabs[self.at].ses.as_ref().is_some_and(|s| s.lock().busy())
    }

    fn to_program(&mut self, k: &Key) {
        let Some(s) = &self.tabs[self.at].ses else { return };
        let sc = s.lock();
        if sc.busy() {
            let mode = sc.mode();
            let b = if mode.intersects(TermMode::KITTY_KEYBOARD_PROTOCOL) { k.extended(mode) } else if sc.win_keys { k.record() } else { k.classic(mode.contains(TermMode::APP_CURSOR)) };
            if !b.is_empty() {
                sc.send(b);
            }
        }
    }

    /// Text without a key: from an input method, the emoji panel, or a script.
    pub fn typed(&mut self, t: &str) {
        self.redraw();
        if let Some((_, ed)) = &mut self.rename {
            return ed.insert(t);
        }
        if let Some(d) = self.dlg.last_mut() {
            if let Part::Field(i) = d.focus {
                d.fields[i].ed.insert(t);
            }
            return;
        }
        if self.pop.is_some() {
            return;
        }
        if let Some(p) = &mut self.palette {
            p.ed.insert(t);
            return p.fill();
        }
        if self.page.is_some() {
            return self.page_text(t);
        }
        if let Some(f) = &mut self.tab().find {
            f.ed.insert(t);
            return self.look(Some(true));
        }
        if self.busy() {
            if let Some(s) = &self.tabs[self.at].ses {
                s.lock().send(t);
            }
        } else {
            self.tab().ed.insert(t);
            self.edited();
        }
    }

    /// Keys that always belong to Swishell. True if the key is used.
    fn shortcut(&mut self, k: &Key) -> bool {
        let (vk, n) = (VIRTUAL_KEY(k.vk), self.tabs.len());
        let has_sel = self.tab().sel.is_some_and(|(a, b)| a != b);
        if let Some(a) = action::chord(k).and_then(|c| action::by_keys(&self.cfg, &c)) {
            // Without anything for Swishell to do, the keys go to the running program.
            if self.can(a) {
                self.perform(a);
                return true;
            }
        }
        match (k.ctrl, k.shift, k.alt, vk) {
            (true, false, false, VK_NEXT) => self.select((self.at + 1) % n),
            (true, false, false, VK_PRIOR) => self.select((self.at + n - 1) % n),
            (true, false, false, VK_9) => self.select(n - 1),
            (true, false, false, v) if (VK_1.0..=VK_8.0).contains(&v.0) => self.select((v.0 - VK_1.0) as usize),
            (true, false, false, VK_INSERT) => self.copy(),
            (true, false, false, VK_C) if has_sel => self.copy(),
            (true, false, false, VK_V) | (false, true, false, VK_INSERT) => self.paste(),
            (true, true, false, VK_OEM_PLUS) => self.zoom(1.0),
            (true, false, false, VK_I) if self.tab().offer.is_some() => self.turn_on(),
            _ => return false,
        }
        true
    }

    pub fn default_kind(&self) -> Kind {
        self.kind_of(&self.cfg.shell).unwrap_or(Kind::PowerShell)
    }

    pub fn zoom(&mut self, by: f32) {
        let size = if by == 0.0 { self.cfg.font_size } else { (self.f.size + by).clamp(6.0, 48.0) };
        self.f.set(size, self.f.scale);
        self.resized();
    }

    /// The window or the text has another size now.
    pub fn resized(&mut self) {
        for i in 0..self.tabs.len() {
            if let Some(s) = &self.tabs[i].ses {
                s.resize(self.grid(i));
            }
        }
        self.view = self.view_of(self.at);
        self.redraw();
    }

    fn edit_key(&mut self, k: &Key) {
        let cols = self.edit_cols();
        let busy_box = self.tab().ed.sel().is_empty();
        let t = &mut self.tabs[self.at];
        let at_end = t.ed.cur == t.ed.text.len();
        let (c, s) = (k.ctrl, k.shift);
        if k.types() {
            t.ed.insert(&k.text);
            return self.edited();
        }
        if let Some(m) = t.menu.as_mut().filter(|m| m.shown() && !c && !k.alt) {
            match VIRTUAL_KEY(k.vk) {
                VK_TAB if s => return m.step(-1),
                VK_TAB | VK_DOWN => return m.step(1),
                VK_UP => return m.step(-1),
                VK_NEXT => return m.step(8),
                VK_PRIOR => return m.step(-8),
                VK_RETURN if !s => return self.accept(self.at),
                _ => {}
            }
        }
        if t.filling && k.is(VK_TAB) && !c && !k.alt {
            match store::blank(&t.ed.text, t.ed.cur) {
                Some(r) => {
                    t.ed.go(r.start, false);
                    t.ed.go(r.end, true);
                    return;
                }
                None => t.filling = false,
            }
        }
        match VIRTUAL_KEY(k.vk) {
            VK_ESCAPE if t.menu.is_some() => return t.menu = None,
            VK_TAB if !c && !k.alt => return self.complete(true),
            VK_R if c => return self.recall(),
            VK_RETURN if s || k.alt => t.ed.insert("\n"),
            VK_J if c => t.ed.insert("\n"),
            VK_RETURN => return self.submit(),
            VK_BACK => t.ed.erase(true, c),
            VK_DELETE => t.ed.erase(false, c),
            VK_RIGHT | VK_END if at_end && !s && !t.hint.is_empty() => {
                let all = std::mem::take(&mut t.hint);
                let n = if c && k.is(VK_RIGHT) { Editor::new(&all).next_word(0) } else { all.len() };
                t.ed.insert(&all[..n]);
            }
            VK_F if c => {
                let all = std::mem::take(&mut t.hint);
                if !all.is_empty() {
                    t.ed.insert(&all);
                }
            }
            VK_LEFT => t.ed.left(c, s),
            VK_RIGHT => t.ed.right(c, s),
            VK_HOME if c => t.ed.go(0, s),
            VK_END if c => t.ed.go(t.ed.text.len(), s),
            VK_HOME => t.ed.home(s),
            VK_END => t.ed.end(s),
            VK_UP if c => return self.pick(true, s),
            VK_DOWN if c => return self.pick(false, s),
            VK_UP => {
                if !t.ed.vertical(true, s, cols) {
                    return self.history(true);
                }
            }
            VK_DOWN => {
                if !t.ed.vertical(false, s, cols) {
                    return self.history(false);
                }
            }
            VK_PRIOR => return self.scroll_by(self.area.h - self.f.ch),
            VK_NEXT => return self.scroll_by(self.f.ch - self.area.h),
            VK_ESCAPE => (t.picked, t.sel) = (None, None),
            VK_A if c => t.ed.all(),
            VK_Z if c && s => t.ed.redo(),
            VK_Z if c => t.ed.undo(),
            VK_Y if c => t.ed.redo(),
            VK_X if c => {
                if !busy_box {
                    let x = t.ed.selected().to_string();
                    t.ed.insert("");
                    paste::put(self.hwnd, &x);
                }
            }
            VK_C if c => {
                if busy_box {
                    t.ed.set("");
                    t.menu = None;
                    t.shots.clear();
                    t.queue = None;
                } else {
                    let x = t.ed.selected().to_string();
                    paste::put(self.hwnd, &x);
                    return;
                }
            }
            VK_D if c && t.ed.text.is_empty() && t.ses.as_ref().is_some_and(|s| s.lock().bash()) => return self.run(self.at, "exit"),
            VK_L if c => return self.clear(),
            _ => return,
        }
        self.edited();
    }

    pub fn clear(&mut self) {
        let t = self.tab();
        (t.scroll, t.sel, t.picked) = (0, None, None);
        if let Some(s) = &t.ses {
            s.lock().clear();
        }
    }

    /// The text in the input box has changed.
    fn edited(&mut self) {
        let t = &mut self.tabs[self.at];
        t.shots.retain(|s| t.ed.text.contains(&s.path));
        (t.scroll, t.picked) = (0, None);
        self.suggest(self.at);
        self.complete(false);
    }

    /// Selects the previous or next block, or goes to the top or bottom of the selected one.
    fn pick(&mut self, up: bool, edge: bool) {
        let list: Vec<usize> = self.with_screen(|sc| sc.blocks.iter().enumerate().filter(|(_, b)| !b.cmd.is_empty()).map(|(i, _)| i).collect()).unwrap_or_default();
        let t = self.tab();
        if edge {
            if let Some(p) = t.picked {
                self.show_block(p, !up);
            }
            return;
        }
        let at = t.picked.and_then(|p| list.iter().position(|i| *i == p));
        t.picked = match (at, up) {
            (None, true) => list.last().copied(),
            (None, false) => None,
            (Some(a), true) => Some(list[a.saturating_sub(1)]),
            (Some(a), false) => list.get(a + 1).copied(),
        };
        match t.picked {
            Some(p) => self.show_block(p, true),
            None => t.scroll = 0,
        }
    }

    pub fn with_screen<T>(&self, f: impl FnOnce(&mut Screen) -> T) -> Option<T> {
        self.tabs[self.at].ses.as_ref().map(|s| f(&mut s.lock()))
    }

    // ---- small menus ----

    pub fn shell_menu(&mut self) {
        let mut items: Vec<(char, String, Act)> = self.shells().into_iter().map(|(n, k)| ('\u{E756}', n, Act::NewTab(k))).collect();
        items.extend(self.servers.iter().map(|s| (SERVER_ICON, s.label().to_string(), Act::Connect(s.clone()))));
        items.push(('\u{E710}', "Add SSH connection".into(), Act::AddServer));
        let at = self.hits.iter().find(|h| h.1 == Hit::Plus).map_or((0, 0), |h| (h.0.x, h.0.b() + self.f.s(4.0)));
        self.pop = Some(Pop { at, items, sel: Some(0) });
    }

    fn block_menu(&mut self, b: Option<usize>, at: (i32, i32)) {
        let has_sel = self.tab().sel.is_some_and(|(a, b)| a != b);
        let mut items = vec![];
        if has_sel {
            items.push(('\u{E8C8}', "Copy".to_string(), Act::Copy));
        }
        if let Some(i) = b {
            self.tab().picked = Some(i);
            if !has_sel {
                items.push(('\u{E8C8}', "Copy".into(), Act::Copy));
            }
            items.push(('\u{E756}', "Copy command".into(), Act::CopyCommand));
            items.push(('\u{E8A4}', "Copy output".into(), Act::CopyOutput));
            items.push(('\u{E943}', "Copy as Markdown".into(), Act::CopyMarkdown));
            items.push(('\u{E74E}', "Save output to a file".into(), Act::SaveOutput));
            items.push(('\u{E734}', "Save command".into(), Act::SaveCommand));
            if !self.cfg.assistant.trim().is_empty() {
                items.push(('\u{E99A}', "Ask the AI assistant".into(), Act::AskAssistant));
            }
            if self.can_repeat(i) {
                items.push(('\u{E72C}', "Run again".into(), Act::Again));
            }
        }
        if !items.is_empty() {
            self.pop = Some(Pop { at, items, sel: None });
        }
    }

    /// A command may only run again in the shell it came from.
    pub fn can_repeat(&self, i: usize) -> bool {
        self.with_screen(|sc| sc.phase == Phase::Ready && sc.blocks.get(i).is_some_and(|b| b.shell == sc.shell_id())).unwrap_or(false)
    }

    fn pop_key(&mut self, k: &Key) {
        let Some(p) = &mut self.pop else { return };
        let n = p.items.len();
        match VIRTUAL_KEY(k.vk) {
            VK_ESCAPE => self.pop = None,
            VK_DOWN | VK_TAB if !k.shift => p.sel = Some(p.sel.map_or(0, |s| (s + 1) % n)),
            VK_UP | VK_TAB => p.sel = Some(p.sel.map_or(n - 1, |s| (s + n - 1) % n)),
            VK_RETURN | VK_SPACE => {
                if let Some(s) = p.sel {
                    let a = p.items[s].2.clone();
                    self.pop = None;
                    self.act(a);
                }
            }
            VK_CONTROL | VK_SHIFT | VK_MENU => {}
            _ => self.pop = None,
        }
    }

    pub fn act(&mut self, a: Act) {
        match a {
            Act::Do(a) => self.perform(a),
            Act::NewTab(k) => self.open(k, None),
            Act::Copy => self.copy(),
            Act::CopyCommand | Act::CopyOutput => {
                let Some(p) = self.tab().picked else { return };
                if let Some(t) = self.with_screen(|sc| sc.blocks.get(p).map(|b| if a == Act::CopyCommand { b.text.clone() } else { b.output() })).flatten() {
                    paste::put(self.hwnd, &t);
                }
            }
            Act::Again => {
                let Some(p) = self.tab().picked else { return };
                if self.can_repeat(p)
                    && let Some(c) = self.with_screen(|sc| sc.blocks[p].text.clone())
                {
                    self.run(self.at, &c);
                }
            }
            Act::Rename(i) => self.start_rename(i),
            Act::CloseTab(i) => self.close(i, false),
            Act::Connect(s) => self.connect(s),
            Act::AddServer => self.edit_server(None, None),
            Act::Edit(s) => self.edit_server(Some(s), None),
            Act::Remove(s) => {
                let text = format!("\"{}\" ({}) is removed from Swishell, together with its saved password. Nothing changes on the server.", s.label(), s.at());
                self.dlg.push(Dialog::new("Remove this connection?", text, &["Cancel", "Remove"], Ask::Remove(s)));
            }
            other => self.act_more(other),
        }
    }

    /// Turns on blocks in the shell behind a typed `ssh`.
    pub fn turn_on(&mut self) {
        let t = &mut self.tabs[self.at];
        let (Some(o), Some(s)) = (t.offer.take(), &t.ses) else { return };
        let name = self.servers.iter().find(|x| (&x.user, &x.host, x.port) == (&o.user, &o.host, o.port)).unwrap_or(&o).label().to_string();
        let mut sc = s.lock();
        // From this PC the same command leads there again, for uploads. From a server it leads elsewhere.
        if sc.host().is_none() {
            let typed = sc.blocks.last().and_then(|b| ssh::parse(&b.text)).map(|p| (p.1, windows_path(&sc.dir)));
            // A password for the server before must not go to this one.
            (t.reach, t.pass) = (Some(Reach { depth: sc.levels.len() + 1, server: o, typed }), None);
        }
        sc.set_up(Some(name));
        drop(sc);
        self.redraw();
    }

    // ---- copy and paste ----

    pub fn copy(&mut self) {
        let t = &self.tabs[self.at];
        let text = match (t.sel, t.picked) {
            (Some((a, b)), _) if a != b => self.with_screen(|sc| block::copy(&sc.blocks, a.min(b), a.max(b))),
            (_, Some(p)) => self.with_screen(|sc| sc.blocks.get(p).map(|b| format!("{}\n{}", b.text, b.output()))).flatten(),
            _ if !t.ed.sel().is_empty() => Some(t.ed.selected().into()),
            _ => None,
        };
        if let Some(x) = text
            && paste::put(self.hwnd, &x)
        {
            self.tab().sel = None;
        }
    }

    pub fn paste(&mut self) {
        let clip = match paste::get(self.hwnd) {
            Ok(c) => c,
            Err(e) => return self.say(e),
        };
        let one = |t: &str| session::clean(t).trim_matches('\n').replace('\n', " ");
        if let Some(d) = self.dlg.last_mut() {
            if let (Part::Field(i), paste::Clip::Text(t)) = (d.focus, clip) {
                d.fields[i].ed.insert(&one(&t));
                if i == SERVER {
                    d.spread();
                }
            }
            return;
        }
        if let Some((_, ed)) = &mut self.rename {
            if let paste::Clip::Text(t) = clip {
                ed.insert(&one(&t));
            }
            return;
        }
        if self.palette.is_some() || self.page.is_some() {
            if let paste::Clip::Text(t) = clip {
                self.typed(&one(&t));
            }
            return;
        }
        match clip {
            paste::Clip::Text(t) => {
                if let Some(f) = &mut self.tab().find {
                    f.ed.insert(session::clean(&t).lines().next().unwrap_or(""));
                    self.look(Some(true));
                } else {
                    self.paste_text(&t);
                }
            }
            paste::Clip::Files(f) => self.paste_files(&f),
            paste::Clip::Picture(p) => self.paste_files(&[p.to_string_lossy().into()]),
            paste::Clip::Nothing => {}
        }
    }

    fn paste_text(&mut self, t: &str) {
        let tab = &mut self.tabs[self.at];
        tab.scroll = 0;
        if let Some(s) = &tab.ses {
            let sc = s.lock();
            if sc.busy() {
                let lines = session::clean(t).trim_end().lines().count();
                if lines > 1 && self.cfg.warn_paste && !sc.mode().contains(TermMode::BRACKETED_PASTE) {
                    drop(sc);
                    let first = session::clean(t).lines().take(6).collect::<Vec<_>>().join("\n");
                    let mut d = Dialog::new(format!("Paste {lines} lines?"), format!("The running program may carry out each line at once:\n\n\t{}{}", first.replace('\n', "\n\t"), if lines > 6 { "\n\t..." } else { "" }), &["Cancel", "Paste"], Ask::Paste(tab.id, t.into()));
                    d.focus = Part::Button(0);
                    self.dlg.push(d);
                    return;
                }
                return sc.paste(t);
            }
        }
        tab.ed.insert(&session::clean(t));
        self.edited();
    }

    /// Pastes the paths of files. In the input box, pictures also show a small preview.
    pub fn paste_files(&mut self, files: &[String]) {
        if self.page.is_some() {
            return;
        }
        // Linux under Windows sees this PC's drives under /mnt.
        if matches!(self.tab().kind, Kind::Wsl(_)) {
            let v: Vec<String> = files.iter().map(|f| linux_path(f)).map(|f| paste::path_text(&f)).collect();
            return self.paste_text(&(v.join(" ") + " "));
        }
        if self.with_screen(|sc| sc.host().is_some()).unwrap_or(false) || self.tab().kind == Kind::Server {
            return self.say("Not pasted: the server cannot open pictures and files on this PC. The plus icon uploads files.");
        }
        // Bash would swallow the backslashes.
        let bash = !self.busy() && self.with_screen(|sc| sc.bash()).unwrap_or(false);
        let text = files.iter().map(|f| paste::path_text(&if bash { f.replace('\\', "/") } else { f.clone() })).collect::<Vec<_>>().join(" ");
        if self.busy() {
            // A space ends the path, so that the next words do not stick to it.
            return self.paste_text(&(text + " "));
        }
        let ed = &self.tab().ed;
        let gap = if ed.text[..ed.sel().start].ends_with(|c: char| !c.is_whitespace()) { " " } else { "" };
        for f in files.iter().filter(|f| paste::is_picture(f)) {
            let (w, h) = (self.f.s(58.0), self.f.s(36.0));
            if let Ok(image) = paste::thumb(Path::new(f), w, h) {
                self.tab().shots.push(Shot { path: if bash { f.replace('\\', "/") } else { f.clone() }, image });
            }
        }
        self.tab().ed.insert(&format!("{gap}{text} "));
        self.edited();
    }

    // ---- find ----

    /// Searches again. `Some(true)` goes to the last match, `Some(false)` to the first, `None` stays.
    pub fn look(&mut self, jump: Option<bool>) {
        let t = &mut self.tabs[self.at];
        let (Some(f), Some(s)) = (&mut t.find, &t.ses) else { return };
        let mut sc = s.lock();
        sc.refresh();
        f.hits.clear();
        let find = f.ed.text.to_ascii_lowercase();
        if !find.is_empty() {
            'all: for (i, b) in sc.blocks.iter().enumerate() {
                for out in [false, true] {
                    for line in 0..if out { b.count() } else { b.cmd.len() } {
                        let l = b.get(out, line).unwrap().text.to_ascii_lowercase();
                        for (byte, m) in l.match_indices(&find) {
                            f.hits.push((Pos { block: i, out, line, byte }, byte + m.len()));
                            if f.hits.len() >= 10_000 {
                                break 'all;
                            }
                        }
                    }
                }
            }
        }
        f.at = match jump { Some(true) => f.hits.len().saturating_sub(1), Some(false) => 0, None => f.at.min(f.hits.len().saturating_sub(1)) };
        drop(sc);
        if jump.is_some() {
            self.show_match();
        }
    }

    fn show_match(&mut self) {
        if let Some(p) = self.tab().find.as_ref().and_then(|f| f.hits.get(f.at)).map(|h| h.0) {
            self.show_pos(p);
        }
    }

    pub fn find_next(&mut self, up: bool) {
        if let Some(f) = &mut self.tab().find {
            let n = f.hits.len();
            if n > 0 {
                f.at = if up { (f.at + n - 1) % n } else { (f.at + 1) % n };
            }
        }
        self.show_match();
    }

    fn find_key(&mut self, k: &Key) {
        match VIRTUAL_KEY(k.vk) {
            VK_ESCAPE => self.tab().find = None,
            VK_RETURN | VK_F3 => self.find_next(!k.shift),
            VK_UP => self.find_next(true),
            VK_DOWN => self.find_next(false),
            _ => {
                let Some(f) = &mut self.tab().find else { return };
                if field_key(&mut f.ed, k) {
                    self.look(Some(true));
                }
            }
        }
    }

    // ---- dialogs and renaming ----

    fn dialog_key(&mut self, k: &Key) {
        let Some(d) = self.dlg.last_mut() else { return };
        let parts = d.parts();
        let at = parts.iter().position(|p| *p == d.focus).unwrap_or(0);
        let vk = VIRTUAL_KEY(k.vk);
        let button = matches!(d.focus, Part::Button(_));
        let step = match vk {
            VK_TAB => Some(k.shift),
            VK_UP => Some(true),
            VK_DOWN => Some(false),
            VK_LEFT | VK_RIGHT if button => Some(vk == VK_LEFT),
            _ => None,
        };
        if let Some(back) = step {
            d.spread();
            d.focus = parts[(at + if back { parts.len() - 1 } else { 1 }) % parts.len()];
            if let Part::Field(i) = d.focus {
                d.fields[i].ed.all();
            }
            return;
        }
        match vk {
            VK_ESCAPE => self.press(Part::Button(0)),
            VK_RETURN if matches!(d.focus, Part::Field(_) | Part::Switch | Part::Keep) => {
                let last = Part::Button(d.buttons.len() - 1);
                self.press(last);
            }
            VK_RETURN | VK_SPACE if !matches!(d.focus, Part::Field(_)) => {
                let f = d.focus;
                self.press(f);
            }
            VK_LEFT | VK_RIGHT if d.focus == Part::Switch => d.key = Some(vk == VK_RIGHT),
            VK_V if k.ctrl => self.paste(),
            _ => {
                if let Part::Field(i) = d.focus {
                    let f = &mut d.fields[i];
                    if matches!(vk, VK_C | VK_X) && k.ctrl {
                        if !f.hidden && !f.ed.sel().is_empty() {
                            paste::put(self.hwnd, f.ed.selected());
                            if vk == VK_X {
                                f.ed.insert("");
                            }
                        }
                    } else {
                        field_key(&mut f.ed, k);
                    }
                }
            }
        }
    }

    pub fn press(&mut self, p: Part) {
        self.redraw();
        let Some(d) = self.dlg.last_mut() else { return };
        d.focus = p;
        match p {
            Part::Field(_) => {}
            Part::Switch => d.key = d.key.map(|k| !k),
            Part::Keep => d.keep = d.keep.map(|k| !k),
            Part::Browse => self.browse_key(),
            Part::Extra => self.test_server(),
            Part::Button(i) => self.button(i > 0),
        }
    }

    /// Closes the dialog. `yes`: with its main button.
    fn button(&mut self, yes: bool) {
        let Some(mut d) = self.dlg.pop() else { return };
        if let Ask::Edit { .. } = d.ask {
            if yes && let Err(e) = self.save_server(&mut d) {
                d.said = Some((Some(false), e));
                self.dlg.push(d);
                return;
            }
            if let Ask::Edit { test: Some((_, stop)), .. } = &d.ask {
                stop.store(true, SeqCst);
            }
            self.next_question();
            return;
        }
        match d.ask {
            Ask::CloseTab(id) if yes => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    self.close(i, true);
                }
            }
            Ask::CloseWindow if yes => self.quit = true,
            Ask::Remove(s) if yes => {
                self.servers.retain(|x| *x != s);
                if let Err(e) = ssh::save(&self.servers) {
                    self.say(format!("The list could not be saved: {e}"));
                }
                if !self.servers.iter().any(|x| (&s.user, &s.host, s.port) == (&x.user, &x.host, x.port)) {
                    ssh::forget(&s);
                }
            }
            Ask::Question { tab, about, reply } => {
                let answer = yes.then(|| d.fields.first().map_or("yes".to_string(), |f| f.ed.text.clone()));
                if let (Some(a), true) = (&answer, matches!(about, About::Password | About::Key)) {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab) {
                        t.pass = Some((about, a.clone()));
                        t.keep = Some(a.clone()).filter(|_| d.keep == Some(true));
                    } else if let (Some(e), About::Password) = (self.dlg.last_mut().filter(|e| e.key.is_some()), about) {
                        e.fields[PASSWORD].ed.set(a);
                    }
                }
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab) {
                    t.answered = Instant::now();
                    // Without an answer ssh.exe would ask again.
                    if let (None, Some(u)) = (&answer, &t.up) {
                        u.stop.store(true, SeqCst);
                    }
                }
                let _ = reply.send(answer);
            }
            Ask::Replace { reply, tab } => {
                if yes {
                    self.remotes.iter_mut().filter(|r| r.tab == tab).for_each(|r| r.yes = true);
                }
                let _ = reply.send(yes);
            }
            Ask::Run(ids, c) if yes => {
                let to: Vec<usize> = self.tabs.iter().enumerate().filter(|(_, t)| ids.contains(&t.id)).map(|(i, _)| i).collect();
                self.launch(&to, &c);
            }
            Ask::Paste(id, t) if yes => {
                if let Some(s) = self.tabs.iter().find(|t| t.id == id).and_then(|t| t.ses.as_ref()) {
                    s.lock().paste(&t);
                }
            }
            Ask::Name(w) if yes => self.named(w, d.fields.iter().map(|f| f.ed.text.trim().to_string()).collect()),
            Ask::Sure(what) if yes => self.sure(what),
            _ => {}
        }
        self.next_question();
    }

    pub fn start_rename(&mut self, i: usize) {
        let mut ed = Editor::new(&self.title(i));
        ed.all();
        self.rename = Some((i, ed));
    }

    fn rename_key(&mut self, k: &Key) {
        let Some((i, ed)) = &mut self.rename else { return };
        match VIRTUAL_KEY(k.vk) {
            VK_ESCAPE => self.rename = None,
            VK_RETURN => {
                let (i, name) = (*i, ed.text.trim().to_string());
                self.rename = None;
                // An empty name brings the automatic title back.
                self.tabs[i].name = (!name.is_empty()).then_some(name);
            }
            VK_V if k.ctrl => self.paste(),
            _ => {
                field_key(ed, k);
            }
        }
    }

    // ---- mouse ----

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1)
    }

    /// Cell of the running program under the mouse.
    fn program_cell(&self, sc: &mut Screen, x: i32, y: i32) -> (usize, usize) {
        let col = ((x - self.view.x - self.f.s(SIDE)).max(0) / self.f.cw) as usize;
        let last = sc.blocks.len().wrapping_sub(1);
        let row = match self.places.iter().find(|p| p.0 == last) {
            Some((i, top, _)) if !sc.alt() => {
                let plain = sc.phase == Phase::Plain;
                let head = self.head(&sc.blocks[*i], plain);
                let done = sc.blocks[*i].done_rows(self.cols()) as i32;
                sc.grid_row((y - top - head).div_euclid(self.f.ch) - done)
            }
            _ => (y - self.area.y - self.f.s(4.0)).div_euclid(self.f.ch),
        };
        (col.min(sc.size.0 - 1), row.clamp(0, sc.size.1 as i32 - 1) as usize)
    }

    pub fn cols(&self) -> usize {
        ((self.view.w - 2 * self.f.s(SIDE)) / self.f.cw).clamp(10, 1000) as usize
    }

    fn mods() -> (bool, bool, bool) {
        let d = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        (d(VK_SHIFT), d(VK_MENU), d(VK_CONTROL))
    }

    /// Passes a mouse event to the program if it wants the mouse. `Shift` keeps it for Swishell.
    fn mouse_to_program(&mut self, p: Press, button: u8, x: i32, y: i32) -> bool {
        let m = Self::mods();
        let t = &self.tabs[self.at];
        let Some(s) = &t.ses else { return false };
        let mut sc = s.lock();
        let mode = sc.mode();
        if !sc.busy() || !mode.intersects(TermMode::MOUSE_MODE) || m.0 || t.scroll > 0 {
            return false;
        }
        let (c, r) = self.program_cell(&mut sc, x, y);
        if let Some(b) = keys::mouse(mode, p, button, c, r, m) {
            sc.send(b);
        }
        true
    }

    /// `button`: 0 left, 1 middle, 2 right.
    pub fn down(&mut self, x: i32, y: i32, button: u8) {
        self.redraw();
        self.mouse = (x, y);
        let mut hit = self.hit(x, y);
        self.clicked = hit;
        if let Some(Hit::Pane(i)) = hit {
            // The click also counts inside the pane.
            self.select(i);
            self.draw();
            hit = self.hit(x, y);
        }
        let (when, cx, cy, n) = self.clicks;
        let near = (x - cx).abs() < 5 && (y - cy).abs() < 5 && when.elapsed() < Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        self.clicks = (Instant::now(), x, y, if near && button == 0 { n % 3 + 1 } else { 1 });
        let clicks = self.clicks.3;

        if !self.dlg.is_empty() {
            match hit {
                Some(Hit::Part(Part::Field(i))) => {
                    let r = self.hits.iter().find(|h| h.1 == Hit::Part(Part::Field(i))).unwrap().0;
                    self.press(Part::Field(i));
                    self.click_field(i, x - r.x, clicks);
                }
                Some(Hit::Part(p)) => self.press(p),
                Some(Hit::Eye) => {
                    let d = self.dlg.last_mut().unwrap();
                    if let Some(f) = d.fields.iter_mut().find(|f| f.label == "Password") {
                        f.hidden = !f.hidden;
                    }
                }
                _ => {}
            }
            return;
        }
        if self.pop.is_some() {
            match hit {
                Some(Hit::Item(i)) => {
                    let a = self.pop.take().unwrap().items[i].2.clone();
                    self.act(a);
                }
                _ => self.pop = None,
            }
            return;
        }
        if self.palette.is_some() {
            match hit {
                Some(Hit::Choice(i)) => {
                    if let Some(p) = &mut self.palette {
                        p.sel = i;
                    }
                    self.choose_entry();
                }
                Some(Hit::Menu) => {}
                _ => self.palette = None,
            }
            return;
        }
        if let Some(Hit::Ctl(i)) = hit {
            if button == 0 && let Some(a) = self.ctl.get(i).cloned() {
                self.control(i, a);
            }
            return;
        }
        if hit == Some(Hit::PageBar) {
            return self.drag = Drag::Page(y);
        }
        if let Some((i, _)) = self.rename
            && hit != Some(Hit::Tab(i))
        {
            self.rename = None;
        }
        if !matches!(hit, Some(Hit::Choice(_) | Hit::Menu)) {
            self.tab().menu = None;
        }
        match (hit, button) {
            (Some(Hit::Choice(i)), 0) => {
                if let Some(m) = &mut self.tab().menu {
                    m.sel = i;
                    self.accept(self.at);
                }
            }
            (Some(Hit::Tab(i)), 0) => {
                if clicks == 2 {
                    self.start_rename(i);
                } else if self.rename.is_none() {
                    self.select(i);
                    self.drag = Drag::Tab(i, x);
                }
            }
            (Some(Hit::Tab(i)), 1) | (Some(Hit::CloseTab(i)), 0) => self.close(i, false),
            (Some(Hit::Tab(i)), 2) => {
                self.select(i);
                let mut items = vec![('\u{E8AC}', "Rename".into(), Act::Rename(i))];
                items.extend(["duplicate_tab", "split_right", "split_down", "unsplit"].iter().filter(|a| self.can(a)).filter_map(|a| action::find(a)).map(|a| (a.3, a.1.to_string(), Act::Do(a.0))));
                items.push(('\u{E711}', "Close tab".into(), Act::CloseTab(i)));
                self.pop = Some(Pop { at: (x, y), items, sel: None });
            }
            (Some(Hit::Plus), 0) => self.open(self.default_kind(), None),
            (Some(Hit::Arrow), 0) => self.shell_menu(),
            (Some(Hit::Do(a)), 0) => self.act(Act::Do(a)),
            (Some(Hit::Bar), 0) => self.drag = Drag::Scroll(y),
            (Some(Hit::CopyOutput(i)), 0) => {
                self.tab().picked = Some(i);
                self.act(Act::CopyOutput);
                self.tab().picked = None;
                self.say("Output copied");
            }
            (Some(Hit::Again(i)), 0) => {
                self.tab().picked = Some(i);
                self.act(Act::Again);
            }
            (Some(Hit::Assist(i)), 0) => {
                self.tab().picked = Some(i);
                self.act(Act::AskAssistant);
            }
            (Some(Hit::More(i)), 0) => self.block_menu(Some(i), (x, y)),
            (Some(Hit::DropShot(i)), 0) => {
                let t = self.tab();
                let s = t.shots.remove(i);
                let q = paste::path_text(&s.path);
                let text = t.ed.text.replacen(&format!("{q} "), "", 1).replacen(&q, "", 1);
                t.ed.set(&text);
                self.edited();
            }
            (Some(Hit::Server(i)), 0) => match self.servers.get(i).cloned() {
                Some(s) => self.connect(s),
                None => self.edit_server(None, None),
            },
            (Some(Hit::Server(i)), 2) => {
                if let Some(s) = self.servers.get(i).cloned() {
                    let flag = if s.important { "Not an important server" } else { "Mark as important" };
                    let items = vec![(SERVER_ICON, "Connect".into(), Act::Connect(s.clone())), ('\u{E70F}', "Edit".into(), Act::Edit(s.clone())), ('\u{E7C1}', flag.into(), Act::Important(s.clone())), ('\u{E74D}', "Remove".into(), Act::Remove(s))];
                    self.pop = Some(Pop { at: (x, y), items, sel: None });
                }
            }
            (Some(Hit::Upload), 0) => self.upload(),
            (Some(Hit::TurnOn), 0) => self.turn_on(),
            (Some(Hit::SaveServer), 0) => {
                let from = self.tab().offer.clone();
                self.edit_server(None, from);
            }
            (Some(Hit::Dismiss), 0) => self.tab().offer = None,
            (Some(Hit::FindNext(up)), 0) => self.find_next(up),
            (Some(Hit::FindClose), 0) => self.tab().find = None,
            (Some(Hit::Edit), 0) => {
                let (row, col) = self.edit_cell(x, y);
                let cols = self.edit_cols();
                let shift = Self::mods().0;
                let ed = &mut self.tab().ed;
                let b = ed.byte(cols, row, col);
                match clicks {
                    2 => { let r = ed.word_at(b); ed.go(r.start, false); ed.go(r.end, true) }
                    3 => { ed.home(false); ed.end(true) }
                    _ => ed.go(b, shift),
                }
                self.drag = Drag::Edit;
                self.tab().sel = None;
                self.suggest(self.at);
            }
            (Some(Hit::Text), b) => {
                if self.mouse_to_program(Press::Down, b, x, y) {
                    self.drag = Drag::Program(b);
                    return;
                }
                let p = self.pos(x, y, true);
                match b {
                    0 => {
                        if Self::mods().2 && let Some(u) = self.link_at(x, y).map(|l| l.1) {
                            return if u.starts_with("http") { crate::window::browse(&u) } else { self.open_editor(&u) };
                        }
                        self.tab().picked = None;
                        match (p, clicks) {
                            (Some(p), 1) => {
                                let from = self.tab().sel.map(|s| s.0).filter(|_| Self::mods().0).unwrap_or(p);
                                self.tab().sel = Some((from, p));
                                self.drag = Drag::Text;
                            }
                            (Some(p), n) => self.tab().sel = self.around(p, n == 3),
                            _ => self.tab().sel = None,
                        }
                    }
                    2 if self.cfg.right_click == "paste" => self.paste(),
                    2 => {
                        let b = self.places.iter().find(|(_, t, h)| y >= *t && y < t + h).map(|p| p.0).filter(|b| self.with_screen(|sc| !sc.blocks[*b].cmd.is_empty()).unwrap_or(false));
                        self.block_menu(b, (x, y));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn moved(&mut self, x: i32, y: i32) {
        let last = std::mem::replace(&mut self.mouse, (x, y));
        match self.drag {
            Drag::Text => {
                self.drag_text();
                self.redraw_soon();
            }
            Drag::Edit => {
                let (row, col) = self.edit_cell(x, y);
                let cols = self.edit_cols();
                let ed = &mut self.tab().ed;
                let b = ed.byte(cols, row, col);
                ed.go(b, true);
                self.redraw_soon();
            }
            Drag::Tab(i, from) if (x - from).abs() > self.f.s(6.0) || self.at != i => {
                let step = self.hits.iter().filter_map(|h| if let Hit::Tab(k) = h.1 { Some((k, h.0)) } else { None }).find(|(k, r)| *k != self.at && x >= r.x && x < r.r());
                if let Some((k, r)) = step
                    && (k > self.at) == (x > r.x + r.w / 2)
                {
                    let t = self.tabs.remove(self.at);
                    self.tabs.insert(k, t);
                    self.at = k;
                }
                self.redraw();
            }
            Drag::Page(from) => {
                if let Some(p) = &mut self.page {
                    p.drag(y - from, self.cv.h);
                }
                self.drag = Drag::Page(y);
                self.redraw();
            }
            Drag::Scroll(from) => {
                let track = (self.area.h - self.thumb.h).max(1);
                let (total, h) = (self.tab().total, self.area.h);
                self.scroll_by((from - y) * (total - h).max(0) / track);
                self.drag = Drag::Scroll(y);
            }
            Drag::Program(b) => {
                if last != (x, y) {
                    self.mouse_to_program(Press::Move, b, x, y);
                }
            }
            _ => {
                let h = self.hit(x, y);
                if h == Some(Hit::Text) && last != (x, y) {
                    self.mouse_to_program(Press::Move, 3, x, y);
                }
                if let (Some(Hit::Item(i)), Some(p)) = (h, &mut self.pop) {
                    p.sel = Some(i);
                }
                // Text needs a new picture for the buttons of the block under the mouse.
                if h != self.hover || matches!(h, Some(Hit::Text | Hit::Item(_))) {
                    if h != self.hover {
                        (self.hover, self.since, self.told, self.clicked) = (h, Instant::now(), false, None);
                    }
                    self.redraw_soon();
                }
            }
        }
    }

    /// Extends the selection to the mouse. Scrolls when the mouse is above or below the text.
    fn drag_text(&mut self) {
        let (x, y) = self.mouse;
        if y < self.area.y {
            self.scroll_by(self.f.ch);
        } else if y >= self.area.b() {
            self.scroll_by(-self.f.ch);
        }
        if let (Some(p), Some(s)) = (self.pos(x, y.clamp(self.area.y, self.area.b() - 1), true), self.tab().sel.as_mut()) {
            s.1 = p;
        }
    }

    pub fn up(&mut self, x: i32, y: i32, button: u8) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Program(_) => {
                self.mouse_to_program(Press::Up, button, x, y);
            }
            Drag::Text => {
                if let Some((a, b)) = self.tab().sel
                    && a == b
                {
                    // A plain click selects the block.
                    self.tab().sel = None;
                    let hit = self.places.iter().find(|(_, t, h)| y >= *t && y < t + h).map(|p| p.0);
                    let hit = hit.filter(|b| !self.busy() && self.with_screen(|sc| !sc.blocks[*b].cmd.is_empty()).unwrap_or(false));
                    self.tab().picked = hit;
                } else if self.cfg.copy_on_select {
                    let sel = self.tab().sel;
                    self.copy();
                    self.tab().sel = sel;
                }
            }
            _ => {}
        }
        self.redraw();
    }

    /// `rows` is positive for up. `x`, `y` tell which program row gets the wheel.
    pub fn wheel(&mut self, rows: f32, x: i32, y: i32) {
        let n = rows.abs().ceil() as usize;
        if let Some(p) = &mut self.palette {
            p.step(if rows > 0.0 { -(n as isize + 1) } else { n as isize + 1 });
            return self.redraw();
        }
        if let Some(p) = &mut self.page {
            p.scroll(-(rows * self.f.s(22.0) as f32) as i32);
            return self.redraw();
        }
        if let (Some(Hit::Choice(_) | Hit::Menu), Some(m)) = (self.hit(x, y), &mut self.tabs[self.at].menu) {
            m.sel = if rows > 0.0 { m.sel.saturating_sub(n) } else { (m.sel + n).min(m.items.len() - 1) };
            m.moved = true;
            return self.redraw();
        }
        if self.busy() {
            let mut any = false;
            for _ in 0..n.min(10) {
                any = self.mouse_to_program(Press::Down, if rows > 0.0 { 64 } else { 65 }, x, y);
            }
            if any {
                return;
            }
            let alt = self.with_screen(|sc| {
                // Full-screen programs without mouse support get arrow keys instead.
                let on = sc.alt() && sc.mode().contains(TermMode::ALTERNATE_SCROLL);
                if on {
                    let app = sc.mode().contains(TermMode::APP_CURSOR);
                    let k = Key { vk: if rows > 0.0 { VK_UP.0 } else { VK_DOWN.0 }, ..Default::default() };
                    sc.send(k.classic(app).repeat(n));
                }
                on || sc.alt()
            });
            if alt == Some(true) {
                return;
            }
        }
        self.scroll_by((rows * self.f.ch as f32) as i32);
    }

    pub fn scroll_by(&mut self, px: i32) {
        let h = self.area.h;
        let t = self.tab();
        t.scroll = (t.scroll + px).clamp(0, (t.total - h).max(0));
        self.redraw_soon();
    }

    // ---- time ----

    /// Does what is due. Returns when to call again, or nothing if the window can sleep.
    pub fn tick(&mut self) -> Option<Duration> {
        let mut soon: Option<Duration> = None;
        let mut again = |d: Duration| soon = Some(soon.map_or(d, |s: Duration| s.min(d)));
        if self.soon {
            let left = FRAME.saturating_sub(self.painted.elapsed());
            if left.is_zero() {
                self.redraw();
            } else {
                again(left);
            }
        }
        if !self.told && self.hint().is_some() {
            let left = crate::view::WAIT.saturating_sub(self.since.elapsed());
            if left.is_zero() {
                self.redraw();
            } else {
                again(left);
            }
        }
        if let Some((_, t)) = &self.note {
            let left = Duration::from_secs(5).saturating_sub(t.elapsed());
            if left.is_zero() {
                self.note = None;
                self.redraw();
            } else {
                again(left);
            }
        }
        if let Some(m) = self.tabs.get(self.at).and_then(|t| t.menu.as_ref()).filter(|m| m.waits > 0 && !m.seen && !m.items.is_empty()) {
            let left = SHORT.saturating_sub(m.since.elapsed());
            if left.is_zero() {
                self.redraw();
            } else {
                again(left);
            }
        }
        if self.drag == Drag::Text && !self.area.has(self.area.x + 1, self.mouse.1) {
            self.drag_text();
            self.redraw();
            again(Duration::from_millis(30));
        }
        if let Some(d) = self.watch() {
            again(d);
        }
        self.taskbar();
        for i in 0..self.tabs.len() {
            let t = &self.tabs[i];
            if let Some((when, _)) = t.retry.filter(|_| t.error.is_some()) {
                let left = when.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    self.again(i);
                    break;
                }
                again(left);
            }
            let Some(s) = &t.ses else { continue };
            let mut sc = s.lock();
            if let Some(at) = sc.stuck() {
                again(at.saturating_duration_since(Instant::now()));
            }
            if sc.setting_up() {
                sc.check_setup();
                again(Duration::from_millis(200));
            } else if sc.phase == Phase::Boot && matches!(t.kind, Kind::Server | Kind::Wsl(_)) {
                // Nothing to do while ssh.exe connects or waits for an answer.
                let quiet = sc.last.max(t.answered).elapsed();
                let asking = !t.asked.is_empty() || self.dlg.iter().any(|d| matches!(d.ask, Ask::Question { tab, .. } if tab == t.id));
                if sc.at_prompt() {
                    sc.set_up(Some(t.server.as_ref().map_or(t.kind.name(), |s| s.label()).into()));
                    drop(sc);
                    let t = &mut self.tabs[i];
                    if let (Some(p), Some(s)) = (t.keep.take(), &t.server) {
                        ssh::keep(s, &p);
                    }
                    again(Duration::from_millis(200));
                    continue;
                } else if !asking && sc.spoke() {
                    if quiet > Duration::from_secs(6) {
                        sc.plain();
                        drop(sc);
                        self.hand_over(i);
                        self.note = Some(("The shell there shows no usual prompt, so this tab stays an ordinary terminal.".into(), Instant::now()));
                        self.redraw();
                        continue;
                    }
                    again(Duration::from_millis(100));
                }
            } else if sc.phase == Phase::Boot {
                if t.kind == Kind::GitBash && sc.at_prompt() {
                    sc.set_up(None);
                }
                if t.born.elapsed() > Duration::from_secs(10) {
                    sc.plain();
                    self.note = Some(("The shell did not answer in time, so this tab stays an ordinary terminal.".into(), Instant::now()));
                }
                again(Duration::from_millis(50));
            } else if sc.phase == Phase::Running && !t.offered && sc.last.elapsed() < Duration::from_millis(600) && sc.blocks.last().is_some_and(|b| ssh::typed(&b.text).is_some()) {
                // A typed `ssh`: once the server waits at its prompt, offer to turn on blocks.
                if sc.at_prompt() {
                    let from = sc.blocks.last().and_then(|b| ssh::typed(&b.text));
                    let auto = self.cfg.remote_blocks == "always";
                    drop(sc);
                    let t = &mut self.tabs[i];
                    (t.offered, t.offer) = (true, from);
                    if auto && i == self.at {
                        self.turn_on();
                    }
                    self.redraw();
                } else {
                    again(Duration::from_millis(100));
                }
                continue;
            } else if sc.phase == Phase::Running && sc.since.elapsed() < SHORT {
                again(SHORT.saturating_sub(sc.since.elapsed()));
                self.redraw();
            }
            if !sc.happened.is_empty() {
                drop(sc);
                let id = self.tabs[i].id;
                self.shell(id);
                break;
            }
        }
        soon.map(|d| d.max(Duration::from_millis(10)))
    }

    /// Word or line around a place.
    fn around(&self, p: Pos, line: bool) -> Option<(Pos, Pos)> {
        self.with_screen(|sc| {
            let l = &sc.blocks.get(p.block)?.get(p.out, p.line)?.text;
            let r = if line { 0..l.len() } else { word(l, p.byte) };
            Some((Pos { byte: r.start, ..p }, Pos { byte: r.end, ..p }))
        })?
    }

    pub fn link_at(&self, x: i32, y: i32) -> Option<(Pos, String, Range<usize>)> {
        let p = self.pos(x, y, false)?;
        let web = self.with_screen(|sc| sc.blocks.get(p.block)?.get(p.out, p.line)?.link(p.byte))?.filter(|(_, u)| u.starts_with("http://") || u.starts_with("https://"));
        if let Some((r, u)) = web {
            return Some((p, u, r));
        }
        // A file of this PC, as compilers and searches print them: src/main.rs:12:5
        let (dir, text) = self.with_screen(|sc| Some((sc.host().is_none().then(|| windows_path(&sc.dir))?, sc.blocks.get(p.block)?.get(p.out, p.line)?.text.clone())))??;
        let r = word(&text, p.byte);
        let w = text[r.clone()].trim_end_matches(['.', ':']);
        let (file, line) = split_place(w);
        if file.len() < 3 || !file.contains(['.', '/', '\\']) || file.starts_with("\\\\") || file.starts_with("//") {
            return None;
        }
        let path = Path::new(&dir).join(windows_path(file));
        path.is_file().then(|| (p, format!("{}{line}", path.display()), r.start..r.start + w.len()))
    }
}

/// Shortest time between two pictures of running output.
const FRAME: Duration = Duration::from_millis(10);

/// The input box stays for this long after a command starts, so that short commands do not make it flicker.
pub const SHORT: Duration = Duration::from_millis(150);

/// Word for a double click. Paths and addresses stay in one piece.
fn word(l: &str, at: usize) -> Range<usize> {
    let edge = |c: char| c.is_whitespace() || "\"'`()[]{}<>|│,;".contains(c);
    let at = at.min(l.len());
    let on_edge = l[at..].chars().next().is_none_or(edge);
    if on_edge {
        return at..at + l[at..].chars().next().map_or(0, char::len_utf8);
    }
    let a = l[..at].rfind(edge).map_or(0, |i| i + l[i..].chars().next().unwrap().len_utf8());
    let b = l[at..].find(edge).map_or(l.len(), |i| at + i);
    a..b
}

/// Editing keys that work the same in every one-line field. True if the text has changed.
pub fn field_key(ed: &mut Editor, k: &Key) -> bool {
    let before = ed.text.clone();
    if k.types() {
        ed.insert(&k.text);
        return true;
    }
    match VIRTUAL_KEY(k.vk) {
        VK_BACK => ed.erase(true, k.ctrl),
        VK_DELETE => ed.erase(false, k.ctrl),
        VK_LEFT => ed.left(k.ctrl, k.shift),
        VK_RIGHT => ed.right(k.ctrl, k.shift),
        VK_HOME => ed.home(k.shift),
        VK_END => ed.end(k.shift),
        VK_A if k.ctrl => ed.all(),
        VK_Z if k.ctrl => ed.undo(),
        VK_Y if k.ctrl => ed.redo(),
        _ => {}
    }
    ed.text != before
}

/// Splits `main.rs:12:5` into the file and `:12:5`.
pub fn split_place(w: &str) -> (&str, &str) {
    let mut at = w.len();
    for _ in 0..2 {
        match w[..at].rfind(':') {
            Some(i) if i > 1 && i + 1 < at && w[i + 1..at].bytes().all(|b| b.is_ascii_digit()) => at = i,
            _ => break,
        }
    }
    w.split_at(at)
}

/// `C:\Users\me` as Linux under Windows sees it.
pub fn linux_path(p: &str) -> String {
    match p.as_bytes() {
        [d, b':', b'\\', ..] if d.is_ascii_alphabetic() => format!("/mnt/{}/{}", (*d as char).to_ascii_lowercase(), p[3..].replace('\\', "/")),
        _ => p.replace('\\', "/"),
    }
}

/// `/c/Users/me` from Git Bash as a Windows path.
pub fn windows_path(p: &str) -> String {
    // Git Bash calls the folder for temporary files /tmp.
    if let Some(rest) = p.strip_prefix("/tmp").filter(|r| r.is_empty() || r.starts_with('/')) {
        return std::env::temp_dir().to_string_lossy().trim_end_matches('\\').to_string() + &rest.replace('/', "\\");
    }
    let b = p.as_bytes();
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/') {
        return format!("{}:{}", (b[1] as char).to_ascii_uppercase(), if b.len() == 2 { "\\".into() } else { p[2..].replace('/', "\\") });
    }
    p.into()
}

/// Runs a program without a window. Returns its exit code, output and error text. Gives up after `most`, or when `stop` is set.
pub fn quiet(c: &mut Command, most: Duration, stop: &AtomicBool, started: impl FnOnce(u32)) -> Option<(i32, String, String)> {
    use std::{io::Read, os::windows::process::CommandExt, process::Stdio};
    let mut c = c.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    started(c.id());
    fn read(mut from: impl Read + Send + 'static) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut b = vec![];
            let _ = from.by_ref().take(4 << 20).read_to_end(&mut b);
            String::from_utf8_lossy(&b).into_owned()
        })
    }
    let (out, err) = (read(c.stdout.take()?), read(c.stderr.take()?));
    let end = Instant::now() + most;
    loop {
        match c.try_wait() {
            Ok(Some(s)) => return Some((s.code().unwrap_or(-1), out.join().unwrap_or_default(), err.join().unwrap_or_default())),
            Ok(None) if Instant::now() < end && !stop.load(SeqCst) => thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = c.kill();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_paths() {
        assert_eq!(&"see C:\\a\\b.txt, ok"[word("see C:\\a\\b.txt, ok", 6)], "C:\\a\\b.txt");
        assert_eq!(word("a  b", 1), 1..2);
        assert_eq!(windows_path("/c/Users/me"), "C:\\Users\\me");
        assert_eq!(windows_path("/d"), "D:\\");
        assert_eq!(windows_path("/home/me"), "/home/me");
        assert_eq!((split_place("src/a.rs:12:5"), split_place("C:\\a.rs"), split_place("a.rs:7")), (("src/a.rs", ":12:5"), ("C:\\a.rs", ""), ("a.rs", ":7")));
        assert_eq!(linux_path("C:\\My Files\\a.png"), "/mnt/c/My Files/a.png");
        let go = |p: &str, a: &[&str], ms| quiet(Command::new(p).args(a), Duration::from_millis(ms), &AtomicBool::new(false), |_| ());
        assert_eq!(go("cmd", &["/c", "echo hi& echo no>&2& exit 3"], 5000), Some((3, "hi\r\n".into(), "no\r\n".into())));
        assert_eq!(go("ping", &["-n", "9", "127.0.0.1"], 50), None);
    }
}
