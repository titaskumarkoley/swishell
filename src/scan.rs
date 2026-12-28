//! Finds Swishell's own markers in a stream of terminal output. Everything else passes through in order.

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Found<'a> {
    /// For the terminal emulation.
    Text(&'a [u8]),
    /// `OSC 133`: where commands begin and end, and answers from the shell.
    Mark(&'a str),
    /// `OSC 777` or `OSC 9`: a message from a program, as title and text with a `;` between them.
    Note(&'a str),
    /// `OSC 9;4`: progress. State (0 off, 1 normal, 2 failed, 3 unknown length, 4 paused) and percent.
    Progress(u8, u8),
    /// Windows' own key format is wanted (mode 9001).
    Keys(bool),
    /// Focus changes are wanted (mode 1004).
    Focus(bool),
    /// The program erased its history or reset the terminal.
    Wipe,
}

enum Look<'a> {
    Skip(usize),
    More,
    /// Length, what it is, and whether the terminal emulation should see it too.
    Hit(usize, Found<'a>, bool),
}

/// No marker is longer than this. Longer ones are damaged and pass through as text.
const LONGEST: usize = 4 << 20;

fn look(b: &[u8]) -> Look<'_> {
    let Some(kind) = b.get(1) else { return Look::More };
    let rest = &b[1..];
    // `Some(true)`: starts with `p`. `Some(false)`: could still become `p`.
    let starts = |p: &[u8]| if rest.starts_with(p) { Some(true) } else if p.starts_with(rest) { Some(false) } else { None };
    match kind {
        b'c' => Look::Hit(2, Found::Wipe, true),
        b'[' => {
            for (p, f, pass) in [(&b"[3J"[..], Found::Wipe, true), (b"[?9001h", Found::Keys(true), false), (b"[?9001l", Found::Keys(false), false), (b"[?1004h", Found::Focus(true), true), (b"[?1004l", Found::Focus(false), true)] {
                match starts(p) {
                    Some(true) => return Look::Hit(1 + p.len(), f, pass),
                    Some(false) => return Look::More,
                    None => {}
                }
            }
            Look::Skip(2)
        }
        b']' | b'P' => {
            for p in [&b"]133;"[..], b"]777;notify;", b"]9;"] {
                match starts(p) {
                    Some(true) => {
                        let body = &b[1 + p.len()..];
                        let Some(end) = body.iter().position(|c| matches!(c, 7 | 27)) else {
                            return if b.len() > LONGEST { Look::Skip(2) } else { Look::More };
                        };
                        let len = 1 + p.len() + end + 1;
                        let tail = match (body[end], body.get(end + 1)) {
                            (27, None) => return Look::More,
                            (27, Some(b'\\')) => 1,
                            // Cut off by another sequence.
                            (27, _) => return Look::Skip(2),
                            _ => 0,
                        };
                        let Ok(text) = std::str::from_utf8(&body[..end]) else { return Look::Skip(2) };
                        let f = match p[1] {
                            b'1' => Found::Mark(text),
                            b'7' => Found::Note(text),
                            _ => match text.strip_prefix("4;") {
                                Some(t) => {
                                    let mut n = t.split(';').map(|n| n.trim().parse().unwrap_or(0));
                                    Found::Progress(n.next().unwrap_or(0), n.next().unwrap_or(0).min(100))
                                }
                                // Other numbers have a meaning of their own that Swishell does not need.
                                None if text.split_once(';').is_some_and(|(n, _)| n.parse::<u8>().is_ok()) => return Look::Skip(2),
                                None => Found::Note(text),
                            },
                        };
                        return Look::Hit(len + tail, f, false);
                    }
                    Some(false) => return Look::More,
                    None => {}
                }
            }
            Look::Skip(2)
        }
        _ => Look::Skip(1),
    }
}

/// Keeps the beginning of a sequence that is not complete yet.
#[derive(Default)]
pub struct Scan(Vec<u8>);

impl Scan {
    pub fn feed(&mut self, data: &[u8], mut f: impl FnMut(Found)) {
        let joined;
        let b = if self.0.is_empty() {
            data
        } else {
            self.0.extend_from_slice(data);
            joined = std::mem::take(&mut self.0);
            &joined[..]
        };
        let (mut start, mut i) = (0, 0);
        while let Some(p) = b[i..].iter().position(|c| *c == 27) {
            let p = i + p;
            match look(&b[p..]) {
                Look::Skip(n) => i = p + n,
                Look::More => {
                    if p > start {
                        f(Found::Text(&b[start..p]));
                    }
                    self.0 = b[p..].to_vec();
                    return;
                }
                Look::Hit(n, hit, pass) => {
                    let end = if pass { p + n } else { p };
                    if end > start {
                        f(Found::Text(&b[start..end]));
                    }
                    f(hit);
                    start = p + n;
                    i = start;
                }
            }
        }
        if b.len() > start {
            f(Found::Text(&b[start..]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(parts: &[&[u8]]) -> (Vec<u8>, Vec<String>) {
        let (mut s, mut text, mut hits) = (Scan::default(), vec![], vec![]);
        for p in parts {
            s.feed(p, |f| match f {
                // Remember where in the text each marker came.
                Found::Text(t) => text.extend_from_slice(t),
                other => hits.push(format!("{}@{}", format!("{other:?}"), text.len())),
            });
        }
        (text, hits)
    }

    #[test]
    fn same_result_wherever_the_stream_is_cut() {
        let s: &[u8] = b"a\x1b[31mred\x1b]133;C;s1\x07out\x1b[3J\xe2\x9c\x93\x1b]133;D;s1;0\x1b\\x\x1b]0;title\x07\x1b[?9001h\x1b[?1004h\x1bc\x1b]777;notify;Build;\xe2\x9c\x93\x07\x1b]9;4;1;40\x1b\\\x1b]9;Hello\x07z\x1b[?25l";
        let whole = run(&[s]);
        assert_eq!(whole.1, ["Mark(\"C;s1\")@9", "Wipe@16", "Mark(\"D;s1;0\")@19", "Keys(true)@30", "Focus(true)@38", "Wipe@40", "Note(\"Build;✓\")@40", "Progress(1, 40)@40", "Note(\"Hello\")@40"]);
        assert!(whole.0.ends_with(b"z\x1b[?25l") && whole.0.starts_with(b"a\x1b[31mredout\x1b[3J\xe2\x9c\x93x\x1b]0;title\x07"));
        for i in 0..=s.len() {
            assert_eq!(run(&[&s[..i], &s[i..]]), whole, "cut at {i}");
        }
        let single: Vec<&[u8]> = s.chunks(1).collect();
        assert_eq!(run(&single), whole);
    }

    #[test]
    fn passes_other_sequences() {
        for s in [&b"\x1b]1337;x\x07"[..], b"\x1b]9;9;C:\\x\x07", b"\x1bPq#0\x1b\\", b"\x1b\x1b[A", b"\x1b[?1049h\x1b[2J", b"\x1b]13;1\x07", b"\x1b]133;D\x1b[31m"] {
            assert_eq!(run(&[s]), (s.to_vec(), vec![]));
        }
    }
}
