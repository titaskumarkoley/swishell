//! Swishell: a fast terminal for Windows with command blocks, autocomplete, pasted pictures and SSH.
#![windows_subsystem = "windows"]

mod action;
mod app;
mod block;
mod complete;
#[cfg(feature = "drive")]
mod drive;
mod editor;
mod features;
mod install;
mod keys;
mod notify;
mod paint;
mod paste;
mod safety;
mod scan;
mod session;
mod settings;
mod ssh;
mod store;
mod theme;
mod view;
mod window;

use app::{App, Ev, Post};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::channel,
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::UI::WindowsAndMessaging::*;

fn main() {
    // ssh.exe asks a question: pass it on to the window that started it.
    if let Ok(p) = std::env::var("SWISHELL_ASK") {
        std::process::exit(ssh::helper(&p));
    }
    let start = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = install::option(&args) {
        std::process::exit(code);
    }
    // A crash leaves a note that tells where it happened, but nothing from the screen.
    std::panic::set_hook(Box::new(|p| {
        let at = p.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
        let what = p.payload().downcast_ref::<&str>().copied().unwrap_or("");
        let _ = std::fs::write(store::folder().join("crash.txt"), format!("Swishell {} stopped at {at} {what}\n", env!("CARGO_PKG_VERSION")));
        eprintln!("{p}");
    }));
    let bench = args.iter().any(|a| a == "--bench");
    #[cfg(feature = "drive")]
    let script = args.iter().position(|a| a == "--drive").and_then(|i| args.get(i + 1)).cloned();

    #[cfg(feature = "drive")]
    if script.is_some() {
        drive::apart();
    }

    let (cfg, bad) = store::config();
    let state = store::state();
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    let w = window::create(state.window).expect("cannot create the window");
    let fonts = paint::Fonts::new(here.join("fonts"), &cfg.font, cfg.font_size, window::scale(w)).expect("cannot load fonts");
    let missing = fonts.missing_font;
    let (tx, rx) = channel();
    let post = Post(tx);
    let zoomed = state.window.is_some_and(|p| p.4);
    let mut app = App::new(cfg, state, fonts, window::client(w), post.clone(), rx, here);
    app.hwnd = w;
    app.apply();
    if !bad.is_empty() {
        app.say(format!("Settings not understood: {}. Swishell uses its own values for them.", bad.join(", ")));
    } else if missing {
        app.say(format!("The font \"{}\" is not installed. Swishell uses Hack.", app.cfg.font));
    }
    // Explorer adds "\\." to the folder.
    let given = args.iter().map(|a| a.strip_suffix("\\.").map_or(a.clone(), |a| if a.ends_with(':') { format!("{a}\\") } else { a.into() })).find(|a| !a.starts_with("--") && std::path::Path::new(a).is_dir());
    if app.cfg.restore && given.is_none() {
        for p in std::mem::take(&mut app.state.tabs) {
            app.open_past(p);
        }
        app.at = 0;
    }
    if app.tabs.is_empty() {
        let folder = given.or(Some(app.cfg.start_folder.clone()).filter(|f| !f.is_empty())).unwrap_or_else(|| store::home().to_string_lossy().into());
        app.open(app.default_kind(), Some(folder));
    }
    app.draw();
    window::attach(app, w);
    let _ = unsafe { ShowWindow(w, if zoomed { SW_SHOWMAXIMIZED } else { SW_SHOW }) };
    let _ = unsafe { windows::Win32::Graphics::Gdi::UpdateWindow(w) };
    let first = start.elapsed();

    // Everything that the first picture does not need.
    {
        let post = post.clone();
        thread::spawn(move || {
            post.send(Ev::History(store::History::load()));
            paste::tidy();
            features::tidy();
            complete::warm();
        });
    }
    if bench {
        // Measures a start and closes again.
        thread::spawn(move || {
            while !READY.load(SeqCst) && start.elapsed() < Duration::from_secs(15) {
                thread::sleep(Duration::from_millis(1));
            }
            println!("first picture {} ms, shell ready {} ms", first.as_millis(), start.elapsed().as_millis());
            let _ = unsafe { PostMessageW(Some(windows::Win32::Foundation::HWND(app::WINDOW.load(SeqCst) as _)), WM_CLOSE, Default::default(), Default::default()) };
        });
    }
    #[cfg(feature = "drive")]
    if let Some(s) = script {
        drive::start(s, post);
    }
    window::run();
}

/// Set when the first shell is ready.
pub static READY: AtomicBool = AtomicBool::new(false);
