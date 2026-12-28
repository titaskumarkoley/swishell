//! Windows notifications, and what programs report about their work.

use crate::app::Mark;
use windows::{
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::PCWSTR,
};

/// Message to the window when the user clicks a notification.
pub const CLICKED: u32 = WM_APP + 2;

/// What a message from a program means. `again`: only a reminder of something that was already told.
#[derive(Debug, PartialEq)]
pub struct Said {
    pub mark: Mark,
    pub title: String,
    pub text: String,
    pub again: bool,
}

/// Reads a title and a text. Some texts also say which sign the tab gets, see `docs/notifications.md`.
pub fn read(note: &str) -> Option<Said> {
    let (title, text) = note.split_once(';').unwrap_or((note, ""));
    let (title, text) = (title.trim(), text.trim());
    if title.is_empty() {
        return None;
    }
    let (mark, again, said) = match text {
        "Done" => (Mark::Done, false, "is done"),
        "Needs your permission" => (Mark::Needs, false, "needs your permission"),
        "Has a question" => (Mark::Needs, false, "has a question"),
        "Waits for you" => (Mark::Needs, true, "waits for you"),
        "Stopped with an error" => (Mark::Needs, false, "stopped with an error"),
        _ => return Some(Said { mark: Mark::Dot, title: title.into(), text: text.into(), again: false }),
    };
    Some(Said { mark, title: format!("{title} {said}"), text: String::new(), again })
}

/// Fills a fixed text field and ends it with 0. Text that is too long ends with "…".
fn fill(to: &mut [u16], t: &str) {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut n = 0;
    for c in t.chars().filter(|c| !c.is_control()) {
        let mut b = [0; 2];
        let u = c.encode_utf16(&mut b);
        if n + u.len() + 2 > to.len() {
            to[n] = '…' as u16;
            n += 1;
            break;
        }
        to[n..n + u.len()].copy_from_slice(u);
        n += u.len();
    }
    to[n] = 0;
}

fn data(w: HWND, id: u32) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: w, uID: id, ..Default::default() }
}

/// Shows a notification for a tab. The tab's number comes back with `CLICKED`.
pub fn show(w: HWND, tab: u32, title: &str, text: &str) {
    unsafe {
        let load = |n| GetModuleHandleW(None).and_then(|i| LoadImageW(Some(i.into()), PCWSTR(1 as _), IMAGE_ICON, n, n, LR_SHARED)).map_or(HICON::default(), |h| HICON(h.0));
        // Windows wants an icon next to the clock for each notification. This one is hidden.
        let mut n = data(w, tab);
        n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_STATE;
        (n.uCallbackMessage, n.hIcon, n.dwState, n.dwStateMask) = (CLICKED, load(16), NIS_HIDDEN, NIS_HIDDEN);
        if Shell_NotifyIconW(NIM_ADD, &n).as_bool() {
            n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &n);
        }
        n.uFlags = NIF_INFO;
        (n.dwInfoFlags, n.hBalloonIcon) = (NIIF_USER | NIIF_LARGE_ICON, load(256));
        fill(&mut n.szInfoTitle, title);
        // Windows shows nothing without a text.
        fill(&mut n.szInfo, if text.trim().is_empty() { "Click to open the tab." } else { text });
        let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
    }
}

/// Removes the hidden icon of a tab.
pub fn forget(w: HWND, tab: u32) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(w, tab)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_messages() {
        let r = |t: &str| read(t).unwrap();
        assert_eq!(r("Tests;Done"), Said { mark: Mark::Done, title: "Tests is done".into(), text: String::new(), again: false });
        assert!(r("Agent;Waits for you").again && r("Agent;Has a question").mark == Mark::Needs);
        assert_eq!(r("Build;ready; 3 warnings"), Said { mark: Mark::Dot, title: "Build".into(), text: "ready; 3 warnings".into(), again: false });
        assert_eq!((r("Hello").title.as_str(), read(" ;x")), ("Hello", None));
    }

    #[test]
    fn fits_text_into_fields() {
        let mut b = [1u16; 8];
        fill(&mut b, "ab\r\n  c\x07");
        assert_eq!(b[..5], [97, 98, 32, 99, 0]);
        fill(&mut b, "abcdefghij");
        assert_eq!(String::from_utf16_lossy(&b), "abcdef…\0");
    }
}
