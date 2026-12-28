//! Draws the window: tabs, blocks, input box, menus, dialogs.

use crate::{
    app::*,
    block::*,
    complete::Kind as Sort,
    paint::{Canvas, Font, Fonts, Rect, Rgb, mix},
    session::{FAILED, Phase, Screen},
    theme::{c as th, on, readable},
};
use vt::vte::ansi::CursorShape;
use std::{ops::Range, time::Duration};

/// Space above and below a block.
const HEAD: f32 = 13.0;
const GAP: f32 = 4.0;
const FOOT: f32 = 12.0;
/// Sizes of text outside the output.
pub const BODY: f32 = 14.0;
pub const SMALL: f32 = 12.0;
/// The mouse has to rest this long on a button before its name appears.
pub const WAIT: Duration = Duration::from_millis(500);

/// What lies on top of a row of text.
#[derive(Default)]
struct Over<'a> {
    sel: Option<(usize, usize)>,
    finds: &'a [(usize, usize, bool)],
    link: Option<Range<usize>>,
    back: Rgb,
    /// Lift colours that are hard to read.
    lift: bool,
    /// Show dots in place of secrets.
    mask: bool,
}

/// Draws one row of a line. `y` is its top.
fn row(cv: &mut Canvas, f: &mut Fonts, l: &Line, r: Range<usize>, x: i32, y: i32, o: &Over) {
    let (cw, ch) = (f.cw, f.ch);
    let mut run = l.runs.partition_point(|k| k.0 as usize <= r.start);
    let mut at = x;
    // Backgrounds first: a letter may reach into the next cell.
    let mut cells = vec![];
    let hidden = if o.mask { crate::safety::secrets(&l.text) } else { vec![] };
    let mut last = (0, 0, 0);
    for (i, c) in l.text[r.clone()].char_indices() {
        let b = r.start + i;
        while l.runs.get(run).is_some_and(|k| k.0 as usize <= b) {
            run += 1;
        }
        let st = l.runs.get(run).map_or(Style::default(), |k| k.1);
        let w = width(c) as i32;
        let (mut fg, mut bg) = (st.fg.real(th().text), st.bg.real(o.back));
        if st.on & INVERSE != 0 {
            (fg, bg) = (if st.bg == Col::STD { th().back } else { bg }, fg);
        }
        if st.on & DIM != 0 {
            fg = mix(bg, fg, 150);
        }
        if o.lift && st.fg != Col::STD {
            if (last.0, last.1) != (fg, bg) {
                last = (fg, bg, readable(fg, bg, 2.6));
            }
            fg = last.2;
        }
        let c = if c != ' ' && hidden.iter().any(|h| h.contains(&b)) { '•' } else { c };
        if o.sel.is_some_and(|(a, e)| b >= a && b < e) {
            bg = mix(bg, th().accent, 100);
        }
        if let Some(hit) = o.finds.iter().find(|h| b >= h.0 && b < h.1) {
            (fg, bg) = (th().back, if hit.2 { th().orange } else { th().yellow });
        }
        if st.on & HIDDEN != 0 {
            fg = bg;
        }
        if bg != o.back && w > 0 {
            cv.fill(Rect::new(at, y, w * cw, ch), bg);
        }
        let under = st.on & UNDER != 0 || o.link.as_ref().is_some_and(|k| k.contains(&b));
        if c != ' ' || under || st.on & STRIKE != 0 {
            // A mark without width goes on top of the letter before it.
            cells.push((c, if w == 0 { at - cw } else { at }, w, fg, st.on, under));
        }
        at += w * cw;
    }
    if o.sel.is_some_and(|(a, e)| a <= r.end && e > l.text.len() && r.end == l.text.len()) {
        cv.fill(Rect::new(at, y, cw / 2, ch), mix(o.back, th().accent, 100));
    }
    let thin = f.s(1.0).max(1);
    for (c, x, w, fg, on, under) in cells {
        let font = match (on & BOLD != 0, on & ITALIC != 0) { (false, false) => Font::Mono, (true, false) => Font::Bold, (false, true) => Font::Italic, _ => Font::BoldItalic };
        if c != ' ' {
            f.cell(cv, font, c, x, y, w, fg);
        }
        if under {
            cv.fill(Rect::new(x, y + f.base + 2 * thin, w * cw, thin), fg);
        }
        if on & STRIKE != 0 {
            cv.fill(Rect::new(x, y + f.base - f.ch / 5, w * cw, thin), fg);
        }
    }
}

/// Plain text on the character grid. Returns where it ends.
fn mono(cv: &mut Canvas, f: &mut Fonts, font: Font, t: &str, x: i32, y: i32, c: Rgb) -> i32 {
    let mut x = x;
    for ch in t.chars() {
        let w = width(ch) as i32;
        if ch != ' ' {
            f.cell(cv, font, ch, if w == 0 { x - f.cw } else { x }, y, w, c);
        }
        x += w * f.cw;
    }
    x
}

pub fn took(d: Duration) -> String {
    let s = d.as_secs_f64();
    match s as u64 {
        0 => format!("{} ms", d.as_millis()),
        1..60 => format!("{s:.1} s"),
        60..3600 => format!("{}m {}s", s as u64 / 60, s as u64 % 60),
        _ => format!("{}h {}m", s as u64 / 3600, s as u64 % 3600 / 60),
    }
}

/// Colours for a typed command: where each piece ends and its colour.
pub fn colours(t: &str) -> Vec<(usize, Rgb)> {
    let mut out = vec![];
    let (mut start, mut first) = (0, true);
    while start < t.len() {
        let rest = &t[start..];
        let c = rest.chars().next().unwrap();
        let (len, colour) = if c.is_whitespace() {
            first |= c == '\n';
            (c.len_utf8(), th().text)
        } else if "|;&(){}".contains(c) {
            first = true;
            (1, th().grey)
        } else {
            // One word, with its quoted parts.
            let (mut quote, mut end, mut quoted) = (None, rest.len(), false);
            for (i, k) in rest.char_indices() {
                match quote {
                    Some(q) if k == q => quote = None,
                    None if k == '"' || k == '\'' => (quote, quoted) = (Some(k), true),
                    None if k.is_whitespace() || "|;&(){}".contains(k) => { end = i; break }
                    _ => {}
                }
            }
            let w = &rest[..end];
            let colour = if std::mem::take(&mut first) && !quoted { th().green } else if w.starts_with('-') { th().blue } else if quoted || crate::paste::is_picture(w) { th().yellow } else { th().text };
            (end, colour)
        };
        start += len;
        match out.last_mut() {
            Some((e, k)) if *k == colour => *e = start,
            _ => out.push((start, colour)),
        }
    }
    out
}

/// Part of a line that is selected.
fn span(s: Option<(Pos, Pos)>, at: Pos, len: usize) -> Option<(usize, usize)> {
    let (a, b) = s.filter(|(a, b)| a != b).map(|(a, b)| (a.min(b), a.max(b)))?;
    let (lo, hi) = (Pos { byte: 0, ..at }, Pos { byte: usize::MAX, ..at });
    (hi >= a && lo <= b).then(|| (if a > lo { a.byte } else { 0 }, if b < hi { b.byte } else { len + 1 }))
}

impl App {
    /// Space around blocks. The compact view halves it.
    fn pad(&self, v: f32) -> i32 {
        self.f.s(if self.cfg.compact { v / 2.0 } else { v })
    }

    /// Height of what stands above the first output row of a block.
    pub fn head(&self, b: &Block, plain: bool) -> i32 {
        if plain {
            self.f.s(GAP)
        } else if b.cmd.is_empty() {
            self.pad(HEAD)
        } else {
            self.pad(HEAD) + (1 + b.cmd_rows(self.cols()) as i32) * self.f.ch + self.f.s(GAP)
        }
    }

    /// Height of a block. Empty loose output takes no room.
    fn height(&self, sc: &mut Screen, i: usize) -> i32 {
        let (cols, busy, plain) = (self.cols(), sc.busy() && i + 1 == sc.blocks.len(), sc.phase == Phase::Plain);
        let b = &mut sc.blocks[i];
        if b.cmd.is_empty() && !(plain && busy) && b.lines.is_empty() && b.live.iter().all(|l| l.blank()) {
            return 0;
        }
        let rows = b.rows(cols) as i32;
        self.head(b, plain && busy) + rows * self.f.ch + self.pad(if busy { GAP } else { FOOT })
    }

    pub fn edit_cols(&self) -> usize {
        self.cols().saturating_sub(1).max(1)
    }

    /// Row and column of the input box under the mouse.
    pub fn edit_cell(&self, x: i32, y: i32) -> (i32, f32) {
        ((y - self.edit.y).div_euclid(self.f.ch) + self.edit_top, (x - self.edit.x) as f32 / self.f.cw as f32)
    }

    /// Place in the output under the mouse. `half` rounds to the nearer letter edge.
    pub fn pos(&self, x: i32, y: i32, half: bool) -> Option<Pos> {
        let cols = self.cols();
        let near = self.places.iter().find(|(_, t, h)| y >= *t && y < t + h).or(if y < self.area.y + self.area.h / 2 { self.places.first() } else { self.places.last() })?;
        self.with_screen(|sc| {
            let (alt, plain, busy) = (sc.alt(), sc.phase == Phase::Plain, sc.busy() && near.0 + 1 == sc.blocks.len());
            let b = sc.blocks.get_mut(near.0)?;
            let top = near.1 + if alt { self.f.s(GAP) } else { self.head(b, plain && busy) };
            let col = (x - self.area.x - self.f.s(SIDE)) as f32 / self.f.cw as f32;
            if y < top && !b.cmd.is_empty() && !alt {
                let r = (y - near.1 - self.pad(HEAD)).div_euclid(self.f.ch) - 1;
                if r < 0 {
                    return Some(Pos { block: near.0, out: false, line: 0, byte: 0 });
                }
                let mut at = 0;
                for (i, l) in b.cmd.iter().enumerate() {
                    let n = l.rows(cols) as i32;
                    if r < at + n {
                        return Some(Pos { block: near.0, out: false, line: i, byte: l.at(l.row(cols, (r - at) as usize), col, half) });
                    }
                    at += n;
                }
            }
            let row = (y - top).div_euclid(self.f.ch).max(0) as usize;
            let mut found = None;
            b.walk(cols, row, |i, k, _| { found = Some((i, k)); false });
            Some(match found {
                Some((i, k)) => { let l = b.line(i).unwrap(); Pos { block: near.0, out: true, line: i, byte: l.at(l.row(cols, k), col, half) } }
                None => match b.count() {
                    0 => Pos { block: near.0, out: false, line: b.cmd.len().saturating_sub(1), byte: b.cmd.last().map_or(0, |l| l.text.len()) },
                    n => Pos { block: near.0, out: true, line: n - 1, byte: b.line(n - 1).unwrap().text.len() },
                },
            })
        })?
    }

    /// Scrolls so that block `i` is in view, with its top or its bottom.
    pub fn show_block(&mut self, i: usize, top: bool) {
        let heights: Vec<i32> = self.with_screen(|sc| (0..sc.blocks.len()).map(|k| self.height(sc, k)).collect()).unwrap_or_default();
        let below: i32 = heights.iter().skip(i + 1).sum();
        let (h, view) = (heights.get(i).copied().unwrap_or(0), self.area.h);
        let t = self.tab();
        t.scroll = if top { (below + h - view).max(if h <= view { t.scroll.min(below) } else { 0 }) } else { below };
        self.scroll_by(0);
    }

    pub fn show_pos(&mut self, p: Pos) {
        let cols = self.cols();
        let from_top = self.with_screen(|sc| {
            let above: i32 = (0..p.block).map(|k| self.height(sc, k)).sum();
            let plain = sc.phase == Phase::Plain;
            let b = &sc.blocks[p.block];
            let rows: usize = (0..p.line).filter_map(|i| b.get(p.out, i)).map(|l| l.rows(cols)).sum();
            above + if p.out { self.head(b, plain) } else { self.pad(HEAD) + self.f.ch } + rows as i32 * self.f.ch
        });
        let h = self.area.h;
        let t = self.tab();
        t.scroll = t.total - from_top.unwrap_or(0) - h / 2;
        self.scroll_by(0);
    }

    pub fn draw(&mut self) {
        self.cv.clip = Rect::new(0, 0, self.cv.w, self.cv.h);
        self.cv.fill(self.cv.clip, th().back);
        self.hits.clear();
        self.draw_title();
        if self.page.is_some() {
            self.draw_settings();
        } else {
            let (at, front, panes) = (self.at, self.front, self.panes());
            for i in panes.iter().copied().filter(|i| *i != at) {
                let n = self.hits.len();
                (self.at, self.front) = (i, false);
                self.draw_pane();
                self.hits.truncate(n);
                self.hits.push((self.view, Hit::Pane(i)));
                let v = self.view;
                // The pane without the keyboard steps back a little.
                self.cv.tint(v, th().back, 60);
            }
            (self.at, self.front) = (at, front);
            self.draw_pane();
            if panes.len() > 1 {
                let t = self.f.s(1.0).max(1);
                for i in &panes {
                    let v = self.view_of(*i);
                    self.cv.fill(Rect::new(v.r(), v.y, t, v.h), th().edge);
                    self.cv.fill(Rect::new(v.x, v.b(), v.w, t), th().edge);
                }
                let v = self.view;
                self.cv.fill(Rect::new(v.x, v.y, v.w, self.f.s(2.0)), th().accent);
            }
            self.draw_menu();
            self.draw_find();
        }
        self.draw_note();
        if self.palette.is_some() {
            self.draw_palette();
        }
        self.draw_pop();
        self.draw_hint();
        self.draw_dialog();
        (self.painted, self.soon) = (std::time::Instant::now(), false);
    }

    /// Draws the current tab into its place.
    fn draw_pane(&mut self) {
        self.view = self.view_of(self.at);
        let (view, old) = (self.view, self.cv.clip);
        self.cv.clip = view;
        let top = view.y;
        self.caret = (view.x + self.f.s(SIDE), view.y + view.h / 2);
        let busy = self.with_screen(|sc| { sc.refresh(); sc.busy() && !(sc.phase == Phase::Running && sc.since.elapsed() < SHORT && !sc.alt()) }).unwrap_or(false);
        let bottom = if !busy { self.draw_edit(top) } else if self.tabs[self.at].offer.is_some() { self.draw_offer() } else { view.b() };
        self.area = Rect::new(view.x, top, view.w, (bottom - top).max(0));
        self.draw_blocks();
        self.cv.clip = old;
    }

    pub fn icon(&mut self, c: char, size: f32, r: Rect, colour: Rgb) {
        if c != SERVER_ICON {
            return self.f.icon(&mut self.cv, c, size, r, colour);
        }
        // Two boxes on top of each other, each with a light.
        let u = |v: f32| (v * size / 12.0 * self.f.scale).round() as i32;
        let (w, h, t) = (u(11.0), u(4.6), u(1.0).max(1));
        let (x, y) = (r.x + (r.w - w) / 2, r.y + (r.h - 2 * h - u(1.2)) / 2);
        for y in [y, y + h + u(1.2)] {
            self.cv.ring(Rect::new(x, y, w, h), u(1.0), t, colour);
            self.cv.fill(Rect::new(x + 2 * t, y + (h - t) / 2, 2 * t, t), colour);
        }
    }

    /// Text in the middle of the height of `r`, from `x` on. Returns where it ends.
    pub fn put(&mut self, font: Font, size: f32, t: &str, x: i32, r: Rect, c: Rgb) -> i32 {
        let y = self.f.mid(font, size, r.y, r.h);
        self.f.text(&mut self.cv, font, size, x as f32, y, t, c).ceil() as i32
    }

    /// Breaks a text into lines that are at most `room` pixels wide.
    pub fn wrap(&mut self, font: Font, size: f32, t: &str, room: i32) -> Vec<String> {
        let (room, space) = (room as f32, self.f.width(font, size, " "));
        let mut out = vec![];
        for part in t.split('\n') {
            let (mut line, mut w) = (String::new(), 0.0);
            for word in part.split(' ') {
                let wide = self.f.width(font, size, word);
                if !line.is_empty() {
                    if w + space + wide > room {
                        out.push(std::mem::take(&mut line));
                        w = 0.0;
                    } else {
                        line.push(' ');
                        w += space;
                    }
                }
                if wide <= room {
                    line += word;
                    w += wide;
                    continue;
                }
                // Longer than a whole line, such as a path.
                for c in word.chars() {
                    let one = self.f.width(font, size, c.encode_utf8(&mut [0; 4]));
                    if w + one > room && !line.is_empty() {
                        out.push(std::mem::take(&mut line));
                        w = 0.0;
                    }
                    line.push(c);
                    w += one;
                }
            }
            out.push(line);
        }
        out
    }

    /// Surface that floats above the rest: menus, dialogs, notes.
    pub fn float(&mut self, r: Rect) {
        let (rad, far, thin) = (self.f.s(8.0), self.f.s(24.0), self.f.s(1.0).max(1));
        self.cv.shadow(r, rad, far, if th().dark { 90.0 } else { 34.0 });
        self.cv.round(r, rad, th().card);
        self.cv.ring(r, rad, thin, th().edge);
    }

    /// Keys as small caps, from `x` on in the middle of `r`. Returns their width. Without a place it only measures.
    pub fn caps(&mut self, keys: &str, at: Option<(i32, Rect)>) -> i32 {
        let (h, gap, thin) = (self.f.s(22.0), self.f.s(4.0), self.f.s(1.0).max(1));
        let mut w = 0;
        for (i, group) in keys.split('|').enumerate() {
            w += if i > 0 { 2 * gap } else { 0 };
            for k in group.split(" + ") {
                let tw = self.f.width(Font::Ui, SMALL, k).ceil() as i32;
                let cw = (tw + self.f.s(12.0)).max(h);
                if let Some((x, r)) = at {
                    let c = Rect::new(x + w, r.y + (r.h - h) / 2, cw, h);
                    self.cv.round(c, gap, th().active);
                    self.cv.ring(c, gap, thin, th().edge);
                    self.put(Font::Ui, SMALL, k, c.x + (cw - tw) / 2, c, th().text);
                }
                w += cw + gap;
            }
        }
        w - gap
    }

    /// Small button that only shows an icon.
    fn tool(&mut self, icon: char, size: f32, r: Rect, on: bool, hit: Hit) {
        let over = self.over(r) && self.pop.is_none();
        if on || over {
            self.cv.round(r, self.f.s(4.0), if over && on { th().edge } else { th().active });
        }
        self.icon(icon, size, r, if on || over { th().white } else { th().grey });
        self.hits.push((r, hit));
    }

    /// Name and keys of the button under the mouse, if it only shows an icon.
    pub fn hint(&self) -> Option<(String, String)> {
        let keys = |id| crate::settings::pretty(&crate::action::keys_of(&self.cfg, id));
        let plain = |t: &str| Some((t.to_string(), String::new()));
        if !self.dlg.is_empty() || self.pop.is_some() || self.palette.is_some() || self.hover == self.clicked {
            return None;
        }
        match self.hover? {
            Hit::Plus => Some(("New tab".into(), keys("new_tab"))),
            Hit::Arrow => Some(("Other shells and servers".into(), keys("shell_menu"))),
            Hit::Do("palette") => Some(("Command palette".into(), keys("palette"))),
            Hit::Do(_) => Some((if self.page.is_some() { "Close settings" } else { "Settings" }.into(), keys("settings"))),
            Hit::CloseTab(_) => Some(("Close tab".into(), keys("close_tab"))),
            Hit::CopyOutput(_) => plain("Copy output"),
            Hit::Again(_) => plain("Run again"),
            Hit::Assist(_) => plain("Ask the AI assistant"),
            Hit::More(_) => plain("More"),
            Hit::FindNext(true) => plain("Earlier match"),
            Hit::FindNext(false) => plain("Later match"),
            Hit::FindClose => plain("Close"),
            Hit::DropShot(_) => plain("Remove picture"),
            Hit::Ctl(i) => match self.ctl.get(i)? {
                Act::Edit(_) | Act::EditSnippet(_) => plain("Edit"),
                Act::Remove(_) | Act::RemoveSnippet(_) | Act::RemoveShell(_) => plain("Remove"),
                Act::Important(s) => plain(if s.important { "Not an important server" } else { "Mark as important" }),
                Act::Standard(_) => plain("Back to the standard keys"),
                Act::Press("close_page") => plain("Back"),
                _ => None,
            },
            _ => None,
        }
    }

    fn draw_hint(&mut self) {
        if self.since.elapsed() < WAIT {
            return;
        }
        self.told = true;
        let Some((t, keys)) = self.hint() else { return };
        let Some(r) = self.hits.iter().rev().find(|h| Some(h.1) == self.hover).map(|h| h.0) else { return };
        let (pad, h) = (self.f.s(10.0), self.f.s(32.0));
        let tw = self.f.width(Font::Ui, SMALL, &t).ceil() as i32;
        let kw = if keys.is_empty() { 0 } else { self.caps(&keys, None) + pad };
        let w = tw + kw + 2 * pad - if kw > 0 { self.f.s(4.0) } else { 0 };
        let y = if r.b() + h + pad < self.cv.h { r.b() + self.f.s(6.0) } else { r.y - h - self.f.s(6.0) };
        let b = Rect::new((r.x + r.w / 2 - w / 2).min(self.cv.w - w - self.f.s(6.0)).max(self.f.s(6.0)), y, w, h);
        self.float(b);
        let end = self.put(Font::Ui, SMALL, &t, b.x + pad, b, th().text);
        if kw > 0 {
            self.caps(&keys, Some((end + pad, b)));
        }
    }

    pub fn over(&self, r: Rect) -> bool {
        r.has(self.mouse.0, self.mouse.1) && self.dlg.is_empty() && self.palette.is_none()
    }

    /// Button with an icon. Returns its width. Without `hit` it is only measured.
    fn chip(&mut self, x: i32, y: i32, icon: Option<char>, t: &str, keys: &str, main: bool, hit: Option<Hit>) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let left = s(12.0) + if icon.is_some() { s(24.0) } else { 0 };
        let tw = self.f.width(Font::Ui, BODY, t).ceil() as i32;
        let kw = if keys.is_empty() { 0 } else { self.caps(keys, None) + s(10.0) };
        let w = left + tw + kw + if kw > 0 { s(6.0) } else { s(12.0) };
        let Some(hit) = hit else { return w };
        let r = Rect::new(x, y, w, s(32.0));
        let over = self.over(r) && self.pop.is_none();
        self.button_look(r, main, over);
        let c = if main { th().on_accent } else { th().text };
        if let Some(i) = icon {
            self.icon(i, 14.0, Rect::new(x + s(12.0), y, s(16.0), r.h), if hit == Hit::Server(self.servers.len()) { th().grey } else { th().accent });
        }
        let end = self.put(Font::Ui, BODY, t, x + left, r, c);
        if kw > 0 {
            self.caps(keys, Some((end + s(10.0), r)));
        }
        self.hits.push((r, hit));
        w
    }

    /// Surface of a button.
    pub fn button_look(&mut self, r: Rect, main: bool, over: bool) {
        self.button_in(r, main.then_some(th().accent), over);
    }

    fn button_in(&mut self, r: Rect, main: Option<Rgb>, over: bool) {
        let (rad, thin) = (self.f.s(4.0), self.f.s(1.0).max(1));
        if let Some(c) = main {
            return self.cv.round(r, rad, if over { mix(c, th().white, 40) } else { c });
        }
        self.cv.round(r, rad, if over { mix(th().active, th().edge, 160) } else { th().active });
        self.cv.ring(r, rad, thin, th().edge);
    }

    /// Bar after a typed `ssh` has signed in.
    fn draw_offer(&mut self) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let v = self.view;
        let bar = Rect::new(v.x, v.b() - s(56.0), v.w, s(56.0));
        self.cv.fill(bar, th().card);
        self.cv.fill(Rect::new(v.x, bar.y, v.w, s(1.0).max(1)), th().line);
        self.hits.push((bar, Hit::Nothing));
        let y = bar.y + s(12.0);
        let w = self.chip(v.x + s(SIDE), y, None, "Turn on blocks and autocomplete", "Ctrl + I", true, Some(Hit::TurnOn));
        self.chip(v.x + s(SIDE) + w + s(8.0), y, None, "Save connection", "", false, Some(Hit::SaveServer));
        let w = self.chip(0, y, None, "Dismiss", "", false, None);
        self.chip(v.r() - s(SIDE) - w, y, None, "Dismiss", "", false, Some(Hit::Dismiss));
        bar.y
    }

    /// Saved servers, in a tab that has not been used yet.
    fn draw_servers(&mut self) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let mut items: Vec<(char, String)> = self.servers.iter().map(|x| (SERVER_ICON, x.label().to_string())).collect();
        items.push(('\u{E710}', "Add SSH connection".into()));
        // Break into rows, then draw them so that the last one ends right above the input box.
        let (from, to) = (self.view.x + s(SIDE), self.view.r() - s(SIDE));
        let (mut rows, mut x) = (vec![vec![]], from);
        for (i, (c, t)) in items.iter().enumerate() {
            let w = self.chip(0, 0, Some(*c), t, "", false, None);
            if x + w > to && x > from {
                rows.push(vec![]);
                x = from;
            }
            rows.last_mut().unwrap().push((i, x));
            x += w + s(8.0);
        }
        let mut y = self.area.b() - s(16.0) - rows.len() as i32 * s(40.0) + s(8.0);
        if y - s(28.0) < self.area.y {
            return;
        }
        self.put(Font::Ui, SMALL, "SSH connections", from, Rect::new(from, y - s(28.0), 0, s(20.0)), th().grey);
        self.draw_tips(y - s(40.0));
        for r in rows {
            for (i, x) in r {
                let (c, t) = &items[i];
                self.chip(x, y, Some(*c), t, "", false, Some(Hit::Server(i)));
            }
            y += s(40.0);
        }
    }

    /// The most useful keys, in the middle of an empty tab.
    fn draw_tips(&mut self, end: i32) {
        const TIPS: [(&str, &str); 6] = [("", "Complete commands, options and files"), ("palette", "Command palette"), ("history", "Search earlier commands"), ("saved", "Saved commands"), ("split_right", "Second pane"), ("settings", "Settings")];
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let (line, wide, logo) = (s(36.0), s(392.0), s(48.0));
        let h = line * TIPS.len() as i32;
        let v = self.view;
        if v.w < wide + s(32.0) || end - v.y < h + s(32.0) {
            return;
        }
        // The logo only where there is room to spare.
        let top = if end - v.y > h + s(176.0) { logo + s(24.0) } else { 0 };
        let (mut y, x) = (v.y + (end - v.y - h - top) / 2, v.x + (v.w - wide) / 2);
        if top > 0 {
            self.cv.logo(v.x + (v.w - logo) / 2, y, logo);
            y += top;
        }
        for (id, what) in TIPS {
            let keys = if id.is_empty() { "Tab".into() } else { crate::settings::pretty(&crate::action::keys_of(&self.cfg, id)) };
            if !keys.is_empty() {
                let r = Rect::new(x, y, wide, line);
                self.put(Font::Ui, BODY, what, x, r, th().grey);
                let w = self.caps(&keys, None);
                self.caps(&keys, Some((r.r() - w, r)));
                y += line;
            }
        }
    }

    // ---- title bar ----

    fn draw_title(&mut self) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let (h, w, thin) = (s(TITLE), self.cv.w, s(1.0).max(1));
        self.cv.fill(Rect::new(0, h - thin, w, thin), th().line);
        let (caption, gap, size) = (s(46.0), s(4.0), s(32.0));
        let top = (h - thin - size) / 2;
        // From the right: window buttons, settings, palette. Some room stays free to move the window.
        let tools = w - 3 * caption - s(8.0) - 2 * size - gap;
        let room = tools - s(8.0) - s(64.0) - s(32.0);
        let n = (self.tabs.len() + self.page.is_some() as usize) as i32;
        let tw = (room / n - gap).clamp(s(44.0), s(208.0));
        let fit = (room / (tw + gap)).max(1) as usize;
        let first = (self.at + 1 + self.page.is_some() as usize).saturating_sub(fit).min(self.tabs.len() - 1);
        let mut x = s(8.0);
        for i in first..self.tabs.len() {
            let r = Rect::new(x, top, tw, size);
            if r.r() > tools - s(64.0) {
                break;
            }
            x += tw + gap;
            let (active, over) = (i == self.at && self.page.is_none(), self.over(r));
            let danger = self.important(i);
            self.tab_look(r, active, over);
            // Tabs of the panes on the screen belong together.
            if self.page.is_none() && self.tabs[i].group.is_some() && self.tabs[i].group == self.tabs[self.at].group {
                self.cv.fill(Rect::new(r.x + s(8.0), h - s(2.0), tw - s(16.0), s(2.0)), th().accent);
            }
            self.hits.push((r, Hit::Tab(i)));
            if let Some((_, ed)) = self.rename.as_ref().filter(|r| r.0 == i) {
                // The name is being edited in place.
                let ed = ed.clone();
                self.field(&ed, Rect::new(r.x + s(10.0), r.y + s(4.0), r.w - s(20.0), r.h - s(8.0)), SMALL, Font::Ui, false, true);
                continue;
            }
            let (mark, part) = (self.tabs[i].mark, self.tabs[i].progress);
            let dot = mark != Mark::None || part.is_some();
            let close = (over || active && tw > s(120.0)) && tw > s(64.0);
            let server = self.tabs[i].server.is_some();
            let text = if danger { th().red } else if active && self.front { th().white } else { th().grey };
            self.icon(if server { SERVER_ICON } else { '\u{E756}' }, 14.0, Rect::new(r.x + s(10.0), r.y, s(16.0), r.h), if danger { th().red } else if server { th().accent } else { text });
            let left = r.x + s(34.0);
            let t = self.title(i);
            let t = self.f.fit(Font::Ui, SMALL, &t, (r.r() - left - if close || dot { s(28.0) } else { s(10.0) }) as f32);
            if tw > s(64.0) {
                self.put(Font::Ui, SMALL, &t, left, r, text);
            }
            let b = Rect::new(r.r() - s(28.0), r.y + s(4.0), s(24.0), s(24.0));
            if close && (over || !dot) {
                self.tool('\u{E711}', 10.0, b, false, Hit::CloseTab(i));
            } else if let Some((n, bad)) = part {
                // A column that fills up.
                let c = Rect::new(b.x + (b.w - s(4.0)) / 2, b.y + s(5.0), s(4.0), s(14.0));
                self.cv.round(c, s(2.0), th().edge);
                let h = (c.h * n as i32 / 100).max(s(2.0));
                self.cv.round(Rect::new(c.x, c.b() - h, c.w, h), s(2.0), if bad { th().red } else { th().accent });
            } else if dot {
                let d = s(8.0);
                let c = match mark { Mark::Done => th().green, Mark::Failed => th().red, Mark::Needs => th().orange, _ => th().accent };
                let r = Rect::new(b.x + (b.w - d) / 2, b.y + (b.h - d) / 2, d, d);
                if mark == Mark::Working {
                    self.cv.ring(r, d / 2, s(1.5).max(1), c);
                } else {
                    self.cv.round(r, d / 2, c);
                }
            }
        }
        if self.page.is_some() {
            // The settings are a tab of their own. It is gone when they are closed.
            let r = Rect::new(x, top, tw, size);
            x += tw + gap;
            self.tab_look(r, true, false);
            self.hits.push((r, Hit::Nothing));
            self.icon('\u{E713}', 14.0, Rect::new(r.x + s(10.0), r.y, s(16.0), r.h), th().white);
            if tw > s(96.0) {
                self.put(Font::Ui, SMALL, "Settings", r.x + s(34.0), r, th().white);
            }
            if tw > s(64.0) {
                self.tool('\u{E711}', 10.0, Rect::new(r.r() - s(28.0), r.y + s(4.0), s(24.0), s(24.0)), false, Hit::Do("settings"));
            }
        }
        self.tool('\u{E710}', 13.0, Rect::new(x, top, size, size), false, Hit::Plus);
        self.tool('\u{E70D}', 10.0, Rect::new(x + size, top, s(24.0), size), false, Hit::Arrow);
        let on = (self.palette.is_some(), self.page.is_some());
        self.tool('\u{E721}', 14.0, Rect::new(tools, top, size, size), on.0, Hit::Do("palette"));
        self.tool('\u{E713}', 14.0, Rect::new(tools + size + gap, top, size, size), on.1, Hit::Do("settings"));
        let max = if self.zoomed { '\u{E923}' } else { '\u{E922}' };
        for (i, (icon, hit)) in [('\u{E921}', Hit::Min), (max, Hit::Max), ('\u{E8BB}', Hit::Quit)].into_iter().enumerate() {
            let r = Rect::new(w - (3 - i as i32) * caption, 0, caption, h - thin);
            let over = self.hover == Some(hit) || self.over(r);
            if over {
                self.cv.fill(r, if hit == Hit::Quit { 0xC42B1C } else { th().active });
            }
            self.icon(icon, 10.0, r, if over && hit == Hit::Quit { 0xFFFFFF } else if over { th().white } else if self.front { th().grey } else { th().faint });
            self.hits.push((r, hit));
        }
    }

    fn tab_look(&mut self, r: Rect, active: bool, over: bool) {
        let (rad, thin) = (self.f.s(4.0), self.f.s(1.0).max(1));
        if active {
            self.cv.round(r, rad, th().active);
            self.cv.ring(r, rad, thin, th().edge);
        } else if over {
            self.cv.round(r, rad, th().card);
        }
    }

    // ---- output ----

    fn draw_blocks(&mut self) {
        let area = self.area;
        self.places.clear();
        self.thumb = Rect::default();
        self.hits.push((area, Hit::Text));
        let link = if unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) } < 0 && area.has(self.mouse.0, self.mouse.1) { self.link_at(self.mouse.0, self.mouse.1) } else { None };
        // Out of the tab while drawing, so that the rest of the app stays free to use.
        let Some(ses) = self.tabs[self.at].ses.take() else {
            self.draw_empty(0);
            return self.draw_error();
        };
        let mut sc = ses.lock();
        let (side, ch, cols) = (area.x + self.f.s(SIDE), self.f.ch, self.cols());
        let (lift, mask) = (self.cfg.readable, self.cfg.hide_secrets);
        let heights: Vec<i32> = (0..sc.blocks.len()).map(|i| self.height(&mut sc, i)).collect();
        let total: i32 = heights.iter().sum();
        let alt = sc.alt();
        let t = &mut self.tabs[self.at];
        // Stay at the same text while new output arrives below.
        if t.scroll > 0 && total > t.total {
            t.scroll += total - t.total;
        }
        t.total = total;
        t.scroll = t.scroll.clamp(0, (total - area.h).max(0));
        let mut y = area.b() + t.scroll;
        if alt {
            let i = sc.blocks.len() - 1;
            self.places.push((i, area.y, area.h));
        } else {
            for i in (0..heights.len()).rev() {
                y -= heights[i];
                if heights[i] > 0 && y < area.b() {
                    self.places.push((i, y, heights[i]));
                }
                if y <= area.y {
                    break;
                }
            }
            self.places.reverse();
        }
        let repeat = sc.phase == Phase::Ready;
        let old = self.cv.clip;
        self.cv.clip = area;
        let (sel, picked) = (self.tabs[self.at].sel, self.tabs[self.at].picked);
        let found = self.tabs[self.at].find.as_ref().map(|f| (f.hits.clone(), f.at));
        for (i, y, h) in self.places.clone() {
            let (plain, busy) = (sc.phase == Phase::Plain, sc.busy() && i + 1 == sc.blocks.len());
            let r = Rect::new(area.x, y, area.w, h);
            let b = &sc.blocks[i];
            let failed = b.failed();
            let mut back = if failed { th().fail } else { th().back };
            if picked == Some(i) {
                back = mix(back, th().accent, 26);
            }
            if back != th().back {
                self.cv.fill(r, back);
            }
            if failed || picked == Some(i) {
                self.cv.fill(Rect::new(area.x, y, self.f.s(3.0), h), if picked == Some(i) { th().accent } else { th().red });
            }
            if !(plain && busy) && !alt {
                self.cv.fill(Rect::new(area.x, y, area.w, self.f.s(1.0).max(1)), th().line);
            }
            let finds = |out: bool, line: usize| -> Vec<(usize, usize, bool)> {
                let Some((hits, at)) = &found else { return vec![] };
                let lo = hits.partition_point(|h| (h.0.block, h.0.out, h.0.line) < (i, out, line));
                hits[lo..].iter().enumerate().take_while(|(_, h)| (h.0.block, h.0.out, h.0.line) == (i, out, line)).map(|(k, h)| (h.0.byte, h.1, lo + k == *at)).collect()
            };
            let mut top = y + if alt { self.f.s(GAP) } else { self.head(b, plain && busy) };
            if !b.cmd.is_empty() && !alt {
                let mut yy = y + self.pad(HEAD);
                if yy + ch > area.y {
                    let (mut x, r, s) = (side, Rect::new(side, yy, 0, ch), self.f.scale);
                    let s = |v: f32| (v * s).round() as i32;
                    let dim = if failed { mix(th().grey, th().red, 40) } else { th().grey };
                    if let Some(n) = &b.host {
                        x = self.put(Font::Ui, SMALL, n, x, r, th().accent) + s(12.0);
                    }
                    x = self.put(Font::Ui, SMALL, &sc.short(&b.dir), x, r, dim) + s(12.0);
                    if !b.branch.is_empty() {
                        x = self.put(Font::Mono, SMALL, "\u{E0A0}", x, r, dim) + s(4.0);
                        x = self.put(Font::Ui, SMALL, &b.branch, x, r, dim) + s(12.0);
                    }
                    if !b.env.is_empty() {
                        x = self.put(Font::Ui, SMALL, &b.env, x, r, dim) + s(12.0);
                    }
                    if let Some(d) = b.took {
                        x = self.put(Font::Ui, SMALL, &took(d), x, r, if failed { dim } else { th().faint }) + s(12.0);
                    }
                    if failed {
                        let c = b.code.unwrap();
                        let t = if c == FAILED { "Failed".into() } else { format!("Exit code {c}") };
                        let p = Rect::new(x, yy + (ch - s(18.0)) / 2, self.f.width(Font::Ui, SMALL, &t).ceil() as i32 + s(12.0), s(18.0));
                        self.cv.round(p, s(4.0), mix(back, th().red, 52));
                        self.put(Font::Ui, SMALL, &t, x + s(6.0), p, th().red);
                    }
                }
                yy += ch;
                for (n, l) in b.cmd.iter().enumerate() {
                    let o = Over { sel: span(sel, Pos { block: i, out: false, line: n, byte: 0 }, l.text.len()), finds: &finds(false, n), link: None, back, lift: false, mask };
                    for k in 0..l.rows(cols) {
                        if yy + ch > area.y && yy < area.b() {
                            row(&mut self.cv, &mut self.f, l, l.row(cols, k), side, yy, &o);
                        }
                        yy += ch;
                    }
                }
                if b.cut {
                    let t = "The oldest lines of this output were removed";
                    let x = area.r() - self.f.s(SIDE) - self.f.width(Font::Ui, SMALL, t) as i32;
                    self.put(Font::Ui, SMALL, t, x, Rect::new(x, y + self.pad(HEAD), 0, ch), th().faint);
                }
            }
            let first = ((area.y - top) / ch).max(0) as usize;
            let (cv, f) = (&mut self.cv, &mut self.f);
            b.walk(cols, first, |n, k, r| {
                let yy = top + r as i32 * ch;
                if yy >= area.b() {
                    return false;
                }
                let l = b.line(n).unwrap();
                let at = Pos { block: i, out: true, line: n, byte: 0 };
                let o = Over { sel: span(sel, at, l.text.len()), finds: &finds(true, n), link: link.as_ref().filter(|(p, _, _)| (p.block, p.out, p.line) == (i, true, n)).map(|(_, _, r)| r.clone()), back, lift, mask };
                row(cv, f, l, l.row(cols, k), side, yy, &o);
                true
            });
            if busy && let Some((r, c, shape)) = sc.cursor() {
                if !alt {
                    top += sc.blocks[i].done_rows(cols) as i32 * ch;
                }
                let (x, yy) = (side + c as i32 * self.f.cw, top + r as i32 * ch);
                self.caret = (x, yy);
                self.draw_cursor(x, yy, shape, &sc.blocks[i], r);
            }
            // Buttons of the block under the mouse.
            if !sc.blocks[i].cmd.is_empty() && !alt && !busy && self.over(r.and(area)) && self.pop.is_none() {
                let (size, pad) = (self.f.s(28.0), self.f.s(4.0));
                let again = repeat && sc.blocks[i].shell == sc.shell_id();
                let help = failed && !self.cfg.assistant.trim().is_empty();
                let all: Vec<(char, Hit)> = [('\u{E8C8}', Hit::CopyOutput(i), true), ('\u{E72C}', Hit::Again(i), again), ('\u{E99A}', Hit::Assist(i), help), ('\u{E712}', Hit::More(i), true)].into_iter().filter(|b| b.2).map(|b| (b.0, b.1)).collect();
                let w = all.len() as i32 * size + 2 * pad;
                let yy = (y + pad).max(area.y + pad).min(y + h - size - 2 * pad);
                let bar = Rect::new(area.r() - self.f.s(16.0) - w, yy, w, size + 2 * pad);
                self.cv.round(bar, 2 * pad, th().card);
                self.cv.ring(bar, 2 * pad, self.f.s(1.0).max(1), th().edge);
                for (k, (icon, hit)) in all.into_iter().enumerate() {
                    self.tool(icon, 14.0, Rect::new(bar.x + pad + k as i32 * size, yy + pad, size, size), false, hit);
                }
            }
        }
        self.cv.clip = old;
        drop(sc);
        self.tabs[self.at].ses = Some(ses);
        if total > area.h && !alt {
            let h = (area.h as i64 * area.h as i64 / total as i64).max(self.f.s(24.0) as i64) as i32;
            let y = area.b() - h - ((area.h - h) as i64 * self.tabs[self.at].scroll as i64 / (total - area.h) as i64) as i32;
            self.thumb = Rect::new(area.r() - self.f.s(9.0), y, self.f.s(6.0), h);
            let grab = Rect::new(area.r() - self.f.s(12.0), y, self.f.s(12.0), h);
            self.cv.round(self.thumb, self.f.s(3.0), if self.over(grab) { th().faint } else { th().edge });
            self.hits.push((grab, Hit::Bar));
        }
        self.draw_empty(if alt { 1 } else { total });
        self.draw_error();
    }

    /// What stands in a tab without any output.
    fn draw_empty(&mut self, total: i32) {
        let t = &self.tabs[self.at];
        if total > 0 || t.error.is_some() {
            return;
        }
        let name = if let Kind::Wsl(n) = &t.kind { Some(n.clone()) } else { t.server.as_ref().map(|s| s.label().to_string()) };
        if let Some(n) = name {
            if !t.joined {
                let (x, y) = (self.area.x + self.f.s(SIDE), self.area.b() - self.f.ch - self.f.s(12.0));
                mono(&mut self.cv, &mut self.f, Font::Mono, &format!("Connecting to {n} ..."), x, y, th().grey);
            }
        } else if !t.used {
            self.draw_servers();
        }
    }

    fn draw_cursor(&mut self, x: i32, y: i32, shape: CursorShape, b: &Block, live_row: usize) {
        let (cw, ch, thin) = (self.f.cw, self.f.ch, self.f.s(1.0).max(1));
        let r = Rect::new(x, y, cw, ch);
        match shape {
            _ if !self.front => self.cv.ring(r, 0, thin, th().accent),
            CursorShape::Beam => self.cv.fill(Rect::new(x, y, self.f.s(2.0), ch), th().accent),
            CursorShape::Underline => self.cv.fill(Rect::new(x, y + ch - 2 * thin, cw, 2 * thin), th().accent),
            CursorShape::Hidden => {}
            _ => {
                self.cv.fill(r, th().accent);
                // The letter under the cursor.
                let (mut at, cols) = (0, self.cols());
                let col = ((x - self.area.x - self.f.s(SIDE)) / cw) as f32;
                for l in &b.live {
                    let n = l.rows(cols);
                    if live_row < at + n {
                        let part = l.row(cols, live_row - at);
                        let i = l.at(part.clone(), col, false);
                        if let Some(c) = l.text[i..part.end].chars().next().filter(|c| *c != ' ') {
                            self.f.cell(&mut self.cv, Font::Mono, c, x, y, width(c).max(1) as i32, th().on_accent);
                        }
                        break;
                    }
                    at += n;
                }
            }
        }
    }

    fn draw_error(&mut self) {
        let Some(e) = self.tabs[self.at].error.clone() else { return };
        let (side, ch) = (self.area.x + self.f.s(SIDE), self.f.ch);
        let l = Line::new(&e, Style { fg: Col::rgb(th().red), ..Default::default() });
        let cols = self.cols();
        let n = l.rows(cols) as i32;
        let y = self.area.b() - n * ch - self.f.s(10.0);
        self.cv.fill(Rect::new(self.area.x, y - self.f.s(6.0), self.area.w, self.area.b() - y + self.f.s(6.0)), th().fail);
        for k in 0..n {
            row(&mut self.cv, &mut self.f, &l, l.row(cols, k as usize), side, y + k * ch, &Over { back: th().fail, ..Default::default() });
        }
    }

    // ---- input box ----

    /// Draws the input box at the bottom and returns its top.
    fn draw_edit(&mut self, top: i32) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let v = self.view;
        // Left and right edge of the pane, and its lower end.
        let (left, w, h, ch, side) = (v.x, v.r(), v.b(), self.f.ch, v.x + s(SIDE));
        let cols = self.edit_cols();
        let t = &self.tabs[self.at];
        let ed = t.ed.clone();
        let rows = ed.rows(cols);
        let (crow, ccol) = ed.spot(cols, ed.cur);
        let most = ((h - top) / 2 / ch).max(3);
        let shown = (rows.len() as i32).min(most);
        let first = (crow as i32 - shown + 1).max(self.edit_top.min(crow as i32)).clamp(0, rows.len() as i32 - shown);
        let shots = if t.shots.is_empty() { 0 } else { s(48.0) + s(10.0) };
        let size = self.f.size * 0.93;
        let chip = s(24.0).max(s(size * 1.7));
        let box_h = s(12.0) + chip + s(8.0) + shots + shown * ch + s(12.0);
        let y0 = h - box_h;
        self.cv.fill(Rect::new(left, y0, v.w, s(1.0).max(1)), th().line);
        self.hits.push((Rect::new(left, y0, v.w, box_h), Hit::Edit));
        self.edit_top = first;

        // Chips: server, folder, branch with changed files, Python environment.
        let (mut x, mut y) = (side, y0 + s(12.0));
        let danger = self.important(self.at);
        let changed = t.changed.as_ref().map(|c| c.1).filter(|n| *n > 0);
        let chips = t.ses.as_ref().map(|s| { let sc = s.lock(); (sc.host().cloned(), sc.short(&sc.dir), sc.branch.clone(), sc.env.clone()) });
        let (host, dir, branch, env) = chips.unwrap_or((None, t.dir.replace(&*crate::store::home().to_string_lossy(), "~"), String::new(), String::new()));
        let all = if self.casting() { format!("runs in {} panes", self.panes().len()) } else { String::new() };
        for (icon, text, more, colour) in [('\u{E789}', all, String::new(), th().orange), (SERVER_ICON, host.unwrap_or_default(), String::new(), if danger { th().red } else { th().accent }), ('\u{E8B7}', dir, String::new(), th().blue), ('\u{E0A0}', branch, changed.map_or(String::new(), |n| format!("  ±{n}")), th().green), ('\u{E943}', env, String::new(), th().yellow)] {
            if text.is_empty() || x > w - s(SIDE) - s(60.0) {
                continue;
            }
            let text = self.f.fit(Font::Ui, size, &text, (w - s(SIDE) - x - s(60.0)) as f32);
            let tw = self.f.width(Font::Ui, size, &text) + self.f.width(Font::Ui, size, &more);
            let r = Rect::new(x, y, s(40.0) + tw.ceil() as i32, chip);
            self.cv.round(r, s(4.0), th().card);
            self.cv.ring(r, s(4.0), s(1.0).max(1), if danger && icon == SERVER_ICON { th().red } else { th().edge });
            if icon == '\u{E0A0}' {
                self.put(Font::Mono, size, "\u{E0A0}", x + s(11.0), r, colour);
            } else {
                self.icon(icon, 13.0, Rect::new(x + s(8.0), y, s(16.0), chip), colour);
            }
            let end = self.put(Font::Ui, size, &text, x + s(30.0), r, if danger && icon == SERVER_ICON { th().red } else { th().text });
            self.put(Font::Ui, size, &more, end, r, th().grey);
            x += r.w + s(8.0);
        }
        // Plus icon on a server: uploads into the folder shown beside it. The mouse brings out what it does.
        if let Some(mark) = self.upload_mark() {
            let over = self.hover == Some(Hit::Upload) && self.dlg.is_empty() && self.pop.is_none();
            let (icon, text) = match (mark, over) {
                (None, false) => ('\u{E710}', String::new()),
                (None, true) => ('\u{E710}', "Upload files".into()),
                (Some(p), false) => ('\u{E898}', format!("{p}%")),
                (Some(_), true) => ('\u{E711}', "Stop upload".into()),
            };
            let wide = if text.is_empty() { chip } else { s(40.0) + self.f.width(Font::Ui, size, &text).ceil() as i32 };
            let x = x.min(w - s(SIDE) - wide);
            let r = Rect::new(x, y, wide, chip);
            self.cv.round(r, s(4.0), if over { th().active } else { th().card });
            self.cv.ring(r, s(4.0), s(1.0).max(1), th().edge);
            self.icon(icon, 13.0, if text.is_empty() { r } else { Rect::new(x + s(8.0), y, s(16.0), chip) }, if over { th().white } else { th().accent });
            self.put(Font::Ui, size, &text, x + s(30.0), r, th().text);
            self.hits.push((r, Hit::Upload));
        }
        // The kind of shell, where nothing else needs the room.
        let shell = if self.tabs[self.at].server.is_some() { String::new() } else { self.tabs[self.at].kind.name().to_string() };
        let sw = self.f.width(Font::Ui, SMALL, &shell).ceil() as i32;
        if x + sw + s(24.0) < w - s(SIDE) {
            self.put(Font::Ui, SMALL, &shell, w - s(SIDE) - sw, Rect::new(0, y, 0, chip), th().faint);
        }
        y += chip + s(8.0);

        if shots > 0 {
            let mut x = side;
            for i in 0..self.tabs[self.at].shots.len() {
                let p = &self.tabs[self.at].shots[i];
                let name = std::path::Path::new(&p.path).file_name().map_or(String::new(), |n| n.to_string_lossy().into());
                let r = Rect::new(x, y, s(5.0) + p.image.w + s(10.0) + self.f.width(Font::Ui, 12.0, &name) as i32 + s(32.0), s(48.0));
                self.cv.round(r, s(6.0), th().card);
                self.cv.ring(r, s(6.0), s(1.0).max(1), th().edge);
                self.cv.image(x + s(6.0), y + (r.h - p.image.h) / 2, &p.image);
                let tx = x + s(6.0) + p.image.w + s(10.0);
                let base = self.f.mid(Font::Ui, 12.0, y, r.h);
                self.f.text(&mut self.cv, Font::Ui, 12.0, tx as f32, base, &name, th().grey);
                let b = Rect::new(r.r() - s(26.0), y + (r.h - s(20.0)) / 2, s(20.0), s(20.0));
                let c = if self.over(b) { th().white } else { th().grey };
                self.icon('\u{E711}', 9.0, b, c);
                self.hits.push((b, Hit::DropShot(i)));
                x += r.w + s(8.0);
            }
            y += shots;
        }

        self.edit = Rect::new(side, y, v.w - 2 * s(SIDE), shown * ch);
        let hint = self.tabs[self.at].hint.clone();
        let queue = self.tabs[self.at].queue.clone();
        let colour = colours(&ed.text);
        let sel = ed.sel();
        let selected = mix(th().back, th().accent, 100);
        for (k, r) in rows.iter().enumerate().skip(first as usize).take(shown as usize) {
            let yy = y + (k as i32 - first) * ch;
            let mut x = side;
            for (i, c) in ed.text[r.clone()].char_indices() {
                let b = r.start + i;
                let n = if c == '\t' { 1 } else { width(c) as i32 };
                if sel.contains(&b) {
                    self.cv.fill(Rect::new(x, yy, n * self.f.cw, ch), selected);
                }
                if !c.is_whitespace() {
                    let col = colour[colour.partition_point(|p| p.0 <= b).min(colour.len() - 1)].1;
                    let x = if n == 0 { x - self.f.cw } else { x };
                    self.f.cell(&mut self.cv, Font::Mono, c, x, yy, n, col);
                }
                x += n * self.f.cw;
            }
            if k + 1 == rows.len() && !hint.is_empty() {
                let room = ((w - s(SIDE) - x) / self.f.cw).max(0) as usize;
                let short: String = hint.chars().take(room).collect();
                mono(&mut self.cv, &mut self.f, Font::Mono, &short, x, yy, th().faint);
            }
        }
        if ed.text.is_empty()
            && let Some(q) = &queue
        {
            let q = format!("{}  waits for the shell", q.lines().next().unwrap_or(""));
            let x = side + self.f.cw;
            mono(&mut self.cv, &mut self.f, Font::Mono, &q, x, y, th().faint);
        }
        let (cx, cy) = (side + ccol as i32 * self.f.cw, y + (crow as i32 - first) * ch);
        self.caret = (cx, cy);
        if !self.compose.is_empty() {
            let c = self.compose.clone();
            let end = mono(&mut self.cv, &mut self.f, Font::Mono, &c, cx, cy, th().white);
            self.cv.fill(Rect::new(cx, cy + ch - s(2.0), end - cx, s(1.0).max(1)), th().accent);
        }
        let typing = self.dlg.is_empty() && self.pop.is_none() && self.palette.is_none() && self.rename.is_none() && self.tabs[self.at].find.is_none();
        let c = if self.front && typing { th().accent } else { th().edge };
        match self.cfg.cursor.as_str() {
            "underline" => self.cv.fill(Rect::new(cx, cy + ch - s(2.0), self.f.cw, s(2.0)), c),
            "block" => {
                self.cv.fill(Rect::new(cx, cy, self.f.cw, ch), c);
                if let Some(l) = ed.text[ed.cur..].chars().next().filter(|l| !l.is_whitespace()) {
                    self.f.cell(&mut self.cv, Font::Mono, l, cx, cy, width(l).max(1) as i32, if self.front && typing { th().on_accent } else { th().text });
                }
            }
            _ => self.cv.fill(Rect::new(cx, cy, s(2.0), ch), c),
        }
        y0
    }

    /// One-line text field. Keeps the cursor in view.
    pub fn field(&mut self, ed: &crate::editor::Editor, r: Rect, size: f32, font: Font, dots: bool, focus: bool) {
        let show = |t: &str| if dots { "●".repeat(t.chars().count()) } else { t.to_string() };
        let before = self.f.width(font, size, &show(&ed.text[..ed.cur]));
        let shift = (before - (r.w - self.f.s(4.0)) as f32).max(0.0);
        let x = r.x as f32 - shift;
        let base = self.f.mid(font, size, r.y, r.h);
        let sel = ed.sel();
        let (a, b) = (self.f.width(font, size, &show(&ed.text[..sel.start])), self.f.width(font, size, &show(&ed.text[..sel.end])));
        let f = &mut self.f;
        self.cv.within(r, |cv| {
            if focus && b > a {
                cv.fill(Rect::new((x + a) as i32, r.y, (b - a).ceil() as i32, r.h), mix(th().back, th().accent, 100));
            }
            f.text(cv, font, size, x, base, &show(&ed.text), th().white);
            if focus {
                cv.fill(Rect::new((x + before) as i32, r.y + r.h / 8, f.s(2.0).max(1), r.h * 3 / 4), th().accent);
            }
        });
    }

    // ---- on top ----

    fn draw_find(&mut self) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let Some(f) = &self.tabs[self.at].find else { return };
        let (ed, n, at) = (f.ed.clone(), f.hits.len(), f.at);
        let r = Rect::new((self.view.r() - s(16.0) - s(384.0)).max(self.view.x), self.area.y + s(8.0), s(384.0), s(44.0));
        self.float(r);
        self.hits.push((r, Hit::Nothing));
        self.icon('\u{E721}', 14.0, Rect::new(r.x + s(12.0), r.y, s(16.0), r.h), th().grey);
        let field = Rect::new(r.x + s(36.0), r.y + s(8.0), s(172.0), s(28.0));
        if ed.text.is_empty() {
            self.put(Font::Ui, BODY, "Find in output", field.x + s(4.0), field, th().faint);
        }
        self.field(&ed, field, BODY, Font::Ui, false, true);
        self.hits.push((field, Hit::FindField));
        let t = if ed.text.is_empty() { String::new() } else if n == 0 { "No match".into() } else { format!("{} of {}", at + 1, if n >= 10_000 { "10000+".into() } else { n.to_string() }) };
        let x = r.x + s(280.0) - self.f.width(Font::Ui, SMALL, &t).ceil() as i32;
        self.put(Font::Ui, SMALL, &t, x, r, th().grey);
        for (i, (icon, hit)) in [('\u{E70E}', Hit::FindNext(true)), ('\u{E70D}', Hit::FindNext(false)), ('\u{E711}', Hit::FindClose)].into_iter().enumerate() {
            self.tool(icon, 10.0, Rect::new(r.x + s(288.0) + i as i32 * s(30.0), r.y + s(8.0), s(28.0), s(28.0)), false, hit);
        }
    }

    fn draw_note(&mut self) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let Some((t, _)) = &self.note else { return };
        let t = self.f.fit(Font::Ui, BODY, &t.clone(), (self.cv.w - s(80.0)) as f32);
        let w = self.f.width(Font::Ui, BODY, &t).ceil() as i32 + s(32.0);
        // At the top: new output and the input box are at the bottom.
        let r = Rect::new((self.cv.w - w) / 2, s(TITLE) + s(12.0), w, s(40.0));
        self.float(r);
        self.put(Font::Ui, BODY, &t, r.x + s(16.0), r, th().text);
    }

    /// `Tab` menu above the input box: entries on the left, description of the selected one on the right.
    fn draw_menu(&mut self) {
        const SIZE: f32 = 13.0;
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let Some(mut m) = self.tabs[self.at].menu.take() else { return };
        let (ih, line, left) = (s(28.0), s(18.0), self.view.x + s(36.0));
        let letter = self.f.width(Font::Mono, SIZE, "0");
        // With a description there is always room for three rows, so that it can be read.
        let room = self.view.r() - left - s(SIDE);
        let long = m.items.iter().map(|i| i.label.chars().count()).max().unwrap_or(0) as f32 * letter;
        let side = !m.past && room > s(420.0) && m.items.iter().any(|i| !i.note.is_empty());
        let list = (long as i32 + s(60.0)).clamp(s(200.0), if m.past { s(720.0) } else if side { s(340.0).min(room - s(230.0)) } else { s(486.0) }.min(room).max(s(200.0)));
        let n = m.items.len().min(((self.area.h - s(20.0)) / ih).clamp(0, 8) as usize);
        if m.shown() && n > 0 && self.edit.h > 0 {
            m.seen = true;
            m.top = m.top.min(m.sel).max((m.sel + 1).saturating_sub(n)).min(m.items.len() - n);
            let rows = if side { n.max(3) } else { n } as i32;
            let h = rows * ih + s(8.0);
            let r = Rect::new(left, self.area.b() - s(8.0) - h, list + if side { s(304.0).min(room - list) } else { 0 }, h);
            self.float(r);
            self.hits.push((r, Hit::Menu));
            let typed = crate::complete::tail(&m.typed).to_ascii_lowercase();
            for i in 0..n {
                let item = &m.items[m.top + i];
                let on = m.top + i == m.sel;
                let b = Rect::new(r.x + s(4.0), r.y + s(4.0) + i as i32 * ih, list - s(8.0), ih);
                if on {
                    self.cv.round(b, s(4.0), th().picked);
                }
                let icon = match item.kind { Sort::Command if m.past => '\u{E81C}', Sort::Command => '\u{E756}', Sort::Flag => '\u{E7C1}', Sort::Value => '\u{E8EC}', Sort::Folder => '\u{E8B7}', Sort::File => '\u{E8A5}' };
                let (place, colour) = (Rect::new(b.x + s(8.0), b.y, s(16.0), ih), if on { th().white } else { th().grey });
                if item.kind == Sort::Value && item.note.ends_with("branch") {
                    self.put(Font::Mono, SIZE, "\u{E0A0}", place.x + s(4.0), b, colour);
                } else {
                    self.icon(icon, 13.0, place, colour);
                }
                // The typed letters stand out.
                let label = self.f.fit(Font::Mono, SIZE, &item.label, (list - s(52.0)) as f32);
                let small = label.to_ascii_lowercase();
                let at = small.find(&typed).filter(|_| !typed.is_empty()).map_or(0..0, |a| a..a + typed.len());
                let base = self.f.mid(Font::Mono, SIZE, b.y, ih);
                let mut x = (b.x + s(32.0)) as f32;
                for (part, font, colour) in [(&label[..at.start], Font::Mono, th().text), (&label[at.clone()], Font::Bold, if on { th().white } else { th().accent }), (&label[at.end..], Font::Mono, if on { th().white } else { th().text })] {
                    x = self.f.text(&mut self.cv, font, SIZE, x, base, part, colour);
                }
                self.hits.push((b, Hit::Choice(m.top + i)));
            }
            if m.items.len() > n {
                let track = n as i32 * ih;
                let t = (track * n as i32 / m.items.len() as i32).max(s(16.0));
                let y = r.y + s(4.0) + (track - t) * m.top as i32 / (m.items.len() - n) as i32;
                self.cv.round(Rect::new(r.x + list - s(4.0), y, s(3.0), t), s(1.5), th().edge);
            }
            if side {
                let x = r.x + list;
                self.cv.fill(Rect::new(x, r.y + s(1.0), s(1.0).max(1), h - s(2.0)), th().line);
                let (item, wide) = (&m.items[m.sel], r.r() - x - s(28.0));
                let name = self.f.fit(Font::Bold, SIZE, &item.label, wide as f32);
                self.put(Font::Bold, SIZE, &name, x + s(16.0), Rect::new(x, r.y + s(6.0), wide, ih), th().white);
                let mut y = r.y + s(6.0) + ih;
                let note = self.wrap(Font::Ui, SIZE, &item.note, wide);
                let fit = ((r.b() - s(6.0) - y) / line).max(0) as usize;
                for (i, l) in note.iter().take(fit).enumerate() {
                    let cut = i + 1 == fit && note.len() > fit;
                    let l = self.f.fit(Font::Ui, SIZE, &if cut { format!("{l} {}", note[i + 1]) } else { l.clone() }, wide as f32);
                    self.put(Font::Ui, SIZE, &l, x + s(16.0), Rect::new(x, y, wide, line), th().grey);
                    y += line;
                }
            }
        }
        self.tabs[self.at].menu = Some(m);
    }

    fn draw_pop(&mut self) {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let Some(p) = &self.pop else { return };
        let keys = |a: &Act| if let Act::Do(id) = a { crate::settings::pretty(&crate::action::keys_of(&self.cfg, id)) } else { String::new() };
        let (at, sel, items): (_, _, Vec<(char, String, String)>) = (p.at, p.sel, p.items.iter().map(|i| (i.0, i.1.clone(), keys(&i.2))).collect());
        let wide = items.iter().map(|i| self.f.width(Font::Ui, BODY, &i.1) as i32).max().unwrap_or(0);
        let more = items.iter().map(|i| self.f.width(Font::Ui, SMALL, &i.2) as i32).max().unwrap_or(0);
        let (w, ih) = ((wide + s(64.0) + if more > 0 { more + s(24.0) } else { 0 }).max(s(168.0)), s(32.0));
        let h = ih * items.len() as i32 + s(8.0);
        let r = Rect::new(at.0.min(self.cv.w - w - s(8.0)).max(s(8.0)), if at.1 + h > self.cv.h { (at.1 - h).max(0) } else { at.1 }, w, h);
        self.float(r);
        for (i, (icon, t, keys)) in items.into_iter().enumerate() {
            let b = Rect::new(r.x + s(4.0), r.y + s(4.0) + i as i32 * ih, w - s(8.0), ih);
            let on = sel == Some(i);
            if on {
                self.cv.round(b, s(4.0), th().picked);
            }
            self.icon(icon, 14.0, Rect::new(b.x + s(10.0), b.y, s(16.0), ih), if on { th().white } else { th().grey });
            self.put(Font::Ui, BODY, &t, b.x + s(38.0), b, if on { th().white } else { th().text });
            let kw = self.f.width(Font::Ui, SMALL, &keys).ceil() as i32;
            self.put(Font::Ui, SMALL, &keys, b.r() - s(12.0) - kw, b, th().grey);
            self.hits.push((b, Hit::Item(i)));
        }
    }

    fn draw_dialog(&mut self) {
        for i in 0..self.dlg.len() {
            let d = self.dlg.remove(i);
            // Only the last one reacts to the mouse.
            self.hits.clear();
            self.draw_one(&d);
            self.dlg.insert(i, d);
        }
    }

    fn draw_one(&mut self, d: &Dialog) {
        const CODE: f32 = 13.0;
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let all = Rect::new(0, 0, self.cv.w, self.cv.h);
        self.cv.tint(all, th().back, 150);
        let w = s(488.0).min(self.cv.w - s(24.0));
        let (inner, column) = (w - s(48.0), if d.fields.is_empty() { 0 } else { s(120.0) });
        // Lines that start with a tab are commands and names of files.
        let mut text: Vec<(bool, String)> = vec![];
        for l in d.text.lines() {
            match l.strip_prefix('\t') {
                Some(c) => text.extend(self.wrap(Font::Mono, CODE, c, inner - s(24.0)).into_iter().map(|l| (true, l))),
                None => text.extend(self.wrap(Font::Ui, BODY, l, inner).into_iter().map(|l| (false, l))),
            }
        }
        let said = d.said.as_ref().map_or(vec![], |(_, t)| self.wrap(Font::Ui, BODY, t, inner - s(24.0)));
        let parts = d.parts();
        let line = s(20.0);
        let tall = |(code, l): &(bool, String)| if l.is_empty() && !code { s(10.0) } else { line };
        let boxes = text.iter().enumerate().filter(|(i, l)| l.0 && (*i == 0 || !text[i - 1].0)).count() as i32;
        let rows = parts.iter().filter(|p| matches!(p, Part::Field(_) | Part::Switch | Part::Keep)).count() as i32;
        let hint = d.key == Some(false);
        let body = if text.is_empty() { 0 } else { text.iter().map(tall).sum::<i32>() + boxes * s(20.0) + s(16.0) };
        let h = s(24.0) + s(28.0) + s(12.0) + body + rows * s(40.0) + if hint { s(20.0) } else { 0 } + if said.is_empty() { 0 } else { said.len() as i32 * line + s(12.0) } + s(8.0) + s(32.0) + s(24.0);
        let r = Rect::new((self.cv.w - w) / 2, ((self.cv.h - h) / 2).max(0), w, h);
        self.float(r);
        let left = r.x + s(24.0);
        let mut y = r.y + s(24.0);
        let title = self.f.fit(Font::Strong, 20.0, &d.title, inner as f32);
        self.put(Font::Strong, 20.0, &title, left, Rect::new(left, y, inner, s(28.0)), th().white);
        y += s(40.0);
        let mut i = 0;
        while i < text.len() {
            if text[i].0 {
                let n = text[i..].iter().take_while(|l| l.0).count();
                let b = Rect::new(left, y, inner, n as i32 * line + s(16.0));
                self.cv.round(b, s(4.0), th().back);
                self.cv.ring(b, s(4.0), s(1.0).max(1), th().line);
                for (k, l) in text[i..i + n].iter().enumerate() {
                    self.put(Font::Mono, CODE, &l.1, left + s(12.0), Rect::new(left, y + s(8.0) + k as i32 * line, inner, line), th().text);
                }
                y += b.h + s(4.0);
                i += n;
            } else {
                self.put(Font::Ui, BODY, &text[i].1, left, Rect::new(left, y, inner, line), th().text);
                y += tall(&text[i]);
                i += 1;
            }
        }
        if !text.is_empty() {
            y += s(16.0);
        }
        for p in &parts {
            let focus = d.focus == *p;
            let edge = if focus { th().accent } else { th().edge };
            let x = left + column;
            let mut b = Rect::new(x, y, inner - column, s(32.0));
            match *p {
                Part::Field(i) => {
                    let f = &d.fields[i];
                    self.put(Font::Ui, BODY, f.label, left, b, th().grey);
                    if f.label == "Port" {
                        b.w = s(80.0);
                    } else if f.label == "Key file" {
                        b.w -= s(88.0);
                    }
                    self.cv.round(b, s(4.0), th().back);
                    self.cv.ring(b, s(4.0), s(1.0).max(1), edge);
                    self.hits.push((b, Hit::Part(*p)));
                    let mut t = Rect::new(b.x + s(12.0), b.y, b.w - s(24.0), b.h);
                    if f.label == "Password" {
                        t.w -= s(24.0);
                        let e = Rect::new(b.r() - s(32.0), b.y, s(28.0), b.h);
                        self.icon(if f.hidden { '\u{E7B3}' } else { '\u{ED1A}' }, 14.0, e, if self.over_any(e) { th().white } else { th().grey });
                        self.hits.push((e, Hit::Eye));
                    }
                    if f.ed.text.is_empty() {
                        self.put(Font::Ui, BODY, f.ghost, t.x + if focus { s(4.0) } else { 0 }, t, th().faint);
                    }
                    self.field(&f.ed, t, BODY, Font::Ui, f.hidden, focus && self.front);
                    y += s(40.0);
                    if hint && f.label == "Password" {
                        self.put(Font::Ui, SMALL, "Kept in Windows Credential Manager", x, Rect::new(x, y - s(4.0), 0, s(16.0)), th().grey);
                        y += s(20.0);
                    }
                }
                Part::Browse => {
                    let w = s(80.0);
                    let b = Rect::new(r.r() - s(24.0) - w, y - s(40.0), w, s(32.0));
                    self.button_look(b, false, self.over_any(b));
                    if focus {
                        self.cv.ring(b, s(4.0), s(2.0), th().accent);
                    }
                    let tw = self.f.width(Font::Ui, BODY, "Browse").ceil() as i32;
                    self.put(Font::Ui, BODY, "Browse", b.x + (w - tw) / 2, b, th().text);
                    self.hits.push((b, Hit::Part(*p)));
                }
                Part::Switch => {
                    self.put(Font::Ui, BODY, "Sign in with", left, b, th().grey);
                    let all = [("Password", d.key == Some(false)), ("Key file", d.key == Some(true))];
                    for (b, on) in self.segments(b.x, b, &all.map(|a| (a.0.to_string(), a.1)), focus) {
                        self.hits.push((b, if on { Hit::Nothing } else { Hit::Part(*p) }));
                    }
                    y += s(40.0);
                }
                Part::Keep => {
                    let c = Rect::new(x, y + s(6.0), s(20.0), s(20.0));
                    let on = d.keep == Some(true);
                    self.cv.round(c, s(4.0), if on { th().accent } else { th().back });
                    self.cv.ring(c, s(4.0), s(1.0).max(1), if focus { th().white } else if on { th().accent } else { th().grey });
                    if on {
                        self.icon('\u{E73E}', 12.0, c, th().on_accent);
                    }
                    let t = self.f.fit(Font::Ui, BODY, "Keep it in Windows Credential Manager", (b.w - s(28.0)) as f32);
                    self.put(Font::Ui, BODY, &t, x + s(28.0), b, th().text);
                    self.hits.push((b, Hit::Part(*p)));
                    y += s(40.0);
                }
                _ => {}
            }
        }
        if let Some((good, _)) = &d.said {
            let (icon, c) = match good { Some(true) => ('\u{E73E}', th().green), Some(false) => ('\u{E711}', th().red), None => ('\u{E895}', th().grey) };
            self.icon(icon, 14.0, Rect::new(left, y, s(16.0), line), c);
            for l in &said {
                self.put(Font::Ui, BODY, l, left + s(24.0), Rect::new(left, y, 0, line), if *good == Some(false) { th().red } else { th().text });
                y += line;
            }
            y += s(12.0);
        }
        y += s(8.0);
        if let Some(t) = d.extra {
            let w = self.press_look(t, 0, y, None, false, None);
            self.press_look(t, left + w, y, None, d.focus == Part::Extra, Some(Hit::Part(Part::Extra)));
        }
        // Red where something gets lost.
        let main = if matches!(d.ask, Ask::Run(..) | Ask::Remove(_) | Ask::Replace { .. }) { th().red } else { th().accent };
        let mut x = r.r() - s(24.0);
        for (i, t) in d.buttons.iter().enumerate().rev() {
            x -= self.press_look(t, x, y, (i + 1 == d.buttons.len()).then_some(main), d.focus == Part::Button(i), Some(Hit::Part(Part::Button(i)))) + s(8.0);
        }
    }

    /// Puts the cursor of a dialog field where the user clicked.
    pub fn click_field(&mut self, i: usize, x: i32, clicks: u8) {
        let Some(d) = self.dlg.last_mut() else { return };
        let f = &mut d.fields[i];
        if clicks > 1 {
            return f.ed.all();
        }
        let (mut at, mut left) = (0, (x - self.f.s(12.0)) as f32);
        for (b, c) in f.ed.text.char_indices() {
            let w = self.f.width(Font::Ui, BODY, if f.hidden { "●" } else { &f.ed.text[b..b + c.len_utf8()] });
            if left < w / 2.0 {
                break;
            }
            left -= w;
            at = b + c.len_utf8();
        }
        f.ed.go(at, false);
    }

    /// Button of a dialog whose right edge is at `right`. Returns its width. Without `hit` it is only measured.
    fn press_look(&mut self, t: &str, right: i32, y: i32, main: Option<Rgb>, focus: bool, hit: Option<Hit>) -> i32 {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let tw = self.f.width(Font::Ui, BODY, t).ceil() as i32;
        let w = (tw + s(24.0)).max(s(96.0));
        let Some(hit) = hit else { return w };
        let r = Rect::new(right - w, y, w, s(32.0));
        self.button_in(r, main, self.over_any(r));
        if focus {
            // Two rings, so that the focus can be seen on every colour.
            self.cv.ring(r, s(4.0), s(2.0), th().white);
            self.cv.ring(r.inset(s(2.0)), s(2.0), s(1.0).max(1), th().back);
        }
        self.put(Font::Ui, BODY, t, r.x + (w - tw) / 2, r, main.map_or(th().text, on));
        self.hits.push((r, hit));
        w
    }

    /// Some choices side by side in one frame, from `x` on. Returns the place of each, and whether it is chosen.
    pub fn segments(&mut self, x: i32, r: Rect, all: &[(String, bool)], focus: bool) -> Vec<(Rect, bool)> {
        let k = self.f.scale;
        let s = move |v: f32| (v * k).round() as i32;
        let sizes: Vec<i32> = all.iter().map(|a| self.segment(&a.0)).collect();
        let whole = Rect::new(x, r.y, sizes.iter().sum::<i32>() + s(4.0), r.h);
        self.cv.round(whole, s(4.0), th().back);
        self.cv.ring(whole, s(4.0), s(1.0).max(1), if focus { th().accent } else { th().edge });
        let mut x = x + s(2.0);
        let mut out = vec![];
        for ((t, on), w) in all.iter().zip(sizes) {
            let b = Rect::new(x, r.y + s(2.0), w, r.h - s(4.0));
            let over = self.over_any(b);
            if *on {
                self.cv.round(b, s(3.0), th().edge);
            }
            let tw = w - s(24.0);
            self.put(Font::Ui, BODY, t, b.x + (w - tw) / 2, b, if *on || over { th().white } else { th().grey });
            out.push((b, *on));
            x += w;
        }
        out
    }

    /// Width of one choice in `segments`.
    pub fn segment(&mut self, t: &str) -> i32 {
        self.f.width(Font::Ui, BODY, t).ceil() as i32 + self.f.s(24.0)
    }

    pub fn over_any(&self, r: Rect) -> bool {
        r.has(self.mouse.0, self.mouse.1)
    }
}

/// Breaks text between words.
pub fn words(t: &str, cols: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in t.split(' ') {
        let l = out.last_mut().unwrap();
        if !l.is_empty() && l.chars().count() + 1 + w.chars().count() > cols {
            out.push(w.into());
        } else {
            if !l.is_empty() {
                l.push(' ');
            }
            l.push_str(w);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_a_command() {
        let c = |t: &str| colours(t).into_iter().map(|(_, c)| c).collect::<Vec<_>>();
        assert_eq!(c("git commit -m \"a b\" | wc"), [th().green, th().text, th().blue, th().text, th().yellow, th().text, th().grey, th().text, th().green]);
        assert_eq!(colours("git -m").last().unwrap().0, 6);
        assert_eq!(c("python x.png"), [th().green, th().text, th().yellow]);
        assert!(colours("").is_empty());
    }

    #[test]
    fn times() {
        assert_eq!(took(Duration::from_millis(31)), "31 ms");
        assert_eq!(took(Duration::from_millis(2340)), "2.3 s");
        assert_eq!(took(Duration::from_secs(64)), "1m 4s");
        assert_eq!(took(Duration::from_secs(7300)), "2h 1m");
    }
}
