//! Test driver: a script types, clicks and takes pictures in a hidden window. Not part of the installed build.

use crate::{
    app::{App, Ev, Post},
    keys::Key,
    session::Phase,
};
use std::{io::Write, process::{Child, Command, Stdio}, sync::{Mutex, mpsc::channel}, thread, time::{Duration, Instant}};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Moves this process to a window station of its own. Its windows, clipboard and focus are then
/// separate from what the user sees and does. Call before the first window.
pub fn apart() {
    use windows::{
        Win32::{Foundation::GENERIC_ALL, System::StationsAndDesktops::*},
        core::{PCWSTR, w},
    };
    unsafe {
        let ws = CreateWindowStationW(PCWSTR::null(), 0, GENERIC_ALL.0, None).expect("no window station");
        SetProcessWindowStation(ws).expect("cannot use the window station");
        let d = CreateDesktopW(w!("swishell"), PCWSTR::null(), None, Default::default(), GENERIC_ALL.0, None).expect("no desktop");
        SetThreadDesktop(d).expect("cannot use the desktop");
    }
}

/// Film that is being recorded: ffmpeg, start, frames so far, frames in a second.
static FILM: Mutex<Option<(Child, Instant, u64, u64)>> = Mutex::new(None);

/// Runs the script on its own thread. Every line is carried out by the window's thread.
pub fn start(file: String, post: Post) {
    thread::spawn(move || {
        let t = std::fs::read_to_string(&file).expect("cannot read the script");
        let ask = |l: &str| {
            let (tx, rx) = channel();
            post.send(Ev::Drive(l.into(), tx));
            rx.recv().unwrap_or_default()
        };
        for l in t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (cmd, rest) = l.split_once(' ').unwrap_or((l, ""));
            match cmd {
                "sleep" => thread::sleep(Duration::from_millis(rest.parse().unwrap())),
                "until" => {
                    // until <ms> <text that must appear in the state>
                    let (ms, want) = rest.split_once(' ').unwrap();
                    let start = Instant::now();
                    loop {
                        // Looking at the phase alone does not slow down what is being measured.
                        if if ["Ready", "Running"].contains(&want) { ask("phase") == want } else { ask("state").contains(want) } {
                            println!("ok    {want:?} after {} ms", start.elapsed().as_millis());
                            break;
                        }
                        if start.elapsed() > Duration::from_millis(ms.parse().unwrap()) {
                            println!("FAIL  {want:?} did not come within {ms} ms.\n{}", ask("last"));
                            break;
                        }
                        thread::sleep(Duration::from_millis(5));
                    }
                }
                "expect" | "never" => println!("{} {cmd} {rest:?}", if ask("state").contains(rest) == (cmd == "expect") { "ok   " } else { "FAIL " }),
                "clip" | "noclip" => {
                    let c = ask("getclip");
                    println!("{} {cmd} {rest:?}{}", if c.contains(&rest.replace("\\n", "\r\n")) == (cmd == "clip") { "ok   " } else { "FAIL " }, if c.contains(&rest.replace("\\n", "\r\n")) == (cmd == "clip") { String::new() } else { format!(" clipboard: {c:?}") });
                }
                "say" => println!("== {rest}"),
                "film" => {
                    // film <file.mp4> <frames in a second>: records until `cut`. Needs ffmpeg.
                    println!("{}", ask(l));
                    let post = post.clone();
                    thread::spawn(move || loop {
                        let (tx, rx) = channel();
                        post.send(Ev::Drive("frame".into(), tx));
                        if rx.recv().is_ok_and(|r| r == "end") {
                            break;
                        }
                        thread::sleep(Duration::from_millis(12));
                    });
                }
                "write" => {
                    // At the speed of a person.
                    for (i, c) in rest.chars().enumerate() {
                        ask(&if c == ' ' { "key space".into() } else { format!("type {c}") });
                        thread::sleep(Duration::from_millis([62, 48, 85, 55, 70][i % 5]));
                    }
                }
                "aim" | "glide" => {
                    // aim <n> <thing>, glide <x> <y>: moves the mouse there.
                    let pair = |t: &str| t.split_once(' ').and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?)));
                    let Some(to) = pair(&if cmd == "aim" { ask(&format!("spot {rest}")) } else { rest.into() }) else { println!("FAIL  nowhere to go: {l}"); continue };
                    let from = pair(&ask("mouse")).unwrap();
                    for i in 1..=36 {
                        let k = i as f32 / 36.0;
                        let k = k * k * (3.0 - 2.0 * k);
                        ask(&format!("move {} {}", (from.0 + (to.0 - from.0) * k) as i32, (from.1 + (to.1 - from.1) * k) as i32));
                        thread::sleep(Duration::from_millis(14));
                    }
                }
                "tap" => { let at = ask("mouse"); ask(&format!("click {at}")); }
                "roll" => {
                    // The wheel, in small steps.
                    let n: f32 = rest.parse().unwrap();
                    for _ in 0..(n.abs() * 8.0) as i32 {
                        ask(&format!("wheel {}", 0.125 * n.signum()));
                        thread::sleep(Duration::from_millis(16));
                    }
                }
                _ => {
                    let r = ask(l);
                    if !r.is_empty() {
                        println!("{r}");
                    }
                }
            }
        }
        std::process::exit(0);
    });
}

fn key(name: &str) -> Key {
    let mut k = Key::default();
    for p in name.split('+') {
        match p {
            "ctrl" => k.ctrl = true,
            "shift" => k.shift = true,
            "alt" => k.alt = true,
            _ => {
                let (vk, text) = match p {
                    "enter" => (VK_RETURN, "\r"), "tab" => (VK_TAB, "\t"), "esc" => (VK_ESCAPE, "\x1b"), "back" => (VK_BACK, "\x08"), "space" => (VK_SPACE, " "),
                    "up" => (VK_UP, ""), "down" => (VK_DOWN, ""), "left" => (VK_LEFT, ""), "right" => (VK_RIGHT, ""), "home" => (VK_HOME, ""), "end" => (VK_END, ""),
                    "pgup" => (VK_PRIOR, ""), "pgdn" => (VK_NEXT, ""), "del" => (VK_DELETE, ""), "plus" => (VK_OEM_PLUS, ""), "comma" => (VK_OEM_COMMA, ""), "f11" => (VK_F11, ""), "minus" => (VK_OEM_MINUS, ""),
                    _ => (VIRTUAL_KEY(p.to_ascii_uppercase().as_bytes()[0] as u16), p),
                };
                k.vk = vk.0;
                k.scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
                k.text = if k.ctrl && p.len() == 1 && p.as_bytes()[0].is_ascii_alphabetic() { ((p.as_bytes()[0] & 31) as char).to_string() } else { text.into() };
            }
        }
    }
    k.state = 16 * k.shift as u32 + 8 * k.ctrl as u32 + 2 * k.alt as u32;
    k
}

/// Carries out one line of the script.
pub fn step(a: &mut App, l: &str) -> String {
    let (cmd, rest) = l.split_once(' ').unwrap_or((l, ""));
    let num: Vec<i32> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    match cmd {
        "type" => {
            for c in rest.replace('¶', "\n").chars() {
                a.key(Key { text: c.to_string(), vk: unsafe { VkKeyScanW(c as u16) } as u16 & 0xff, scan: 1, ..Default::default() });
            }
        }
        "text" => a.typed(rest),
        "key" => {
            let k = key(rest);
            a.key(k.clone());
            a.key(Key { up: true, ..k });
        }
        "click" | "rclick" => {
            let b = if cmd == "click" { 0 } else { 2 };
            a.moved(num[0], num[1]);
            a.down(num[0], num[1], b);
            a.up(num[0], num[1], b);
        }
        "drag" => {
            a.down(num[0], num[1], 0);
            a.moved(num[2], num[3]);
            a.up(num[2], num[3], 0);
        }
        "move" => a.moved(num[0], num[1]),
        "getclip" => {
            return match crate::paste::get(a.hwnd) {
                Ok(crate::paste::Clip::Text(t)) => t,
                Ok(crate::paste::Clip::Files(f)) => format!("files {f:?}"),
                Ok(crate::paste::Clip::Picture(p)) => format!("picture {}", p.display()),
                Ok(crate::paste::Clip::Nothing) => "nothing".into(),
                Err(e) => e.into(),
            };
        }
        "setclip" => {
            crate::paste::put(a.hwnd, &rest.replace("\\n", "\n").replace("\\t", "\t").replace("\\e", "\x1b"));
        }
        "picture" => {
            // A bitmap on the clipboard, like after a screenshot.
            use windows::Win32::{Foundation::HANDLE, Graphics::Gdi::CreateBitmap, System::DataExchange::*};
            // Without a size it shows this window.
            let num = if num.is_empty() { vec![a.cv.w, a.cv.h] } else { num };
            let own = rest.is_empty().then(|| { a.draw(); a.cv.px().iter().map(|p| p | 0xFF000000).collect::<Vec<u32>>() });
            let px: Vec<u32> = own.unwrap_or_else(|| (0..num[0] * num[1]).map(|i| 0xFF000000 | ((i % num[0]) * 255 / num[0]) as u32 | ((i / num[0]) * 255 / num[1]) as u32 * 0x10100).collect());
            unsafe {
                let b = CreateBitmap(num[0], num[1], 1, 32, Some(px.as_ptr().cast()));
                OpenClipboard(Some(a.hwnd)).unwrap();
                let _ = EmptyClipboard();
                SetClipboardData(2, Some(HANDLE(b.0))).unwrap();
                let _ = CloseClipboard();
            }
        }
        "hold" => {
            // Mouse button down and up at two places, for example to drag a tab.
            a.down(num[0], num[1], 0);
            let n = 10;
            for i in 1..=n {
                a.moved(num[0] + (num[2] - num[0]) * i / n, num[1] + (num[3] - num[1]) * i / n);
                a.draw();
            }
            a.up(num[2], num[3], 0);
        }
        "double" | "triple" => {
            for _ in 0..if cmd == "double" { 2 } else { 3 } {
                a.down(num[0], num[1], 0);
                a.up(num[0], num[1], 0);
            }
        }
        "hit" => {
            // Clicks the nth thing whose description starts with the given text.
            a.draw();
            let (n, want) = rest.split_once(' ').unwrap();
            let Some(r) = a.hits.iter().filter(|h| format!("{:?}", h.1).starts_with(want)).nth(n.parse().unwrap()).map(|h| h.0) else { return format!("FAIL  nothing like {want:?} on the screen") };
            return step(a, &format!("click {} {}", r.x + r.w / 2, r.y + r.h / 2));
        }
        "mouse" => return format!("{} {}", a.mouse.0, a.mouse.1),
        "spot" => {
            a.draw();
            let (n, want) = rest.split_once(' ').unwrap();
            return a.hits.iter().filter(|h| format!("{:?}", h.1).starts_with(want)).nth(n.parse().unwrap()).map_or(String::new(), |h| format!("{} {}", h.0.x + h.0.w / 2, h.0.y + h.0.h / 2));
        }
        "film" => {
            let (file, fps) = rest.rsplit_once(' ').unwrap();
            let size = format!("{}x{}", a.cv.w, a.cv.h);
            let c = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgr0", "-s", &size, "-r", fps, "-i", "-", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "8", "-pix_fmt", "yuv444p", file]).stdin(Stdio::piped()).spawn().expect("ffmpeg is missing");
            *FILM.lock().unwrap() = Some((c, Instant::now(), 0, fps.parse().unwrap()));
        }
        "frame" => {
            let mut film = FILM.lock().unwrap();
            let Some((c, start, n, fps)) = film.as_mut() else { return "end".into() };
            let due = start.elapsed().as_millis() as u64 * *fps / 1000 + 1;
            if due > *n {
                a.draw();
                a.cv.pointer(a.mouse.0, a.mouse.1, a.f.s(26.0));
                let px = a.cv.px();
                let bytes = unsafe { std::slice::from_raw_parts(px.as_ptr().cast::<u8>(), px.len() * 4) };
                while *n < due {
                    c.stdin.as_mut().unwrap().write_all(bytes).unwrap();
                    *n += 1;
                }
            }
        }
        "cut" => {
            let Some((mut c, _, n, fps)) = FILM.lock().unwrap().take() else { return String::new() };
            drop(c.stdin.take());
            c.wait().unwrap();
            return format!("film {:.2}", n as f64 / fps as f64);
        }
        "cap" => return FILM.lock().unwrap().as_ref().map_or(String::new(), |f| format!("cap {:.2} {rest}", f.1.elapsed().as_secs_f64())),
        "wheel" => a.wheel(rest.trim().parse().unwrap(), a.cv.w / 2, a.area.y + a.area.h / 2),
        "files" => a.paste_files(&rest.split('|').map(String::from).collect::<Vec<_>>()),
        "size" => {
            a.cv = crate::paint::Canvas::new(num[0], num[1]);
            a.resized();
        }
        "scale" => {
            a.f.set(a.f.size, rest.parse().unwrap());
            a.resized();
        }
        "shot" => {
            a.draw();
            let (w, h) = (a.cv.w, a.cv.h);
            crate::paste::save_png(std::path::Path::new(rest), w, h, a.cv.px()).unwrap();
        }
        "time" => {
            let t = Instant::now();
            for _ in 0..100 {
                a.draw();
            }
            return format!("one picture takes {:.2} ms at {}x{}", t.elapsed().as_secs_f64() * 10.0, a.cv.w, a.cv.h);
        }
        "phase" => return a.tabs[a.at].ses.as_ref().map_or(String::new(), |s| format!("{:?}", s.lock().phase)),
        "mem" => {
            use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
            let mut m = PROCESS_MEMORY_COUNTERS::default();
            let _ = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32) };
            return format!("memory {} MB", m.WorkingSetSize >> 20);
        }
        "hits" => return format!("{:?}", a.hits),
        "state" => {
            a.draw();
            let t = &a.tabs[a.at];
            let mut s = format!("tab {}/{} {:?} title {:?} edit {:?} cur {} hint {:?} queue {:?} error {:?} note {:?} offer {:?} servers {} scroll {} dialog {:?} menu {} shots {} changed {:?} marks {:?} history {}\n", a.at + 1, a.tabs.len(), t.kind, a.title(a.at), t.ed.text, t.ed.cur, t.hint, t.queue, t.error, a.note.as_ref().map(|n| &n.0), t.offer, a.servers.len(), t.scroll, a.dlg.last().map(|d| (&d.title, &d.text, &d.said, d.focus, d.fields.iter().map(|f| f.ed.text.as_str()).collect::<Vec<_>>())), t.menu.as_ref().map_or(a.pop.is_some().to_string(), |m| format!("{} {}/{} {:?}", if m.shown() { "" } else { "waits" }, m.sel, m.items.len(), m.items.iter().skip(m.top).take(8).map(|i| &i.label).collect::<Vec<_>>())), t.shots.len(), t.changed, a.tabs.iter().map(|t| t.mark).collect::<Vec<_>>(), a.hist.all.len());
            if let Some(x) = &t.ses {
                let sc = x.lock();
                s += &sc.debug();
                s += if sc.phase == Phase::Ready { "READY\n" } else { "" };
            }
            return s;
        }
        "last" => {
            // The first line and the last few of the state.
            let t = step(a, "state");
            let l: Vec<&str> = t.lines().collect();
            return if l.len() < 24 { t } else { format!("{}\n{}\n  ...\n{}", l[0], l[1], l[l.len() - 20..].join("\n")) };
        }
        _ => return format!("FAIL  unknown step {l:?}"),
    }
    String::new()
}
