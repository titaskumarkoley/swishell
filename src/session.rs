//! One tab's shell: the console link, the markers in its output, and the blocks made from it.

use crate::{
    block::*,
    scan::{Found, Scan},
};
use vt::{
    event::{Event, EventListener, WindowSize},
    grid::Dimensions,
    index::{Column, Line as Row},
    term::{
        Config, Osc52, Term, TermMode,
        cell::{Cell, Flags},
    },
    vte::ansi::{Color, CursorShape, Processor, Rgb},
};
use std::{
    ffi::c_void,
    mem::take,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{Console::*, LibraryLoader::*, Pipes::*, Threading::*},
    },
    core::*,
};

/// Rows that may scroll by between two clean-ups. One read is cut so that it cannot make more.
const SCROLL: usize = 20_000;
/// Shown as "failed" instead of an exit code.
pub const FAILED: i32 = i32::MIN;

pub struct Size(pub usize, pub usize);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

#[derive(Clone, Default)]
pub struct Ears(Arc<Mutex<Vec<Event>>>);

impl EventListener for Ears {
    fn send_event(&self, e: Event) {
        self.0.lock().unwrap().push(e);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The shell is starting.
    Boot,
    /// The shell waits for a command.
    Ready,
    /// A command is on its way to the shell. What the shell prints until it starts is not shown.
    Sent,
    /// A command runs.
    Running,
    /// The command has ended and the next prompt is not there yet.
    Ended,
    /// No markers: the whole tab is an ordinary terminal.
    Plain,
}

/// Something the window has to react to.
#[derive(Debug, PartialEq)]
pub enum Happened {
    Ready,
    /// The command was not complete. It did not run.
    Unfinished(String),
    /// Number of the block that ended.
    Ended(usize),
    /// Keys that no program read during the last command.
    Typed(String),
    /// Answer to a lookup.
    Answer(char, String),
    Bell,
    Copy(String),
    Note(String),
    /// State and percent, see `Found::Progress`.
    Progress(u8, u8),
    /// Blocks are on in a Bash shell.
    Joined,
    /// Blocks could not be turned on.
    Unsuitable(&'static str),
    /// The shell inside this one has ended.
    Left,
    Exit(u32),
}

/// A shell with markers. The last one in the list is the innermost.
pub struct Level {
    code: String,
    pub id: u32,
    pub bash: bool,
    pub host: Option<String>,
    /// Block of the command that started this shell, for example `ssh`.
    inside: Option<usize>,
}

struct Setup {
    code: String,
    since: Instant,
    held: Vec<u8>,
    host: Option<String>,
    /// What to keep of the output so far: all but the prompt.
    kept: Vec<Line>,
}

pub struct Screen {
    pub blocks: Vec<Block>,
    pub phase: Phase,
    pub levels: Vec<Level>,
    pub title: Option<String>,
    pub dir: String,
    pub branch: String,
    pub env: String,
    /// Home folder of the shell, shown as `~`.
    pub home: String,
    pub size: (usize, usize),
    pub win_keys: bool,
    focus: bool,
    pub last: Instant,
    pub since: Instant,
    pub happened: Vec<Happened>,
    term: Term<Ears>,
    vt: Processor,
    ears: Ears,
    scan: Scan,
    tx: Sender<Vec<u8>>,
    pipe: Option<Sender<String>>,
    setup: Option<Setup>,
    sent: String,
    /// Block that receives output now.
    cur: Option<usize>,
    /// First grid row that belongs to it. Negative while a long line is still in the grid's history.
    mark: i32,
    hist: i32,
    tall: i32,
    /// The current block already has all its text: a server session has grown out of it.
    frozen: bool,
    changed: bool,
    shells: u32,
    bytes: usize,
}

fn term(size: (usize, usize), ears: &Ears) -> Term<Ears> {
    let c = Config { scrolling_history: SCROLL, kitty_keyboard: true, osc52: Osc52::OnlyCopy, ..Default::default() };
    Term::new(c, &Size(size.0, size.1), ears.clone())
}

/// Random text for markers and pipe names.
pub fn random() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    // Each RandomState takes its keys from the system's random numbers.
    format!("{:016x}{:016x}", RandomState::new().build_hasher().finish(), RandomState::new().build_hasher().finish())
}

pub fn b64(s: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(s.len().div_ceil(3) * 4);
    for c in s.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            o.push(if k <= c.len() { T[(v >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    o
}

pub fn un64(s: &str) -> Vec<u8> {
    let (mut o, mut v, mut n) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for c in s.bytes() {
        let d = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue };
        v = v << 6 | d as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((v >> n) as u8);
        }
    }
    o
}

/// Removes control characters. Line breaks and tabs stay.
pub fn clean(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect()
}

fn style(c: &Cell) -> Style {
    let mut on = 0;
    for (f, b) in [(Flags::BOLD, BOLD), (Flags::ITALIC, ITALIC), (Flags::STRIKEOUT, STRIKE), (Flags::DIM, DIM), (Flags::INVERSE, INVERSE), (Flags::HIDDEN, HIDDEN)] {
        if c.flags.contains(f) {
            on |= b;
        }
    }
    if c.flags.intersects(Flags::ALL_UNDERLINES) {
        on |= UNDER;
    }
    let mut col = |c: Color| match c {
        Color::Spec(v) => Col::rgb((v.r as u32) << 16 | (v.g as u32) << 8 | v.b as u32),
        Color::Indexed(i) => Col::pal(i),
        Color::Named(n) => match n as usize {
            i @ 0..=15 => Col::pal(i as u8),
            i @ 259..=266 => { on |= DIM; Col::pal((i - 259) as u8) }
            _ => Col::STD,
        },
    };
    let (fg, bg) = (col(c.fg), col(c.bg));
    Style { fg, bg, on }
}

impl Screen {
    pub fn new(size: (usize, usize), tx: Sender<Vec<u8>>, pipe: Option<Sender<String>>, first: Option<(String, bool)>) -> Self {
        let ears = Ears::default();
        let levels = first.into_iter().map(|(code, bash)| Level { code, id: 1, bash, host: None, inside: None }).collect();
        Self {
            blocks: vec![Block::default()], phase: Phase::Boot, levels, title: None, dir: String::new(), branch: String::new(), env: String::new(), home: crate::store::home().to_string_lossy().into(), size,
            win_keys: false, focus: false, last: Instant::now(), since: Instant::now(), happened: vec![], term: term(size, &ears), vt: Processor::new(), ears,
            scan: Scan::default(), tx, pipe, setup: None, sent: String::new(), cur: Some(0), mark: 0, hist: 0, tall: 0, frozen: false, changed: true, shells: 1, bytes: 0,
        }
    }

    pub fn send(&self, b: impl Into<Vec<u8>>) {
        let _ = self.tx.send(b.into());
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn alt(&self) -> bool {
        self.busy() && self.mode().contains(TermMode::ALT_SCREEN)
    }

    /// Keys go to a program, not to the input box.
    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Running | Phase::Plain)
    }

    /// Folder as shown to the user.
    pub fn short(&self, dir: &str) -> String {
        match dir.strip_prefix(&self.home) {
            Some(r) if self.home.len() > 1 && (r.is_empty() || r.starts_with(['/', '\\'])) => format!("~{r}"),
            _ => dir.into(),
        }
    }

    /// Something visible has arrived.
    pub fn spoke(&mut self) -> bool {
        self.refresh();
        self.blocks.last().is_some_and(|b| (0..b.count()).any(|i| !b.line(i).unwrap().blank()))
    }

    /// Puts the blocks of an earlier session in front.
    pub fn adopt(&mut self, mut old: Vec<Block>) {
        let n = old.len();
        old.iter_mut().for_each(|b| b.shell = u32::MAX);
        self.blocks.splice(0..0, old);
        self.cur = self.cur.map(|i| i + n);
        self.levels.iter_mut().for_each(|l| l.inside = l.inside.map(|i| i + n));
        self.bytes = self.blocks.iter().map(|b| b.bytes()).sum();
    }

    pub fn setting_up(&self) -> bool {
        self.setup.is_some()
    }

    pub fn wants_focus(&self) -> bool {
        self.focus || self.mode().contains(TermMode::FOCUS_IN_OUT)
    }

    pub fn host(&self) -> Option<&String> {
        self.levels.last().and_then(|l| l.host.as_ref())
    }

    pub fn shell_id(&self) -> u32 {
        self.levels.last().map_or(0, |l| l.id)
    }

    pub fn bash(&self) -> bool {
        self.levels.last().is_some_and(|l| l.bash)
    }

    // ---- output ----

    pub fn feed(&mut self, data: &[u8]) {
        self.last = Instant::now();
        let mut scan = take(&mut self.scan);
        scan.feed(data, |f| self.found(f));
        self.scan = scan;
    }

    fn found(&mut self, f: Found) {
        match f {
            Found::Text(t) => match &mut self.setup {
                Some(s) => s.held.extend_from_slice(t),
                None => self.text(t),
            },
            Found::Mark(m) => self.marker(m),
            Found::Note(n) => self.happened.push(Happened::Note(n.into())),
            Found::Progress(s, p) => self.happened.push(Happened::Progress(s, p)),
            Found::Keys(on) => self.win_keys = on,
            Found::Focus(on) => self.focus |= on && self.phase == Phase::Boot,
            Found::Wipe => {
                if let Some(i) = self.cur {
                    self.blocks[i].wipe();
                }
                self.mark = self.mark.max(0);
                self.hist = self.term.grid().history_size() as i32;
                self.tall = 0;
            }
        }
    }

    fn text(&mut self, t: &[u8]) {
        let before = !self.mode().contains(TermMode::ALT_SCREEN);
        self.vt.advance(&mut self.term, t);
        self.after(before);
    }

    fn after(&mut self, was_main: bool) {
        self.changed = true;
        if !self.mode().contains(TermMode::ALT_SCREEN) {
            let h = self.term.grid().history_size() as i32;
            if was_main {
                self.mark = self.mark.saturating_sub((h - self.hist).max(0));
            }
            self.hist = h;
            self.drain();
            self.tall = self.tall.max(self.used());
        }
        for e in take(&mut *self.ears.0.lock().unwrap()) {
            match e {
                Event::PtyWrite(s) => self.send(s),
                Event::Title(t) => self.title = Some(t),
                Event::ResetTitle => self.title = None,
                Event::Bell => self.happened.push(Happened::Bell),
                Event::ClipboardStore(_, s) => self.happened.push(Happened::Copy(s)),
                Event::ColorRequest(i, f) => {
                    // Programs ask for these to fit a dark or a light window.
                    let t = crate::theme::c();
                    let v = match i { 0..=255 => palette(i as u8), 256 => t.text, 258 => t.accent, _ => t.back };
                    self.send(f(Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 }));
                }
                Event::TextAreaSizeRequest(f) => self.send(f(WindowSize { num_lines: self.size.1 as u16, num_cols: self.size.0 as u16, cell_width: 8, cell_height: 18 })),
                _ => {}
            }
        }
    }

    /// A program that draws whole pictures at once forgot to end one. Returns when to look again.
    pub fn stuck(&mut self) -> Option<Instant> {
        let t = self.vt.sync_timeout().sync_timeout()?;
        if t > Instant::now() {
            return Some(t);
        }
        let before = !self.mode().contains(TermMode::ALT_SCREEN);
        self.vt.stop_sync(&mut self.term);
        self.after(before);
        None
    }

    fn row(&self, r: i32) -> &vt::grid::Row<Cell> {
        &self.term.grid()[Row(r)]
    }

    fn wrapped(&self, r: i32) -> bool {
        self.row(r)[Column(self.size.0 - 1)].flags.contains(Flags::WRAPLINE)
    }

    /// Grid rows as lines. Rows that belong to one long line are joined again.
    fn read(&self, from: i32, to: i32) -> Vec<Line> {
        let mut out: Vec<Line> = vec![];
        let (mut open, mut joined) = (false, 0);
        for r in from..to {
            let row = self.row(r);
            let wraps = row[Column(self.size.0 - 1)].flags.contains(Flags::WRAPLINE);
            // Without this check a line would take fewer rows here than on the grid.
            if !(open && !row.is_clear() && out.last().unwrap().rows(self.size.0) == joined) {
                if let Some(l) = out.last_mut() {
                    l.trim();
                }
                out.push(Line::default());
                joined = 0;
            }
            joined += 1;
            let l = out.last_mut().unwrap();
            for c in 0..self.size.0 {
                let cell = &row[Column(c)];
                if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                let (st, at) = (style(cell), l.text.len() as u32);
                l.push(if cell.c < ' ' { ' ' } else { cell.c }, st);
                for z in cell.zerowidth().into_iter().flatten() {
                    l.push(*z, st);
                }
                if let Some(h) = cell.hyperlink() {
                    let end = l.text.len() as u32;
                    match l.links.last_mut() {
                        Some(k) if k.1 == at && *k.2 == *h.uri() => k.1 = end,
                        _ => l.links.push((at, end, h.uri().into())),
                    }
                }
            }
            open = wraps;
        }
        if let Some(l) = out.last_mut() {
            l.trim();
        }
        out
    }

    /// Moves lines that have left the screen from the grid into their block.
    fn drain(&mut self) {
        if self.hist == 0 {
            return;
        }
        // A long line stays until all of it has left.
        let mut keep = 0;
        while keep < self.hist && self.wrapped(-(keep + 1)) {
            keep += 1;
        }
        if keep > SCROLL as i32 / 4 {
            keep = 0;
        }
        let from = self.mark.max(-self.hist);
        if let Some(i) = self.cur
            && from < -keep
        {
            for l in self.read(from, -keep) {
                self.bytes += 120 + l.text.len() + l.runs.len() * 16;
                self.blocks[i].push(l);
            }
            self.limit();
        }
        let g = self.term.grid_mut();
        g.update_history(keep as usize);
        g.update_history(SCROLL);
        self.hist = keep;
        self.mark = self.mark.max(-keep);
    }

    /// Keeps a tab below about 200 MB. The oldest output goes first.
    fn limit(&mut self) {
        const MOST: usize = 200 << 20;
        if self.bytes < MOST {
            return;
        }
        for b in self.blocks.iter_mut() {
            self.bytes = self.bytes.saturating_sub(b.bytes());
            b.wipe();
            b.cut = true;
            if self.bytes < MOST / 2 {
                break;
            }
        }
    }

    /// One past the last row in use.
    fn used(&self) -> i32 {
        let g = self.term.grid();
        let last = (0..self.size.1 as i32).rev().find(|r| !self.row(*r).is_clear()).map_or(0, |r| r + 1);
        if self.busy() { last.max(g.cursor.point.line.0 + 1) } else { last }
    }

    fn live(&self) -> Vec<Line> {
        if self.alt() {
            return self.read(0, self.size.1 as i32);
        }
        let to = self.used().max(if self.busy() { self.tall } else { 0 });
        self.read(self.mark.min(to), to)
    }

    /// Brings the visible part of the current block up to date. Call before drawing.
    pub fn refresh(&mut self) {
        if take(&mut self.changed)
            && !self.frozen
            && let Some(i) = self.cur
        {
            self.blocks[i].live = self.live();
        }
    }

    /// Cursor of the running program: row within the live lines, column, shape.
    pub fn cursor(&self) -> Option<(usize, usize, CursorShape)> {
        let p = self.term.grid().cursor.point;
        let top = if self.alt() { 0 } else { self.mark };
        (self.busy() && self.mode().contains(TermMode::SHOW_CURSOR) && p.line.0 >= top).then(|| ((p.line.0 - top) as usize, p.column.0, self.term.cursor_style().shape))
    }

    /// Row on the program's own screen for a row within the live lines.
    pub fn grid_row(&self, live: i32) -> i32 {
        live + if self.alt() { 0 } else { self.mark }
    }

    /// Text on the cursor's row, up to the cursor.
    fn prompt(&self) -> String {
        let p = self.term.grid().cursor.point;
        (0..p.column.0).map(|c| self.row(p.line.0)[Column(c)].c).collect()
    }

    /// The shell on the other side seems to wait at its own prompt.
    pub fn at_prompt(&self) -> bool {
        if self.setup.is_some() || self.last.elapsed() < Duration::from_millis(200) || self.mode().contains(TermMode::ALT_SCREEN) {
            return false;
        }
        let t = self.prompt();
        t.ends_with(' ') && t.trim_end().ends_with(['$', '#', '%', '>', '❯', '»', 'λ', '➜'])
    }

    // ---- markers ----

    fn marker(&mut self, m: &str) {
        let mut p = m.splitn(3, ';');
        let (kind, code, rest) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
        if self.setup.as_ref().is_some_and(|s| s.code == code) {
            if kind == "X" {
                return self.give_up("This shell is not Bash 4.4 or newer, so it stays an ordinary terminal.");
            }
            self.join();
        }
        let Some(at) = self.levels.iter().position(|l| l.code == code) else { return };
        if let Some(s) = self.setup.take() {
            // The server was gone before it could answer.
            self.text(&s.held);
        }
        while self.levels.len() > at + 1 {
            self.leave();
        }
        let text = || String::from_utf8_lossy(&un64(rest)).into_owned();
        match kind {
            "P" => {
                let t = text();
                let mut v = t.split('\n').map(|s| s.trim_end_matches('\r').to_string());
                (self.dir, self.branch, self.env) = (v.next().unwrap_or_default(), v.next().unwrap_or_default(), v.next().unwrap_or_default());
                if self.bash() {
                    self.home = v.next().unwrap_or_default();
                } else {
                    self.branch = branch(&self.dir).1;
                }
            }
            "B" => self.ready(),
            "C" => self.begin(),
            "D" => {
                if self.phase == Phase::Sent && self.bash() && !self.sent.is_empty() {
                    self.refused();
                }
                if rest == "P" && self.phase == Phase::Running {
                    // The last row is a prompt that is not Swishell's.
                    self.text(b"\r\x1b[K");
                }
                self.finish(if rest == "F" { Some(FAILED) } else { rest.parse().ok() });
                self.phase = Phase::Ended;
            }
            "I" if self.phase == Phase::Sent => {
                self.happened.push(Happened::Unfinished(take(&mut self.sent)));
                if self.bash() {
                    self.send("\x03");
                }
            }
            "K" => self.happened.push(Happened::Typed(clean(&text()))),
            "T" | "G" | "H" => self.happened.push(Happened::Answer(kind.chars().next().unwrap(), text())),
            _ => {}
        }
    }

    fn ready(&mut self) {
        // Bash prints its prompt again while text is pasted, so only the first marker after a command counts.
        if matches!(self.phase, Phase::Ready | Phase::Plain) || self.phase == Phase::Sent && self.bash() && !self.sent.is_empty() {
            return;
        }
        self.finish(None);
        self.close_loose();
        self.phase = Phase::Ready;
        self.title = None;
        self.loose();
        self.happened.push(Happened::Ready);
    }

    /// Opens a block for output that belongs to no command. It stays hidden while it is empty.
    fn loose(&mut self) {
        self.mark = self.term.grid().cursor.point.line.0;
        self.blocks.push(Block { host: self.host().cloned(), ..Default::default() });
        self.cur = Some(self.blocks.len() - 1);
        self.changed = true;
    }

    fn close_loose(&mut self) {
        if let Some(i) = self.cur.take_if(|i| self.blocks[*i].cmd.is_empty()) {
            self.cur = Some(i);
            self.settle();
            if (0..self.blocks[i].count()).all(|n| self.blocks[i].line(n).unwrap().blank()) {
                self.blocks.remove(i);
            }
        }
    }

    /// Turns the live part of the current block into finished lines.
    fn settle(&mut self) {
        let Some(i) = self.cur.take() else { return };
        self.changed = false;
        let live = self.live();
        let b = &mut self.blocks[i];
        b.live.clear();
        for l in live {
            self.bytes += 120 + l.text.len() + l.runs.len() * 16;
            b.push(l);
        }
        b.trim();
        self.limit();
    }

    /// Bash found a mistake in the command and did not start it. Its message follows the typed command.
    fn refused(&mut self) {
        let typed = self.sent.split('\n').count();
        let said = self.read(self.mark, self.used().max(self.mark)).into_iter().skip(typed);
        self.open_block();
        let i = self.blocks.len() - 1;
        said.for_each(|l| self.blocks[i].push(l));
        self.blocks[i].trim();
        self.cur = Some(i);
    }

    fn begin(&mut self) {
        self.close_loose();
        self.open_block();
        self.cur = Some(self.blocks.len() - 1);
        // The shell has just cleared its screen, so both sides start at the top left.
        self.term = term(self.size, &self.ears);
        (self.mark, self.hist, self.tall, self.changed, self.title) = (0, 0, 0, true, None);
        self.phase = Phase::Running;
        self.since = Instant::now();
    }

    fn open_block(&mut self) {
        let l = self.levels.last();
        let b = Block { host: self.host().cloned(), dir: self.dir.clone(), branch: self.branch.clone(), env: self.env.clone(), shell: l.map_or(0, |l| l.id), start: Some(Instant::now()), ..Block::command(&take(&mut self.sent)) };
        self.blocks.push(b);
    }

    fn finish(&mut self, code: Option<i32>) {
        let Some(i) = self.cur.filter(|i| !self.blocks[*i].cmd.is_empty()) else { return };
        if self.blocks[i].took.is_none() {
            // Text of a block that a server session grew out of is already complete.
            if self.phase == Phase::Running && !self.frozen {
                self.settle();
            }
            let b = &mut self.blocks[i];
            b.took = b.start.map(|s| s.elapsed());
            b.code = code;
            self.happened.push(Happened::Ended(i));
        }
        self.cur = None;
        self.title = None;
        self.frozen = false;
    }

    // ---- shells inside shells ----

    /// Types the line that turns on blocks in the Bash that waits at its prompt.
    pub fn set_up(&mut self, host: Option<String>) {
        if self.setup.is_some() {
            return;
        }
        let code = random();
        let here = self.term.grid().cursor.point.line.0;
        let mut kept = self.read(self.mark.min(here), here);
        while kept.last().is_some_and(|l| l.blank()) {
            kept.pop();
        }
        self.setup = Some(Setup { code: code.clone(), since: Instant::now(), held: vec![], host, kept });
        self.send(format!(" [ -n \"$BASH_VERSION\" ] && FT_I={code} && eval \"$(echo {}|base64 -d|gzip -d)\" || printf '\\033]133;X;{code}\\007'\r", include_str!(concat!(env!("OUT_DIR"), "/init.sh.b64"))));
    }

    /// Blocks are on: the new shell takes over.
    fn join(&mut self) {
        let Some(s) = self.setup.take() else { return };
        let inside = if let Some(i) = self.cur.take() {
            let b = &mut self.blocks[i];
            b.live.clear();
            s.kept.into_iter().for_each(|l| b.push(l));
            let running = !b.cmd.is_empty();
            if !running && b.lines.is_empty() {
                self.blocks.remove(i);
            }
            running.then_some(i)
        } else {
            None
        };
        // The old prompt is still on this row.
        self.text(b"\r\x1b[K");
        self.shells += 1;
        self.levels.push(Level { code: s.code, id: self.shells, bash: true, host: s.host, inside });
        self.phase = Phase::Ended;
        self.happened.push(Happened::Joined);
    }

    fn give_up(&mut self, why: &'static str) {
        let Some(s) = self.setup.take() else { return };
        self.text(&s.held);
        self.happened.push(Happened::Unsuitable(why));
        if self.phase == Phase::Boot {
            self.plain();
        }
    }

    /// Call while a shell is being set up. Stops waiting after 8 s.
    pub fn check_setup(&mut self) {
        if self.setup.as_ref().is_some_and(|s| s.since.elapsed() > Duration::from_secs(8)) {
            self.give_up("The server did not answer in time, so this stays an ordinary terminal.");
        }
    }

    /// The innermost shell has ended without a word. The one around it goes on.
    fn leave(&mut self) {
        self.finish(None);
        self.close_loose();
        let l = self.levels.pop().unwrap();
        self.cur = l.inside;
        self.frozen = true;
        self.phase = Phase::Running;
        self.happened.push(Happened::Left);
    }

    pub fn plain(&mut self) {
        self.phase = Phase::Plain;
        self.changed = true;
    }

    /// The program of the tab has ended: close what is still open.
    pub fn end(&mut self) {
        if let Some(s) = self.setup.take() {
            self.text(&s.held);
        }
        self.finish(None);
        self.close_loose();
        self.phase = Phase::Ended;
    }

    // ---- input ----

    /// Hands a command to the shell. False: the shell is not ready.
    pub fn run(&mut self, cmd: &str) -> bool {
        if self.phase != Phase::Ready || self.levels.is_empty() {
            return false;
        }
        self.close_loose();
        self.cur = None;
        self.phase = Phase::Sent;
        self.sent = clean(cmd);
        if self.bash() {
            self.send(format!("\x1b[200~{}\x1b[201~\r", self.sent));
        } else if let Some(p) = &self.pipe {
            let _ = p.send(format!("R;{}\n", b64(self.sent.as_bytes())));
        }
        true
    }

    /// Asks the waiting shell something: T = completion, G = live values, H = history, K = text already typed.
    pub fn ask(&self, kind: char, text: &str, cursor: usize) -> bool {
        if self.phase != Phase::Ready {
            return false;
        }
        if self.bash() {
            self.send(format!("\x18\x06{kind}{}\x04", text.replace('\x04', "")));
        } else if let Some(p) = &self.pipe {
            let _ = p.send(format!("{kind}{cursor};{}\n", b64(text.as_bytes())));
        }
        true
    }

    pub fn paste(&self, text: &str) {
        let t = clean(text).replace('\n', "\r");
        self.send(if self.mode().contains(TermMode::BRACKETED_PASTE) { format!("\x1b[200~{t}\x1b[201~") } else { t });
    }

    pub fn resize(&mut self, size: (usize, usize)) {
        if size != self.size {
            self.size = size;
            self.term.resize(Size(size.0, size.1));
            self.hist = self.term.grid().history_size() as i32;
            self.mark = self.mark.clamp(-self.hist, size.1 as i32 - 1);
            self.tall = 0;
            self.changed = true;
        }
    }

    /// Removes all finished blocks.
    pub fn clear(&mut self) {
        let keep = self.cur.map_or(self.blocks.len(), |i| i);
        // A server session lives inside its `ssh` block, which goes as well.
        for l in &mut self.levels {
            l.inside = None;
        }
        self.blocks.drain(..keep);
        self.cur = self.cur.map(|_| 0);
        self.bytes = self.blocks.iter().map(|b| b.bytes()).sum();
        if self.phase == Phase::Ready {
            self.mark = self.term.grid().cursor.point.line.0;
            self.blocks[0].live.clear();
            self.changed = true;
        }
    }

    #[cfg(feature = "drive")]
    pub fn debug(&self) -> String {
        let mut s = format!("phase {:?} setup {} dir {:?} branch {:?} env {:?} levels {} title {:?}\n", self.phase, self.setup.is_some(), self.dir, self.branch, self.env, self.levels.len(), self.title);
        for b in &self.blocks {
            s += &format!("[{}{}] {:?} code {:?} done {} lines {}+{}\n", b.host.as_deref().unwrap_or(""), b.dir, b.text, b.code, b.took.is_some(), b.lines.len(), b.live.len());
            for i in 0..b.count().min(400) {
                s += &format!("  |{}\n", b.line(i).unwrap().text);
            }
        }
        s
    }
}

/// Folder of the git repository around `dir` and its branch, read from `.git/HEAD` without starting git.
pub fn branch(dir: &str) -> (String, String) {
    for d in Path::new(dir).ancestors().filter(|d| d.is_absolute()) {
        let mut git = d.join(".git");
        // A linked worktree has a file that names the real folder.
        if let Ok(t) = std::fs::read_to_string(&git)
            && let Some(p) = t.trim().strip_prefix("gitdir: ")
        {
            git = d.join(p);
        }
        if let Ok(h) = std::fs::read_to_string(git.join("HEAD")) {
            let h = h.trim();
            return (d.to_string_lossy().into(), h.strip_prefix("ref: refs/heads/").map_or_else(|| h.chars().take(7).collect(), |b| b.into()));
        }
    }
    Default::default()
}

// ---- the program behind a tab ----

type Create = unsafe extern "system" fn(COORD, HANDLE, HANDLE, u32, *mut HPCON) -> HRESULT;
type Resize = unsafe extern "system" fn(HPCON, COORD) -> HRESULT;
type Close = unsafe extern "system" fn(HPCON);

#[derive(Clone, Copy)]
struct Link {
    create: Create,
    resize: Resize,
    close: Close,
    /// Microsoft's newer console link is there. Without it, markers come out of order.
    ordered: bool,
}

/// Loads the console link next to Swishell, or the one built into Windows.
fn link(dir: &Path) -> Result<Link> {
    unsafe {
        let own = LoadLibraryExW(&HSTRING::from(dir.join("conpty.dll").as_path()), None, LOAD_WITH_ALTERED_SEARCH_PATH);
        let (m, pre) = match own {
            Ok(m) if dir.join("OpenConsole.exe").exists() => (m, "Conpty"),
            _ => (GetModuleHandleW(w!("kernel32.dll"))?, ""),
        };
        let f = |n: &str| GetProcAddress(m, PCSTR(format!("{pre}{n}\0").as_ptr())).ok_or(Error::from(ERROR_PROC_NOT_FOUND));
        Ok(Link { create: std::mem::transmute(f("CreatePseudoConsole")?), resize: std::mem::transmute(f("ResizePseudoConsole")?), close: std::mem::transmute(f("ClosePseudoConsole")?), ordered: !pre.is_empty() })
    }
}

/// How to start the program of a tab.
pub struct Start {
    pub line: String,
    pub dir: String,
    pub env: Vec<(String, String)>,
    /// Swishell's side of the shell. PowerShell runs it as its first command and then reads commands from a pipe.
    /// Bash gets it as its first prompt command.
    pub script: Option<&'static str>,
    pub bash: bool,
    pub size: (usize, usize),
}

pub struct Session {
    pub sc: Arc<Mutex<Screen>>,
    want: Arc<AtomicU32>,
    pub dirty: Arc<AtomicBool>,
    pc: HPCON,
    link: Link,
    pub pid: u32,
    pub ordered: bool,
}

unsafe impl Send for Session {}

impl Drop for Session {
    fn drop(&mut self) {
        let (pc, close) = (self.pc.0, self.link.close);
        // Waits until the programs in the tab have ended.
        thread::spawn(move || unsafe { close(HPCON(pc)) });
    }
}

#[derive(Clone, Copy)]
struct Handle(HANDLE);
unsafe impl Send for Handle {}
impl Handle {
    fn get(self) -> HANDLE {
        self.0
    }
}

pub fn write_all(h: HANDLE, mut b: &[u8]) -> Result<()> {
    while !b.is_empty() {
        let mut n = 0;
        unsafe { WriteFile(h, Some(b), Some(&mut n), None)? };
        b = &b[n as usize..];
    }
    Ok(())
}

/// Named pipe that only this Windows user can open, once, from this PC.
pub fn private_pipe(name: &str, mode: FILE_FLAGS_AND_ATTRIBUTES) -> Result<HANDLE> {
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;OW)"), SDDL_REVISION_1, &mut sd, None)?;
        let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        let h = CreateNamedPipeW(&HSTRING::from(format!("\\\\.\\pipe\\{name}")), mode | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 65536, 65536, 0, Some(&sa));
        let e = Error::from_thread();
        LocalFree(Some(HLOCAL(sd.0)));
        if h.is_invalid() { Err(e) } else { Ok(h) }
    }
}

/// Puts `"` around an argument the way Windows programs take it apart again.
pub fn quote(s: &str) -> String {
    let (mut o, mut slashes) = (String::from("\""), 0);
    for c in s.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => { o.push_str(&"\\".repeat(slashes * 2 + 1)); slashes = 0 }
            _ => { o.push_str(&"\\".repeat(slashes)); slashes = 0 }
        }
        if c != '\\' {
            o.push(c);
        }
    }
    o + &"\\".repeat(slashes * 2) + "\""
}

/// Environment for a new program: Swishell's own with some values replaced. An empty value removes the entry.
pub fn environment(change: &[(String, String)]) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let has = |k: &str| change.iter().any(|(n, _)| n.eq_ignore_ascii_case(k));
    let mut b: Vec<u16> = vec![];
    for (k, v) in std::env::vars_os().filter(|(k, _)| !has(&k.to_string_lossy())) {
        b.extend(k.encode_wide().chain([b'=' as u16]).chain(v.encode_wide()).chain([0]));
    }
    for (k, v) in change.iter().filter(|(_, v)| !v.is_empty()) {
        b.extend(format!("{k}={v}\0").encode_utf16());
    }
    b.push(0);
    b
}

impl Session {
    /// Starts the program. `wake` is called from other threads when there is something new.
    pub fn new(s: Start, here: &Path, wake: impl Fn() + Send + Sync + 'static) -> Result<Session> {
        unsafe {
            let link = link(here)?;
            let (mut in_r, mut in_w, mut out_r, mut out_w) = Default::default();
            CreatePipe(&mut in_r, &mut in_w, None, 0)?;
            // Room for the console to go on while Swishell works on the last piece.
            CreatePipe(&mut out_r, &mut out_w, None, 1 << 20)?;
            let at = COORD { X: s.size.0 as i16, Y: s.size.1 as i16 };
            let mut pc = HPCON::default();
            (link.create)(at, in_r, out_w, 0, &mut pc).ok()?;
            let _ = (CloseHandle(in_r), CloseHandle(out_w));

            let (mut env, mut line, mut first, mut pipe) = (s.env, s.line, None, None);
            if let Some(script) = s.script.filter(|_| link.ordered) {
                let (code, name) = (random(), format!("swishell-{}", random()));
                env.push(("FT_I".into(), code.clone()));
                if s.bash {
                    // `:` stays in place of the own part if a profile has added something to the prompt command.
                    let own = "eval \"$FT_B\"";
                    env.push(("FT_B".into(), format!("PROMPT_COMMAND=${{PROMPT_COMMAND//'{own}'/:}};unset FT_B;export -n PROMPT_COMMAND\n{script}__ft_end")));
                    env.push(("PROMPT_COMMAND".into(), own.into()));
                } else {
                    env.push(("FT_PIPE".into(), name.clone()));
                    pipe = Some(private_pipe(&name, PIPE_ACCESS_OUTBOUND)?);
                    line = format!("{line} -Command {}", quote(script));
                }
                first = Some((code, s.bash));
            }
            for (k, v) in [("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", "Swishell"), ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"))] {
                env.push((k.into(), v.into()));
            }

            let mut n = 0;
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut n);
            let mut room = vec![0usize; n.div_ceil(size_of::<usize>())];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(list), 1, None, &mut n)?;
            UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, Some(pc.0 as *const c_void), size_of::<HPCON>(), None, None)?;
            let mut si = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
            si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // Without this, the program would write to Swishell's own handles if Swishell was started from a console.
            si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            let mut pi = PROCESS_INFORMATION::default();
            let mut text: Vec<u16> = line.encode_utf16().chain([0]).collect();
            let block = environment(&env);
            let dir = HSTRING::from(s.dir.as_str());
            let made = CreateProcessW(None, Some(PWSTR(text.as_mut_ptr())), None, None, false, EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT, Some(block.as_ptr().cast()), if Path::new(&s.dir).is_dir() { PCWSTR(dir.as_ptr()) } else { PCWSTR::null() }, &si.StartupInfo, &mut pi);
            DeleteProcThreadAttributeList(list);
            if let Err(e) = made {
                (link.close)(pc);
                return Err(e);
            }
            let _ = CloseHandle(pi.hThread);

            let (tx, rx): (Sender<Vec<u8>>, Receiver<Vec<u8>>) = channel();
            let to = Handle(in_w);
            thread::spawn(move || {
                let h = to.get();
                for b in rx {
                    if write_all(h, &b).is_err() {
                        break;
                    }
                }
                let _ = CloseHandle(h);
            });
            let commands = pipe.map(|p| {
                let (tx, rx) = channel::<String>();
                let (p, pid) = (Handle(p), pi.dwProcessId);
                thread::spawn(move || {
                    let h = p.get();
                    let mut who = 0;
                    if (ConnectNamedPipe(h, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED) && GetNamedPipeClientProcessId(h, &mut who).is_ok() && who == pid {
                        for l in rx {
                            if write_all(h, l.as_bytes()).is_err() {
                                break;
                            }
                        }
                    }
                    let _ = CloseHandle(h);
                });
                tx
            });

            let mut sc = Screen::new(s.size, tx, commands, first);
            sc.dir = s.dir;
            if !link.ordered {
                sc.plain();
            }
            let (sc, want, dirty, wake) = (Arc::new(Mutex::new(sc)), Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(wake));
            {
                let (sc, want, dirty, wake, from) = (sc.clone(), want.clone(), dirty.clone(), wake.clone(), Handle(out_r));
                thread::spawn(move || {
                    let h = from.get();
                    let mut buf = vec![0; 65536];
                    loop {
                        let mut n = 0;
                        if ReadFile(h, Some(&mut buf), Some(&mut n), None).is_err() || n == 0 {
                            break;
                        }
                        for part in buf[..n as usize].chunks(16384) {
                            // The window goes first, or a flood of output would freeze it.
                            while want.load(SeqCst) > 0 {
                                thread::yield_now();
                            }
                            sc.lock().unwrap().feed(part);
                        }
                        if !dirty.swap(true, SeqCst) {
                            wake();
                        }
                    }
                    let _ = CloseHandle(h);
                });
            }
            {
                let (sc, dirty, wake, p) = (sc.clone(), dirty.clone(), wake.clone(), Handle(pi.hProcess));
                thread::spawn(move || {
                    let h = p.get();
                    let mut code = 0;
                    WaitForSingleObject(h, INFINITE);
                    let _ = GetExitCodeProcess(h, &mut code);
                    let _ = CloseHandle(h);
                    // Its last words may still be on their way.
                    thread::sleep(Duration::from_millis(60));
                    sc.lock().unwrap().happened.push(Happened::Exit(code));
                    dirty.store(true, SeqCst);
                    wake();
                });
            }
            Ok(Session { sc, want, dirty, pc, link, pid: pi.dwProcessId, ordered: link.ordered })
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, Screen> {
        self.want.fetch_add(1, SeqCst);
        let g = self.sc.lock().unwrap_or_else(|e| e.into_inner());
        self.want.fetch_sub(1, SeqCst);
        g
    }

    pub fn resize(&self, size: (usize, usize)) {
        let mut s = self.lock();
        if s.size != size {
            s.resize(size);
            let _ = unsafe { (self.link.resize)(self.pc, COORD { X: size.0 as i16, Y: size.1 as i16 }) };
        }
    }
}
