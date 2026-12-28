//! The window itself: messages from Windows become calls to the app.

use crate::{
    app::{App, Hit, Part, TITLE, WINDOW},
    keys::Key,
    notify,
    paint::Canvas,
};
use std::{cell::RefCell, sync::atomic::Ordering::SeqCst};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{Controls::*, HiDpi::*, Input::{Ime::*, KeyboardAndMouse::*}, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// First half of a character that Windows sends in two parts.
    static HALF: RefCell<u16> = const { RefCell::new(0) };
    /// Button of the title bar that is held down.
    static HELD: RefCell<u32> = const { RefCell::new(0) };
    /// Place of the window before it filled the screen.
    static OLD: RefCell<WINDOWPLACEMENT> = RefCell::new(WINDOWPLACEMENT::default());
}

/// Runs `f` on the app. Does nothing if the app is busy, because Windows sometimes calls back in the middle of a call.
pub fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn x(l: LPARAM) -> i32 {
    l.0 as i16 as i32
}
fn y(l: LPARAM) -> i32 {
    (l.0 >> 16) as i16 as i32
}

/// Creates the hidden window.
pub fn create(place: Option<(i32, i32, i32, i32, bool)>) -> Result<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = |n| LoadImageW(Some(inst), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(n), GetSystemMetrics(n), LR_DEFAULTCOLOR).map_or(HICON::default(), |h| HICON(h.0));
        let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst, hIcon: icon(SM_CXICON), hIconSm: icon(SM_CXSMICON), hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), lpszClassName: w!("Swishell"), ..Default::default() };
        RegisterClassExW(&class);
        let mut r = RECT { left: CW_USEDEFAULT, top: CW_USEDEFAULT, right: 0, bottom: 0 };
        let mut size = (0, 0);
        if let Some((l, t, w, h, _)) = place {
            let want = RECT { left: l, top: t, right: l + w, bottom: t + h };
            // The screen it was on may be gone.
            if !MonitorFromRect(&want, MONITOR_DEFAULTTONULL).is_invalid() {
                r = want;
                size = (w, h);
            }
        }
        let w = CreateWindowExW(WS_EX_ACCEPTFILES, w!("Swishell"), w!("Swishell"), WS_OVERLAPPEDWINDOW, r.left, r.top, size.0, size.1, None, None, Some(inst), None)?;
        if size.0 == 0 {
            let k = GetDpiForWindow(w) as f32 / 96.0;
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m);
            let (sw, sh) = (m.rcWork.right - m.rcWork.left, m.rcWork.bottom - m.rcWork.top);
            let (cx, cy) = (((1180.0 * k) as i32).min(sw * 9 / 10), ((760.0 * k) as i32).min(sh * 9 / 10));
            SetWindowPos(w, None, m.rcWork.left + (sw - cx) / 2, m.rcWork.top + (sh - cy) / 2, cx, cy, SWP_NOZORDER | SWP_NOACTIVATE)?;
        }
        // Applies the frame without a title bar.
        SetWindowPos(w, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)?;
        Ok(w)
    }
}

pub fn client(w: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(w, &mut r) };
    (r.right, r.bottom)
}

pub fn scale(w: HWND) -> f32 {
    unsafe { GetDpiForWindow(w) as f32 / 96.0 }
}

/// Hands the app to the window. From now on messages reach it.
pub fn attach(mut app: App, w: HWND) {
    app.hwnd = w;
    WINDOW.store(w.0 as isize, SeqCst);
    APP.with(|a| *a.borrow_mut() = Some(app));
    // News from before the window existed.
    let _ = unsafe { PostMessageW(Some(w), WM_APP, WPARAM(0), LPARAM(0)) };
}

pub fn run() {
    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

pub fn flash(w: HWND) {
    let f = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: w, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 };
    let _ = unsafe { FlashWindowEx(&f) };
}

/// Frame and opacity for the theme.
pub fn look(w: HWND, dark: bool, edge: u32, opacity: u32) {
    unsafe {
        let on = BOOL(dark as i32);
        let _ = DwmSetWindowAttribute(w, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const on).cast(), 4);
        // Windows wants blue first.
        let edge = COLORREF((edge & 0xff) << 16 | edge & 0xff00 | edge >> 16);
        let _ = DwmSetWindowAttribute(w, DWMWA_BORDER_COLOR, (&raw const edge).cast(), 4);
        let old = GetWindowLongPtrW(w, GWL_EXSTYLE);
        let new = if opacity < 100 { old | WS_EX_LAYERED.0 as isize } else { old & !(WS_EX_LAYERED.0 as isize) };
        if new != old {
            SetWindowLongPtrW(w, GWL_EXSTYLE, new);
        }
        if opacity < 100 {
            let _ = SetLayeredWindowAttributes(w, COLORREF(0), (opacity.max(40) * 255 / 100) as u8, LWA_ALPHA);
        }
    }
}

/// Keys that show and hide the window from anywhere. False: another program has them.
pub fn hotkey(w: HWND, keys: &str) -> bool {
    thread_local!(static NOW: RefCell<String> = const { RefCell::new(String::new()) });
    if NOW.with(|n| n.replace(keys.into())) == keys {
        return true;
    }
    let _ = unsafe { UnregisterHotKey(Some(w), 1) };
    if keys.is_empty() {
        return true;
    }
    let mut m = MOD_NOREPEAT;
    let mut vk = 0;
    for p in keys.split('+') {
        match p {
            "Ctrl" => m |= MOD_CONTROL,
            "Shift" => m |= MOD_SHIFT,
            "Alt" => m |= MOD_ALT,
            // The same names as in `action::chord`.
            p => vk = (1..255u16).find(|vk| crate::action::chord(&Key { vk: *vk, ctrl: true, ..Default::default() }).is_some_and(|c| c == format!("Ctrl+{p}"))).unwrap_or(0),
        }
    }
    vk != 0 && unsafe { RegisterHotKey(Some(w), 1, m, vk as u32) }.is_ok()
}

/// Progress in the taskbar: percent, and whether it has failed.
pub fn progress(w: HWND, p: Option<(u8, bool)>) {
    thread_local!(static BAR: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) });
    BAR.with(|b| unsafe {
        let mut b = b.borrow_mut();
        if b.is_none() {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            *b = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok();
        }
        let Some(b) = b.as_ref() else { return };
        let _ = b.SetProgressState(w, match p { None => TBPF_NOPROGRESS, Some((_, true)) => TBPF_ERROR, _ => TBPF_NORMAL });
        if let Some((n, _)) = p {
            let _ = b.SetProgressValue(w, n as u64, 100);
        }
    });
}

/// Message to the window itself: change between full screen and normal.
pub const FULL: u32 = WM_APP + 9;

pub fn post(w: HWND, msg: u32) {
    let _ = unsafe { PostMessageW(Some(w), msg, WPARAM(0), LPARAM(0)) };
}

unsafe fn full(w: HWND, on: bool) {
    unsafe {
        let style = GetWindowLongPtrW(w, GWL_STYLE);
        let frame = WS_OVERLAPPEDWINDOW.0 as isize;
        if on {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(w, &mut p);
            OLD.with(|o| *o.borrow_mut() = p);
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m);
            SetWindowLongPtrW(w, GWL_STYLE, style & !frame);
            let r = m.rcMonitor;
            let _ = SetWindowPos(w, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
        } else {
            SetWindowLongPtrW(w, GWL_STYLE, style | frame);
            let p = OLD.with(|o| *o.borrow());
            let _ = SetWindowPlacement(w, &p);
            let _ = SetWindowPos(w, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        }
    }
}

/// Windows' own dialog to choose a folder.
pub fn choose_folder(owner: isize, title: &str) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = d.SetTitle(&HSTRING::from(title));
        d.Show(Some(HWND(owner as _))).ok()?;
        let n = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = n.to_string().ok();
        CoTaskMemFree(Some(n.0.cast()));
        s
    }
}

/// Windows' own dialog to save a file. Asks before it replaces one.
pub fn save_as(owner: isize, title: &str, name: &str) -> Option<std::path::PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM).ok()?;
        let _ = d.SetTitle(&HSTRING::from(title));
        let _ = d.SetFileName(&HSTRING::from(name));
        d.Show(Some(HWND(owner as _))).ok()?;
        let n = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = n.to_string().ok();
        CoTaskMemFree(Some(n.0.cast()));
        s.map(Into::into)
    }
}

/// Opens a folder in Explorer.
pub fn shell(folder: &str) {
    if std::path::Path::new(folder).is_dir() {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(folder), None, None, SW_SHOWNORMAL) };
    }
}

/// Windows' own dialog to choose a file, or `many`. Without `dir` it starts where it was last time.
pub fn choose(owner: isize, title: &str, dir: Option<&std::path::Path>, many: bool) -> Vec<std::path::PathBuf> {
    let mut name = vec![0u16; 1 << 16];
    let (dir, title) = (dir.map(HSTRING::from), HSTRING::from(title));
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut o = Dialogs::OPENFILENAMEW {
        lStructSize: size_of::<Dialogs::OPENFILENAMEW>() as u32, hwndOwner: HWND(owner as _), lpstrFile: PWSTR(name.as_mut_ptr()), nMaxFile: name.len() as u32, lpstrInitialDir: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())), lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: Dialogs::OFN_EXPLORER | Dialogs::OFN_FILEMUSTEXIST | Dialogs::OFN_HIDEREADONLY | Dialogs::OFN_NOCHANGEDIR | if many { Dialogs::OFN_ALLOWMULTISELECT } else { Default::default() }, ..Default::default()
    };
    if !unsafe { Dialogs::GetOpenFileNameW(&mut o) }.as_bool() {
        return vec![];
    }
    // One file: its path. Several: their folder, then the names.
    let mut parts = name.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy);
    let first = std::path::PathBuf::from(parts.next().unwrap_or_default());
    let names: Vec<_> = parts.filter(|_| many).map(|n| first.join(n)).collect();
    if names.is_empty() { vec![first] } else { names }
}

/// Opens a web address in the browser. The caller has checked that it is http or https.
pub fn browse(u: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(u), None, None, SW_SHOWNORMAL) };
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

fn key(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<Key> {
    let lock = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } & 1 != 0;
    let (vk, up) = (wp.0 as u16, msg == WM_KEYUP || msg == WM_SYSKEYUP);
    let mut state = 0;
    for (on, bit) in [(down(VK_RMENU), 1), (down(VK_LMENU), 2), (down(VK_RCONTROL), 4), (down(VK_LCONTROL), 8), (down(VK_SHIFT), 16), (lock(VK_NUMLOCK), 32), (lock(VK_SCROLL), 64), (lock(VK_CAPITAL), 128), (lp.0 >> 24 & 1 != 0, 256)] {
        if on {
            state |= bit;
        }
    }
    let mut k = Key { vk, scan: (lp.0 >> 16 & 0xff) as u16, text: String::new(), ctrl: down(VK_CONTROL), shift: down(VK_SHIFT), alt: down(VK_MENU), state, up };
    // TranslateMessage has already put the typed character into the queue.
    let (lo, hi) = if msg == WM_SYSKEYDOWN { (WM_SYSCHAR, WM_SYSDEADCHAR) } else { (WM_CHAR, WM_DEADCHAR) };
    let mut m = MSG::default();
    while !up && unsafe { PeekMessageW(&mut m, Some(w), lo, hi, PM_REMOVE) }.as_bool() {
        if m.message == hi {
            // An accent waits for its letter.
            return None;
        }
        if let Some(c) = join(m.wParam.0 as u16) {
            k.text.push(c);
        }
    }
    Some(k)
}

/// Puts characters together that come in two halves.
fn join(u: u16) -> Option<char> {
    HALF.with(|h| {
        let first = h.replace(0);
        if (0xD800..0xDC00).contains(&u) {
            h.replace(u);
            return None;
        }
        char::decode_utf16([first, u].into_iter().skip((first == 0) as usize)).next()?.ok()
    })
}

fn composition(w: HWND, what: IME_COMPOSITION_STRING) -> String {
    unsafe {
        let c = ImmGetContext(w);
        let n = ImmGetCompositionStringW(c, what, None, 0).max(0) as usize;
        let mut b = vec![0u16; n / 2];
        ImmGetCompositionStringW(c, what, Some(b.as_mut_ptr().cast()), n as u32);
        let _ = ImmReleaseContext(w, c);
        String::from_utf16_lossy(&b)
    }
}

/// After each message: next timer, window title, end of the window.
fn after(w: HWND) {
    let Some((next, title, quit)) = with(|a| {
        if a.quit {
            return (None, String::new(), true);
        }
        let n = a.tick();
        (n, if a.quit { String::new() } else { a.title(a.at) }, a.quit)
    }) else {
        return;
    };
    unsafe {
        if quit {
            let _ = DestroyWindow(w);
            return;
        }
        match next {
            Some(d) => { SetTimer(Some(w), 1, d.as_millis() as u32, None); }
            None => { let _ = KillTimer(Some(w), 1); }
        }
        thread_local!(static LAST: RefCell<String> = const { RefCell::new(String::new()) });
        LAST.with(|l| {
            if *l.borrow() != title {
                let _ = SetWindowTextW(w, &HSTRING::from(title.as_str()));
                l.replace(title);
            }
        });
        // Paints now. Windows itself would wait until no other message is left.
        let _ = UpdateWindow(w);
    }
}

unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = unsafe { handle(w, msg, wp, lp) };
    if matches!(msg, WM_APP | WM_TIMER | WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEMOVE | WM_NCLBUTTONUP | WM_CLOSE | WM_DROPFILES | WM_IME_COMPOSITION | WM_SETFOCUS) {
        after(w);
    }
    r.unwrap_or_else(|| unsafe { DefWindowProcW(w, msg, wp, lp) })
}

unsafe fn handle(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    const DONE: Option<LRESULT> = Some(LRESULT(0));
    unsafe {
        match msg {
            WM_NCCALCSIZE if wp.0 != 0 => {
                // Keep Windows' own borders for resizing, but take the title bar.
                let r = &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = r.top;
                DefWindowProcW(w, msg, wp, lp);
                r.top = top;
                if IsZoomed(w).as_bool() {
                    let dpi = GetDpiForWindow(w);
                    r.top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                }
                DONE
            }
            WM_NCHITTEST => {
                let d = DefWindowProcW(w, msg, wp, lp);
                if d.0 != HTCLIENT as isize {
                    return Some(d);
                }
                let mut p = POINT { x: x(lp), y: y(lp) };
                let _ = ScreenToClient(w, &mut p);
                let at = with(|a| {
                    let hit = a.hit(p.x, p.y);
                    match hit {
                        Some(Hit::Quit) => HTCLOSE,
                        _ if p.y < a.f.s(5.0) && !a.zoomed && !a.full => HTTOP,
                        Some(Hit::Min) => HTMINBUTTON,
                        Some(Hit::Max) => HTMAXBUTTON,
                        None if p.y < a.f.s(TITLE) && a.dlg.is_empty() => HTCAPTION,
                        _ => HTCLIENT,
                    }
                });
                Some(LRESULT(at.unwrap_or(HTCLIENT) as isize))
            }
            WM_NCMOUSEMOVE => {
                let hit = match wp.0 as u32 { HTMINBUTTON => Some(Hit::Min), HTMAXBUTTON => Some(Hit::Max), HTCLOSE => Some(Hit::Quit), _ => None };
                with(|a| {
                    a.mouse = (-1, -1);
                    if a.hover != hit {
                        a.hover = hit;
                        a.redraw();
                    }
                });
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: w, dwHoverTime: 0 });
                None
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
                with(|a| {
                    a.hover = None;
                    a.mouse = (-1, -1);
                    a.redraw();
                });
                DONE
            }
            WM_NCLBUTTONDOWN if matches!(wp.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
                HELD.set(wp.0 as u32);
                DONE
            }
            WM_NCLBUTTONUP if matches!(wp.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
                if HELD.replace(0) == wp.0 as u32 {
                    let c = match wp.0 as u32 { HTMINBUTTON => SC_MINIMIZE, HTCLOSE => SC_CLOSE, _ if IsZoomed(w).as_bool() => SC_RESTORE, _ => SC_MAXIMIZE };
                    let _ = PostMessageW(Some(w), WM_SYSCOMMAND, WPARAM(c as usize), LPARAM(0));
                }
                DONE
            }
            // Alt alone must not open the window menu.
            WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_KEYMENU as usize && lp.0 == 0 => DONE,
            WM_SIZE => {
                if wp.0 as u32 != SIZE_MINIMIZED {
                    with(|a| {
                        a.zoomed = wp.0 as u32 == SIZE_MAXIMIZED;
                        let (cx, cy) = (x(lp), y(lp));
                        if (cx, cy) != (a.cv.w, a.cv.h) && cx > 0 && cy > 0 {
                            a.cv = Canvas::new(cx, cy);
                            a.resized();
                        }
                    });
                }
                DONE
            }
            WM_GETMINMAXINFO => {
                let k = scale(w);
                (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (420.0 * k) as i32, y: (240.0 * k) as i32 };
                DONE
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                with(|a| a.f.set(a.f.size, (wp.0 & 0xffff) as f32 / 96.0));
                let _ = SetWindowPos(w, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                with(|a| a.resized());
                DONE
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(w, &mut p);
                let done = with(|a| {
                    a.draw();
                    a.cv.show(dc);
                });
                let _ = EndPaint(w, &p);
                if done.is_none() {
                    let _ = PostMessageW(Some(w), WM_APP, WPARAM(1), LPARAM(0));
                }
                DONE
            }
            WM_APP => {
                with(|a| {
                    a.news();
                    if wp.0 == 1 {
                        a.redraw();
                    }
                });
                DONE
            }
            WM_TIMER => DONE,
            FULL => {
                full(w, with(|a| a.full).unwrap_or(false));
                DONE
            }
            WM_HOTKEY => {
                if GetForegroundWindow() == w && !IsIconic(w).as_bool() {
                    let _ = ShowWindow(w, SW_MINIMIZE);
                } else {
                    if IsIconic(w).as_bool() {
                        let _ = ShowWindow(w, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(w);
                }
                DONE
            }
            // Windows changed between light and dark.
            WM_SETTINGCHANGE => {
                with(|a| if a.cfg.follow_windows { a.apply() });
                None
            }
            notify::CLICKED => {
                if lp.0 as u16 as u32 == NIN_BALLOONUSERCLICK {
                    with(|a| a.show_tab((lp.0 >> 16) as u16 as u64));
                    if IsIconic(w).as_bool() {
                        let _ = ShowWindow(w, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(w);
                }
                DONE
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                with(|a| a.focus(msg == WM_SETFOCUS));
                DONE
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                let alt = msg == WM_SYSKEYDOWN || msg == WM_SYSKEYUP;
                if alt && matches!(VIRTUAL_KEY(wp.0 as u16), VK_F4 | VK_SPACE) && down(VK_MENU) {
                    return None;
                }
                // The input method takes this key.
                if VIRTUAL_KEY(wp.0 as u16) == VK_PROCESSKEY {
                    return None;
                }
                if let Some(k) = key(w, msg, wp, lp) {
                    with(|a| a.key(k));
                }
                DONE
            }
            WM_CHAR => {
                if let Some(c) = join(wp.0 as u16).filter(|c| !c.is_control()) {
                    with(|a| a.typed(&c.to_string()));
                }
                DONE
            }
            WM_SYSCHAR if wp.0 != 32 => DONE,
            WM_IME_STARTCOMPOSITION => {
                let at = with(|a| (a.caret.0, a.caret.1, a.f.ch)).unwrap_or_default();
                let c = ImmGetContext(w);
                let r = RECT { left: at.0, top: at.1, right: at.0 + 2, bottom: at.1 + at.2 };
                let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: POINT { x: at.0, y: at.1 + at.2 }, rcArea: r });
                let _ = ImmReleaseContext(w, c);
                DONE
            }
            WM_IME_COMPOSITION => {
                let part = lp.0 as u32;
                if part & GCS_RESULTSTR.0 != 0 {
                    let t = composition(w, GCS_RESULTSTR);
                    with(|a| {
                        a.compose.clear();
                        a.typed(&t);
                    });
                }
                if part & GCS_COMPSTR.0 != 0 {
                    let t = composition(w, GCS_COMPSTR);
                    with(|a| {
                        a.compose = t;
                        a.redraw();
                    });
                }
                DONE
            }
            WM_IME_ENDCOMPOSITION => {
                with(|a| {
                    a.compose.clear();
                    a.redraw();
                });
                DONE
            }
            WM_IME_SETCONTEXT => Some(DefWindowProcW(w, msg, wp, LPARAM(lp.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize)))),
            WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_RBUTTONDBLCLK => {
                SetCapture(w);
                let b = match msg { WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => 0, WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => 1, _ => 2 };
                with(|a| a.down(x(lp), y(lp), b));
                DONE
            }
            WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
                let _ = ReleaseCapture();
                with(|a| a.up(x(lp), y(lp), match msg { WM_LBUTTONUP => 0, WM_MBUTTONUP => 1, _ => 2 }));
                DONE
            }
            WM_MOUSEMOVE => {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: w, dwHoverTime: 0 });
                with(|a| a.moved(x(lp), y(lp)));
                DONE
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: x(lp), y: y(lp) };
                let _ = ScreenToClient(w, &mut p);
                let mut lines = 3u32;
                let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), Default::default());
                let step = (wp.0 >> 16) as i16 as f32 / 120.0;
                with(|a| {
                    let per = if lines == u32::MAX { a.grid(a.at).1 as f32 } else { lines as f32 };
                    a.wheel(step * per, p.x, p.y);
                });
                DONE
            }
            WM_SETCURSOR if lp.0 as u16 as u32 == HTCLIENT => {
                let c = with(|a| match a.hit(a.mouse.0, a.mouse.1) {
                    Some(Hit::Text) if down(VK_CONTROL) && a.link_at(a.mouse.0, a.mouse.1).is_some() => IDC_HAND,
                    Some(Hit::Ctl(i)) if matches!(a.ctl.get(i), Some(crate::app::Act::Write(_))) => IDC_IBEAM,
                    Some(Hit::Text | Hit::Edit | Hit::FindField | Hit::Part(Part::Field(_))) => IDC_IBEAM,
                    _ => IDC_ARROW,
                });
                if let Ok(c) = LoadCursorW(None, c.unwrap_or(IDC_ARROW)) {
                    SetCursor(Some(c));
                }
                Some(LRESULT(1))
            }
            WM_DROPFILES => {
                let d = HDROP(wp.0 as _);
                let f = crate::paste::files(d);
                DragFinish(d);
                with(|a| a.paste_files(&f));
                let _ = SetForegroundWindow(w);
                DONE
            }
            WM_CLOSE => {
                with(|a| a.close_window());
                DONE
            }
            WM_DESTROY => {
                WINDOW.store(0, SeqCst);
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(w, &mut p);
                let app = APP.with(|a| a.borrow_mut().take());
                if app.as_ref().is_some_and(|a| a.full) {
                    p = OLD.with(|o| *o.borrow());
                }
                let r = p.rcNormalPosition;
                if let Some(mut a) = app {
                    for t in &a.tabs {
                        notify::forget(w, t.id as u32);
                    }
                    a.state.tabs = (0..a.tabs.len()).filter_map(|i| a.past(i)).collect();
                    a.state.window = Some((r.left, r.top, r.right - r.left, r.bottom - r.top, a.zoomed));
                    a.save_state();
                }
                PostQuitMessage(0);
                DONE
            }
            _ => None,
        }
    }
}
