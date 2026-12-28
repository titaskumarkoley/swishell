//! Blocks: a command with its output, stored as text that wraps to any width.

use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthChar;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDER: u8 = 4;
pub const STRIKE: u8 = 8;
pub const DIM: u8 = 16;
pub const INVERSE: u8 = 32;
pub const HIDDEN: u8 = 64;

/// Longest output kept for one block. The oldest lines go first.
pub static MAX_LINES: AtomicUsize = AtomicUsize::new(100_000);

/// A colour as the program gave it. It becomes RGB only when drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Col(u32);

impl Col {
    pub const STD: Col = Col(0);
    /// Text that stands out, such as a command.
    pub const STRONG: Col = Col(3 << 24);
    pub fn pal(i: u8) -> Self {
        Col(1 << 24 | i as u32)
    }
    pub fn rgb(v: u32) -> Self {
        Col(2 << 24 | v)
    }
    pub fn real(self, std: u32) -> u32 {
        match (self.0 >> 24, self.0 & 0xffffff) {
            (0, _) => std,
            (1, i) => palette(i as u8),
            (3, _) => crate::theme::c().white,
            (_, v) => v,
        }
    }
}

/// Colours 0 to 15 come from the theme, the rest is the usual cube and grey ramp.
pub fn palette(i: u8) -> u32 {
    match i {
        0..=15 => crate::theme::c().ansi[i as usize],
        16..=231 => {
            let v = |n: u32| if n == 0 { 0 } else { 55 + n * 40 };
            let i = i as u32 - 16;
            v(i / 36) << 16 | v(i / 6 % 6) << 8 | v(i % 6)
        }
        _ => (8 + (i as u32 - 232) * 10) * 0x010101,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Style {
    pub fg: Col,
    pub bg: Col,
    pub on: u8,
}

pub fn width(c: char) -> usize {
    c.width().unwrap_or(0)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub text: String,
    /// Where each run of equal style ends, in bytes.
    pub runs: Vec<(u32, Style)>,
    pub links: Vec<(u32, u32, Arc<str>)>,
    cols: u32,
    wide: bool,
}

impl Line {
    pub fn new(text: &str, st: Style) -> Self {
        let mut l = Line::default();
        text.chars().for_each(|c| l.push(c, st));
        l
    }

    pub fn push(&mut self, c: char, st: Style) {
        let w = width(c);
        self.text.push(c);
        self.cols += w as u32;
        self.wide |= w > 1;
        let end = self.text.len() as u32;
        match self.runs.last_mut() {
            Some(r) if r.1 == st => r.0 = end,
            _ => self.runs.push((end, st)),
        }
    }

    /// Drops blanks at the end that have no colour of their own.
    pub fn trim(&mut self) {
        while let Some((_, st)) = self.runs.last() {
            if st.bg != Col::STD || st.on & (INVERSE | UNDER | STRIKE) != 0 {
                break;
            }
            let start = self.runs.len().checked_sub(2).map_or(0, |i| self.runs[i].0 as usize);
            let keep = start + self.text[start..].trim_end_matches(' ').len();
            self.cols -= (self.text.len() - keep) as u32;
            self.text.truncate(keep);
            if keep > start {
                self.runs.last_mut().unwrap().0 = keep as u32;
                break;
            }
            self.runs.pop();
        }
    }

    pub fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn rows(&self, cols: usize) -> usize {
        if self.wide { self.breaks(cols).count() + 1 } else { (self.cols as usize).div_ceil(cols.max(1)).max(1) }
    }

    /// Byte positions where a new row begins.
    fn breaks(&self, cols: usize) -> impl Iterator<Item = usize> + '_ {
        let mut at = 0;
        self.text.char_indices().filter_map(move |(i, c)| {
            let w = width(c);
            at += w;
            (at > cols && w > 0).then(|| { at = w; i })
        })
    }

    /// Bytes shown in row `n`.
    pub fn row(&self, cols: usize, n: usize) -> Range<usize> {
        let cols = cols.max(1);
        if self.text.len() == self.cols as usize {
            let len = self.text.len();
            return (n * cols).min(len)..((n + 1) * cols).min(len);
        }
        let mut b = self.breaks(cols);
        let start = if n == 0 { 0 } else { b.nth(n - 1).unwrap_or(self.text.len()) };
        start..b.next().unwrap_or(self.text.len())
    }


    /// Byte under column `col` of a row. `half` rounds to the nearer edge, as a selection does.
    pub fn at(&self, row: Range<usize>, col: f32, half: bool) -> usize {
        let mut x = 0.0;
        for (i, c) in self.text[row.clone()].char_indices() {
            let w = width(c) as f32;
            if w > 0.0 && col < x + if half { w / 2.0 } else { w } {
                return row.start + i;
            }
            x += w;
        }
        row.end
    }

    /// Link under a byte: one that the program marked, or a web address in the text.
    pub fn link(&self, byte: usize) -> Option<(Range<usize>, String)> {
        if let Some((a, b, u)) = self.links.iter().find(|(a, b, _)| (*a as usize..*b as usize).contains(&byte)) {
            return Some((*a as usize..*b as usize, u.to_string()));
        }
        let end = |c: char| c.is_whitespace() || "\"'<>`|│".contains(c);
        let start = self.text.get(..byte)?.rfind(end).map_or(0, |i| i + self.text[i..].chars().next().unwrap().len_utf8());
        let word = &self.text[start..];
        let word = &word[..word.find(end).unwrap_or(word.len())];
        let from = word.find("https://").or(word.find("http://"))?;
        let mut u = &word[from..];
        // Closing brackets belong to the address only if it also opens them.
        while let Some(c) = u.chars().last().filter(|c| ".,;:!?".contains(*c) || *c == ')' && u.matches(')').count() > u.matches('(').count() || *c == ']' && u.matches(']').count() > u.matches('[').count()) {
            u = &u[..u.len() - c.len_utf8()];
        }
        let r = start + from..start + from + u.len();
        r.contains(&byte).then(|| (r, u.into()))
    }
}

/// A place in the output of a tab. Sorted from top to bottom.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Pos {
    pub block: usize,
    /// False: in the command. True: in its output.
    pub out: bool,
    pub line: usize,
    pub byte: usize,
}

#[derive(Default)]
pub struct Block {
    /// Name of the server, for commands that ran on one.
    pub host: Option<String>,
    pub dir: String,
    pub branch: String,
    pub env: String,
    /// Empty for output that belongs to no command.
    pub cmd: Vec<Line>,
    pub text: String,
    /// Which shell of the tab ran it. "Run again" works only while that shell is there.
    pub shell: u32,
    pub start: Option<Instant>,
    pub took: Option<Duration>,
    pub code: Option<i32>,
    pub lines: Vec<Line>,
    /// The part that the program can still change.
    pub live: Vec<Line>,
    pub cut: bool,
    /// Width, lines counted so far, their rows.
    pub sum: (usize, usize, usize),
}

impl Block {
    pub fn command(text: &str) -> Self {
        let st = Style { fg: Col::STRONG, bg: Col::STD, on: BOLD };
        Block { cmd: text.split('\n').map(|l| Line::new(l.trim_end_matches('\r'), st)).collect(), text: text.into(), ..Default::default() }
    }

    pub fn failed(&self) -> bool {
        self.took.is_some() && self.code.is_some_and(|c| c != 0)
    }

    pub fn push(&mut self, l: Line) {
        let most = MAX_LINES.load(Relaxed);
        if self.lines.len() >= most {
            self.lines.drain(..self.lines.len() - most + most / 10);
            self.cut = true;
            self.sum = Default::default();
        }
        self.lines.push(l);
    }

    pub fn wipe(&mut self) {
        self.lines.clear();
        self.sum = Default::default();
    }

    /// Drops empty lines at the end.
    pub fn trim(&mut self) {
        let keep = self.lines.iter().rposition(|l| !l.blank()).map_or(0, |i| i + 1);
        self.lines.truncate(keep);
        self.sum = Default::default();
    }

    pub fn count(&self) -> usize {
        self.lines.len() + self.live.len()
    }

    pub fn line(&self, i: usize) -> Option<&Line> {
        self.lines.get(i).or_else(|| self.live.get(i - self.lines.len()))
    }

    pub fn get(&self, out: bool, i: usize) -> Option<&Line> {
        if out { self.line(i) } else { self.cmd.get(i) }
    }

    /// Rows of the finished lines, without the live part.
    pub fn done_rows(&mut self, cols: usize) -> usize {
        if self.sum.0 != cols {
            self.sum = (cols, 0, 0);
        }
        self.sum.2 += self.lines[self.sum.1..].iter().map(|l| l.rows(cols)).sum::<usize>();
        self.sum.1 = self.lines.len();
        self.sum.2
    }

    pub fn rows(&mut self, cols: usize) -> usize {
        self.done_rows(cols) + self.live.iter().map(|l| l.rows(cols)).sum::<usize>()
    }

    pub fn cmd_rows(&self, cols: usize) -> usize {
        self.cmd.iter().map(|l| l.rows(cols)).sum()
    }

    /// Calls `f` with line number, row inside that line and running row number, from row `from` until `f` returns false.
    pub fn walk(&self, cols: usize, from: usize, mut f: impl FnMut(usize, usize, usize) -> bool) {
        let mut at = 0;
        for i in 0..self.count() {
            let n = self.line(i).unwrap().rows(cols);
            if at + n > from {
                for k in 0..n {
                    if at + k >= from && !f(i, k, at + k) {
                        return;
                    }
                }
            }
            at += n;
        }
    }

    /// Output as plain text, without empty lines at the end.
    pub fn output(&self) -> String {
        let v: Vec<&str> = (0..self.count()).map(|i| self.line(i).unwrap().text.trim_end()).collect();
        v.join("\n").trim_end().into()
    }

    /// Rough size in memory.
    pub fn bytes(&self) -> usize {
        self.lines.iter().map(|l| 120 + l.text.len() + l.runs.len() * 16).sum()
    }
}

/// Text between two places, `a` before `b`.
pub fn copy(blocks: &[Block], a: Pos, b: Pos) -> String {
    let mut out: Vec<&str> = vec![];
    for (i, bl) in blocks.iter().enumerate().take(b.block + 1).skip(a.block) {
        for part in [false, true] {
            let n = if part { bl.count() } else { bl.cmd.len() };
            for l in 0..n {
                let (lo, hi) = (Pos { block: i, out: part, line: l, byte: 0 }, Pos { block: i, out: part, line: l, byte: usize::MAX });
                if hi < a || lo > b {
                    continue;
                }
                let t = &bl.get(part, l).unwrap().text;
                let from = if lo < a { a.byte.min(t.len()) } else { 0 };
                let to = if hi > b { b.byte.min(t.len()) } else { t.len() };
                out.push(if to < t.len() { &t[from..to.max(from)] } else { t[from..].trim_end() });
            }
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_to_any_width() {
        let l = Line::new("abcdefghij", Style::default());
        assert_eq!((l.rows(4), l.row(4, 0), l.row(4, 2)), (3, 0..4, 8..10));
        assert_eq!((l.rows(10), l.row(10, 0)), (1, 0..10));
        // A wide sign does not fit into the last column and moves down.
        let w = Line::new("abc日本e", Style::default());
        assert_eq!(w.rows(4), 3);
        assert_eq!((&w.text[w.row(4, 0)], &w.text[w.row(4, 1)], &w.text[w.row(4, 2)]), ("abc", "日本", "e"));
        let b = Line::new("│──│x", Style::default());
        assert_eq!((b.rows(4), &b.text[b.row(4, 1)]), (2, "x"));
        assert_eq!(Line::default().rows(5), 1);
        // Combining marks stay with their letter.
        let e = Line::new("e\u{301}e\u{301}", Style::default());
        assert_eq!((e.rows(1), &e.text[e.row(1, 0)]), (2, "e\u{301}"));
    }

    #[test]
    fn trims_only_plain_blanks() {
        let mut l = Line::new("ab  ", Style::default());
        l.trim();
        assert_eq!((l.text.as_str(), l.rows(2)), ("ab", 1));
        let mut l = Line::new("ab", Style::default());
        (0..3).for_each(|_| l.push(' ', Style { bg: Col::pal(4), ..Default::default() }));
        l.push(' ', Style::default());
        l.trim();
        assert_eq!(l.text, "ab   ");
        let mut l = Line::new("   ", Style { fg: Col::pal(1), ..Default::default() });
        l.trim();
        assert!(l.text.is_empty() && l.runs.is_empty());
    }

    #[test]
    fn finds_links() {
        let l = Line::new("see (https://a.example/x_(1)) or http://b.example/y.", Style::default());
        assert_eq!(l.link(10).unwrap().1, "https://a.example/x_(1)");
        assert_eq!(l.link(40).unwrap().1, "http://b.example/y");
        assert!(l.link(1).is_none());
    }

    #[test]
    fn copies_across_blocks() {
        let mut a = Block::command("ls -l");
        a.push(Line::new("one   ", Style::default()));
        a.push(Line::new("two", Style::default()));
        let mut b = Block::command("pwd");
        b.push(Line::new("/home", Style::default()));
        let p = |block, out, line, byte| Pos { block, out, line, byte };
        let v = [a, b];
        assert_eq!(copy(&v, p(0, true, 0, 1), p(1, true, 0, 3)), "ne\ntwo\npwd\n/ho");
        assert_eq!(copy(&v, p(0, false, 0, 3), p(0, false, 0, 5)), "-l");
    }

    #[test]
    fn counts_rows_as_output_grows() {
        let mut b = Block::command("x");
        for i in 0..250 {
            b.push(Line::new(&"y".repeat(i % 7), Style::default()));
            assert_eq!(b.rows(3), b.lines.iter().map(|l| l.rows(3)).sum::<usize>());
        }
        assert_eq!(b.rows(2), b.lines.iter().map(|l| l.rows(2)).sum::<usize>());
        let mut seen = vec![];
        b.walk(3, 5, |l, k, r| { seen.push((l, k, r)); seen.len() < 3 });
        assert_eq!(seen[0].2, 5);
    }
}
