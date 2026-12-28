//! `swishell --install` and `--uninstall`: program folder, Start menu, list of apps, menu of Explorer. All for the current user only.

use crate::store;
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const APPS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Swishell";
const MENUS: [(&str, &str); 2] = [("Software\\Classes\\Directory\\shell\\Swishell", "%1"), ("Software\\Classes\\Directory\\Background\\shell\\Swishell", "%V")];

fn write(key: &str, name: &str, value: &str) -> Result<()> {
    let v = HSTRING::from(value);
    let name = HSTRING::from(name);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), PCWSTR(name.as_ptr()), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() as u32 + 1) * 2).ok() }
}

fn number(key: &str, name: &str, value: u32) -> Result<()> {
    let name = HSTRING::from(name);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), PCWSTR(name.as_ptr()), REG_DWORD.0, Some((&raw const value).cast()), 4).ok() }
}

fn text(key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)).ok().ok()? };
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}

/// The value `name` of all keys below `key`.
pub fn values(key: &str, name: &str) -> Vec<String> {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut h).is_err() {
            return vec![];
        }
        let mut out = vec![];
        for i in 0.. {
            let mut b = [0u16; 256];
            let mut n = b.len() as u32;
            if RegEnumKeyExW(h, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            out.extend(text(&format!("{key}\\{}", String::from_utf16_lossy(&b[..n as usize])), name));
        }
        let _ = RegCloseKey(h);
        out
    }
}

pub fn in_explorer() -> bool {
    text(MENUS[0].0, "").is_some()
}

/// Adds "Open in Swishell" to the menu of folders, or removes it.
pub fn explorer(on: bool) -> Result<()> {
    menu(on.then(std::env::current_exe).transpose()?.as_deref())
}

fn menu(exe: Option<&Path>) -> Result<()> {
    for (key, what) in MENUS {
        match exe {
            Some(p) => {
                write(key, "", "Open in Swishell")?;
                write(key, "Icon", &format!("\"{}\",0", p.display()))?;
                // A drive ends with a backslash, which would otherwise swallow the quote.
                write(&format!("{key}\\command"), "", &format!("\"{}\" \"{what}\\.\"", p.display()))?;
            }
            None => {
                let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
                if r != ERROR_FILE_NOT_FOUND {
                    r.ok()?;
                }
            }
        }
    }
    Ok(())
}

fn target() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs\\Swishell")
}

fn link() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs\\Swishell.lnk")
}

fn copy(from: &Path, to: &Path) -> std::io::Result<u64> {
    std::fs::create_dir_all(to)?;
    let mut n = 0;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let to = to.join(e.file_name());
        n += if e.file_type()?.is_dir() { copy(&e.path(), &to)? } else { std::fs::copy(e.path(), to)? };
    }
    Ok(n)
}

/// Files that have to stand beside `swishell.exe`.
const PARTS: [&str; 4] = ["commands.txt", "conpty.dll", "OpenConsole.exe", "fonts"];
/// Files that come along if they are there.
const TEXTS: [&str; 4] = ["LICENSE", "THIRD-PARTY.md", "TERMS.md", "PRIVACY.md"];

/// Copies the program and what belongs to it. Everything else in the folder stays where it is: somebody may have unpacked the archive into Downloads.
fn copy_program(exe: &Path, from: &Path, to: &Path) -> std::io::Result<u64> {
    std::fs::create_dir_all(to)?;
    let mut n = std::fs::copy(exe, to.join("swishell.exe"))?;
    for p in PARTS.iter().chain(&TEXTS) {
        let (a, b) = (from.join(p), to.join(p));
        if a.is_dir() {
            n += copy(&a, &b)?;
        } else if a.exists() {
            n += std::fs::copy(a, b)?;
        }
    }
    Ok(n)
}

fn install() -> std::result::Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (from, to) = (exe.parent().unwrap_or(Path::new("")).to_path_buf(), target());
    if let Some(p) = PARTS.iter().find(|p| !from.join(p).exists()) {
        return Err(format!("{p} is missing beside swishell.exe. Unpack the whole archive first."));
    }
    let same = from.canonicalize().ok() == to.canonicalize().ok() && to.exists();
    let mut size = 0;
    if !same {
        size = copy_program(&exe, &from, &to).map_err(|e| if e.raw_os_error() == Some(32) { "Swishell is open. Close all its windows and try again.".into() } else { format!("The files could not be copied: {e}") })?;
    }
    let exe = to.join("swishell.exe");
    let go = || -> Result<()> {
        shortcut(&exe, &link())?;
        write(APPS, "DisplayName", "Swishell")?;
        write(APPS, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
        write(APPS, "Publisher", crate::settings::developer().0)?;
        write(APPS, "DisplayIcon", &exe.to_string_lossy())?;
        write(APPS, "InstallLocation", &to.to_string_lossy())?;
        write(APPS, "UninstallString", &format!("\"{}\" --uninstall", exe.display()))?;
        write(APPS, "QuietUninstallString", &format!("\"{}\" --uninstall --quiet", exe.display()))?;
        number(APPS, "NoModify", 1)?;
        number(APPS, "NoRepair", 1)?;
        if size > 0 {
            number(APPS, "EstimatedSize", (size / 1024) as u32)?;
        }
        Ok(())
    };
    go().map_err(|e| format!("Windows refused an entry: {}", e.message()))?;
    Ok(format!("Swishell {} is installed in\n{}\n\nYou find it in the Start menu.", env!("CARGO_PKG_VERSION"), to.display()))
}

fn shortcut(exe: &Path, at: &Path) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        l.SetWorkingDirectory(&HSTRING::from(store::home().as_path()))?;
        l.SetDescription(w!("Fast terminal with command blocks, autocomplete and SSH"))?;
        l.SetIconLocation(&HSTRING::from(exe), 0)?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

fn uninstall() -> std::result::Result<String, String> {
    let to = target();
    // Only a folder that this program has made.
    if text(APPS, "InstallLocation").map(PathBuf::from).as_deref() != Some(&to) || !to.join("swishell.exe").exists() {
        return Err("Swishell is not installed for this user.".into());
    }
    let _ = std::fs::remove_file(link());
    let _ = menu(None);
    // A program cannot delete itself while it runs, so its files go first and the rest after it has ended.
    let own = std::env::current_exe().unwrap_or_default();
    for e in std::fs::read_dir(&to).into_iter().flatten().flatten().filter(|e| e.path() != own) {
        let gone = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
        gone.map_err(|_| "Swishell is open. Close all its windows and try again.".to_string())?;
    }
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(APPS)) };
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("cmd.exe").raw_arg(format!("/d /c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", to.display())).current_dir(std::env::temp_dir()).creation_flags(0x0800_0000).spawn();
    Ok(format!("Swishell is removed.\n\nYour settings and history are still in\n{}\nDelete this folder if you do not need them any more. Passwords of servers are in Windows Credential Manager, under names that start with \"Swishell:ssh\".", store::folder().display()))
}

/// Carries out an option of the command line that needs no window. Returns the exit code.
pub fn option(args: &[String]) -> Option<i32> {
    let has = |o: &str| args.iter().any(|a| a == o);
    let show = |t: &str, bad: bool| {
        // From a console the text goes there, otherwise into a small window.
        if console() {
            println!("{t}");
        } else if !has("--quiet") {
            unsafe { MessageBoxW(None, &HSTRING::from(t), w!("Swishell"), if bad { MB_ICONWARNING } else { MB_ICONINFORMATION }) };
        }
    };
    if has("--version") || has("-V") {
        show(&format!("Swishell {}", env!("CARGO_PKG_VERSION")), false);
        return Some(0);
    }
    if has("--help") || has("-h") {
        show("Swishell, a fast terminal for Windows\n\nswishell [folder]      opens a window, in this folder if there is one\nswishell --install     installs Swishell for the current user\nswishell --uninstall   removes it again\nswishell --version     shows the version", false);
        return Some(0);
    }
    let r = if has("--install") { install() } else if has("--uninstall") { uninstall() } else { return None };
    show(r.as_ref().map_or_else(|e| e.as_str(), |t| t.as_str()), r.is_err());
    Some(r.is_err() as i32)
}

/// Connects to the console that started this program, if there is one.
fn console() -> bool {
    use windows::Win32::System::Console::*;
    unsafe {
        // Output that goes into a file or another program works without a console.
        if GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| !h.is_invalid() && !h.0.is_null()) {
            return true;
        }
        AttachConsole(ATTACH_PARENT_PROCESS).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_only_the_program() {
        let d = std::env::temp_dir().join(format!("swishell-install-{}", std::process::id()));
        let (from, to) = (d.join("Downloads"), d.join("Swishell"));
        std::fs::create_dir_all(from.join("fonts")).unwrap();
        for f in ["swishell (1).exe", "commands.txt", "conpty.dll", "OpenConsole.exe", "fonts/a.ttf", "LICENSE", "holiday.jpg"] {
            std::fs::write(from.join(f), "x").unwrap();
        }
        assert_eq!(copy_program(&from.join("swishell (1).exe"), &from, &to).unwrap(), 6);
        assert!(to.join("swishell.exe").exists() && to.join("fonts/a.ttf").exists() && to.join("LICENSE").exists());
        assert!(!to.join("holiday.jpg").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
