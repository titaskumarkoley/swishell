//! A text field: text, cursor, selection, undo. Used for the input box and for the fields in dialogs.

use crate::block::width;
use std::ops::Range;

#[derive(Default, Clone)]
pub struct Editor {
    pub text: String,
    pub cur: usize,
    /// Other end of the selection. Equal to `cur` when nothing is selected.
    pub from: usize,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    typing: bool,
    goal: Option<usize>,
}

fn class(c: char) -> u8 {
    if c.is_whitespace() { 0 } else if c.is_alphanumeric() || c == '_' || width(c) == 0 { 1 } else { 2 }
}

impl Editor {
    pub fn new(t: &str) -> Self {
        Self { text: t.into(), cur: t.len(), from: t.len(), ..Default::default() }
    }

    pub fn sel(&self) -> Range<usize> {
        self.cur.min(self.from)..self.cur.max(self.from)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.sel()]
    }

    fn save(&mut self, typing: bool) {
        // Letters typed in a row are undone together.
        if !(typing && self.typing) {
            self.undo.push((self.text.clone(), self.cur));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.typing = typing;
        self.redo.clear();
        self.goal = None;
    }

    pub fn insert(&mut self, s: &str) {
        self.save(s.chars().count() == 1 && !s.starts_with([' ', '\n']) && self.sel().is_empty());
        let r = self.sel();
        self.text.replace_range(r.clone(), s);
        self.cur = r.start + s.len();
        self.from = self.cur;
    }

    pub fn replace(&mut self, r: Range<usize>, s: &str) {
        (self.from, self.cur) = (r.start, r.end);
        self.insert(s);
        self.typing = false;
    }

    pub fn set(&mut self, s: &str) {
        self.replace(0..self.text.len(), s);
    }

    pub fn undo(&mut self) {
        if let Some((t, c)) = self.undo.pop() {
            self.redo.push((std::mem::replace(&mut self.text, t), self.cur));
            (self.cur, self.from, self.typing) = (c, c, false);
        }
    }

    pub fn redo(&mut self) {
        if let Some((t, c)) = self.redo.pop() {
            self.undo.push((std::mem::replace(&mut self.text, t), self.cur));
            (self.cur, self.from, self.typing) = (c, c, false);
        }
    }

    pub fn prev(&self, i: usize) -> usize {
        // Marks without a width belong to the letter before them.
        self.text[..i].char_indices().rev().find(|(_, c)| width(*c) > 0 || c.is_control()).map_or(0, |(k, _)| k)
    }

    pub fn next(&self, i: usize) -> usize {
        let mut it = self.text[i..].char_indices().skip(1);
        it.find(|(_, c)| width(*c) > 0 || c.is_control()).map_or(self.text.len(), |(k, _)| i + k)
    }

    pub fn prev_word(&self, i: usize) -> usize {
        let t = self.text[..i].trim_end_matches(|c| class(c) == 0);
        t.chars().last().map_or(0, |l| t.trim_end_matches(|c| class(c) == class(l)).len())
    }

    pub fn next_word(&self, i: usize) -> usize {
        let t = &self.text[i..];
        let t = t.chars().next().map_or(t, |f| if class(f) == 0 { t } else { t.trim_start_matches(|c| class(c) == class(f)) });
        self.text.len() - t.trim_start_matches(|c| class(c) == 0).len()
    }

    pub fn word_at(&self, i: usize) -> Range<usize> {
        let k = self.text[i..].chars().next().or(self.text[..i].chars().last()).map_or(0, class);
        let a = self.text[..i].trim_end_matches(|c| class(c) == k).len();
        let b = self.text.len() - self.text[i..].trim_start_matches(|c| class(c) == k).len();
        a..b
    }

    pub fn go(&mut self, to: usize, select: bool) {
        self.cur = to;
        if !select {
            self.from = to;
        }
        (self.typing, self.goal) = (false, None);
    }

    pub fn left(&mut self, word: bool, select: bool) {
        let r = self.sel();
        let to = if !select && !r.is_empty() && !word { r.start } else if word { self.prev_word(self.cur) } else { self.prev(self.cur) };
        self.go(to, select);
    }

    pub fn right(&mut self, word: bool, select: bool) {
        let r = self.sel();
        let to = if !select && !r.is_empty() && !word { r.end } else if word { self.next_word(self.cur) } else { self.next(self.cur) };
        self.go(to, select);
    }

    pub fn erase(&mut self, back: bool, word: bool) {
        if self.sel().is_empty() {
            let to = match (back, word) {
                (true, true) => self.prev_word(self.cur),
                (true, false) => self.prev(self.cur),
                (false, true) => self.next_word(self.cur),
                _ => self.next(self.cur),
            };
            if to == self.cur {
                return;
            }
            let r = to.min(self.cur)..to.max(self.cur);
            self.save(false);
            self.text.replace_range(r.clone(), "");
            self.go(r.start, false);
        } else {
            self.insert("");
        }
    }

    /// Rows when wrapped to `cols` columns.
    pub fn rows(&self, cols: usize) -> Vec<Range<usize>> {
        let (mut out, mut start) = (vec![], 0);
        for l in self.text.split('\n') {
            let (mut a, mut w) = (start, 0);
            for (i, c) in l.char_indices() {
                let n = if c == '\t' { 1 } else { width(c) };
                if w + n > cols && n > 0 {
                    out.push(a..start + i);
                    (a, w) = (start + i, 0);
                }
                w += n;
            }
            out.push(a..start + l.len());
            start += l.len() + 1;
        }
        out
    }

    /// Row and column of a byte.
    pub fn spot(&self, cols: usize, byte: usize) -> (usize, usize) {
        let rows = self.rows(cols);
        let r = rows.iter().rposition(|r| r.start <= byte).unwrap_or(0);
        (r, self.text[rows[r].start..byte].chars().map(|c| if c == '\t' { 1 } else { width(c) }).sum())
    }

    pub fn byte(&self, cols: usize, row: i32, col: f32) -> usize {
        let rows = self.rows(cols);
        let r = rows[row.clamp(0, rows.len() as i32 - 1) as usize].clone();
        let mut x = 0.0;
        for (i, c) in self.text[r.clone()].char_indices() {
            let w = if c == '\t' { 1.0 } else { width(c) as f32 };
            if w > 0.0 && col < x + w / 2.0 {
                return r.start + i;
            }
            x += w;
        }
        // The end of a wrapped row is already the start of the next one.
        if self.text[r.end..].starts_with(|c| c != '\n') { self.prev(r.end) } else { r.end }
    }

    /// Moves one row. False on the first or last row.
    pub fn vertical(&mut self, up: bool, select: bool, cols: usize) -> bool {
        let (r, c) = self.spot(cols, self.cur);
        let n = self.rows(cols).len();
        if up && r == 0 || !up && r + 1 >= n {
            return false;
        }
        let goal = self.goal.unwrap_or(c);
        let to = self.byte(cols, if up { r as i32 - 1 } else { r as i32 + 1 }, goal as f32);
        self.go(to, select);
        self.goal = Some(goal);
        true
    }

    pub fn home(&mut self, select: bool) {
        let to = self.text[..self.cur].rfind('\n').map_or(0, |i| i + 1);
        self.go(to, select);
    }

    pub fn end(&mut self, select: bool) {
        let to = self.text[self.cur..].find('\n').map_or(self.text.len(), |i| self.cur + i);
        self.go(to, select);
    }

    pub fn all(&mut self) {
        self.go(self.text.len(), false);
        self.from = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_and_undoes() {
        let mut e = Editor::new("");
        for c in ["g", "i", "t", " ", "s"] {
            e.insert(c);
        }
        e.undo();
        assert_eq!(e.text, "git ");
        e.undo();
        assert_eq!(e.text, "git");
        e.redo();
        e.insert("push origin");
        e.erase(true, true);
        assert_eq!(e.text, "git push ");
        e.all();
        e.insert("x");
        assert_eq!((e.text.as_str(), e.cur), ("x", 1));
        e.undo();
        assert_eq!(e.text, "git push ");
    }

    #[test]
    fn moves_by_word_and_letter() {
        let mut e = Editor::new("cd ~/añb  e\u{301}x");
        e.left(true, false);
        assert_eq!(&e.text[e.cur..], "e\u{301}x");
        e.right(false, false);
        assert_eq!(&e.text[e.cur..], "x");
        e.left(false, false);
        e.left(true, true);
        assert_eq!(e.selected(), "añb  ");
        e.left(false, false);
        assert_eq!(&e.text[e.cur..], "añb  e\u{301}x");
        e.go(0, false);
        e.right(true, false);
        assert_eq!(e.cur, 3);
        assert_eq!(&e.text[e.word_at(6)], "añb");
    }

    #[test]
    fn walks_through_wrapped_rows() {
        let mut e = Editor::new("abcdef\nxy\n日本語");
        assert_eq!(e.rows(4).iter().map(|r| &e.text[r.clone()]).collect::<Vec<_>>(), ["abcd", "ef", "xy", "日本", "語"]);
        assert_eq!(e.spot(4, e.text.len()), (4, 2));
        e.go(3, false);
        assert!(e.vertical(false, false, 4));
        assert!(e.vertical(false, false, 4));
        assert!(e.vertical(false, false, 4));
        assert_eq!(e.spot(4, e.cur), (3, 2));
        assert!(e.vertical(true, false, 4) && e.vertical(true, false, 4) && e.vertical(true, false, 4) && !e.vertical(true, false, 4));
        assert_eq!(e.cur, 3);
    }
}
