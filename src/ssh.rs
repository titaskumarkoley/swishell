//! Saved SSH connections: the list, their passwords, how `ssh.exe` starts, and who answers its questions.

use crate::{app::windows_path, session, store};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc::{Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Security::Credentials::*,
        Storage::FileSystem::*,
        System::{Diagnostics::ToolHelp::*, Pipes::*, Threading::*},
    },
    core::*,
};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Server {
    pub name: String,
    pub user: String,
    pub host: String,
    pub port: u16,
    /// Path of a key file. Empty: sign in with a password.
    pub key: String,
    /// Shown in red. Destructive commands need a yes here.
    pub important: bool,
}

impl Server {
    pub fn at(&self) -> String {
        format!("{}@{}", self.user, self.host)
    }

    pub fn label(&self) -> &str {
        if self.name.is_empty() { &self.host } else { &self.name }
    }

    /// Name under which Windows Credential Manager keeps the password. It belongs to exactly one user, address and port.
    fn target(&self) -> HSTRING {
        HSTRING::from(format!("Swishell:ssh:{}@{}:{}", self.user, self.host, self.port))
    }

    /// What is wrong with the entries, in words for the user.
    pub fn check(&self) -> std::result::Result<(), &'static str> {
        // An address that starts with `-` would be an option for ssh.exe.
        let bad = |s: &str| s.is_empty() || s.starts_with('-') || s.contains(|c: char| c.is_whitespace() || c.is_control());
        if bad(&self.user) || bad(&self.host) {
            return Err("Write the server as user@address.");
        }
        if self.port == 0 {
            return Err("The port must be a number from 1 to 65535.");
        }
        if !self.key.is_empty() && !std::path::Path::new(&self.key).is_file() {
            return Err("The key file does not exist.");
        }
        Ok(())
    }

    /// Arguments for ssh.exe. With `run`, the server runs this command instead of a shell.
    pub fn args(&self, run: Option<&str>) -> Vec<String> {
        let mut a: Vec<String> = ["-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3", "-o", "StrictHostKeyChecking=ask", "-p"].map(String::from).into();
        a.push(self.port.to_string());
        if self.key.is_empty() {
            a.extend(["-o".into(), "PubkeyAuthentication=no".into()]);
        } else {
            a.extend(["-i".into(), self.key.clone(), "-o".into(), "IdentitiesOnly=yes".into()]);
        }
        // Tests must not write into the user's own list of known servers.
        #[cfg(feature = "drive")]
        if let Ok(f) = std::env::var("SWISHELL_KNOWN") {
            a.extend(["-o".into(), format!("UserKnownHostsFile={f}"), "-F".into(), "none".into()]);
        }
        a.extend(run.map(|_| "-T".into()));
        a.extend(["--".into(), self.at()]);
        a.extend(run.map(String::from));
        a
    }
}

pub fn list() -> Vec<Server> {
    std::fs::read_to_string(store::folder().join("ssh.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(l: &[Server]) -> std::io::Result<()> {
    store::save("ssh.json", &serde_json::to_string_pretty(l).unwrap())
}

/// Reads the hosts of an OpenSSH `config` file. Patterns such as `*` are left out.
pub fn import(t: &str) -> Vec<Server> {
    let (mut out, mut names): (Vec<Server>, Vec<String>) = (vec![], vec![]);
    let mut at = Server { port: 22, ..Default::default() };
    let mut done = |names: &mut Vec<String>, s: &mut Server| {
        for n in names.drain(..).filter(|n| !n.contains(['*', '?', '!'])) {
            out.push(Server { host: if s.host.is_empty() { n.clone() } else { s.host.replace("%h", &n) }, name: n, ..s.clone() });
        }
        *s = Server { port: 22, ..Default::default() };
    };
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (k, v) = l.split_once(|c: char| c.is_whitespace() || c == '=').unwrap_or((l, ""));
        let v = v.trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim();
        let one = v.trim_matches('"');
        match k.to_ascii_lowercase().as_str() {
            "host" => {
                done(&mut names, &mut at);
                names = split(v);
            }
            "match" => done(&mut names, &mut at),
            "hostname" => at.host = one.into(),
            "user" => at.user = one.into(),
            "port" => at.port = one.parse().unwrap_or(22),
            "identityfile" if at.key.is_empty() => {
                let home = store::home().to_string_lossy().into_owned();
                at.key = one.replacen('~', &home, 1).replace("%d", &home).replace('/', "\\");
            }
            _ => {}
        }
    }
    done(&mut names, &mut at);
    out
}

// ---- passwords ----

/// Stores a password in Windows Credential Manager, encrypted for this Windows user and only on this PC.
pub fn keep(s: &Server, password: &str) -> bool {
    let (target, user) = (s.target(), HSTRING::from(s.user.as_str()));
    let mut b = password.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC, TargetName: PWSTR(target.as_ptr() as _), UserName: PWSTR(user.as_ptr() as _), CredentialBlobSize: b.len() as u32, CredentialBlob: b.as_mut_ptr(), Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }.is_ok()
}

pub fn kept(s: &Server) -> Option<String> {
    unsafe {
        let mut c = std::ptr::null_mut();
        CredReadW(&s.target(), CRED_TYPE_GENERIC, None, &mut c).ok()?;
        let b = std::slice::from_raw_parts((*c).CredentialBlob, (*c).CredentialBlobSize as usize).to_vec();
        CredFree(c.cast());
        String::from_utf8(b).ok()
    }
}

pub fn forget(s: &Server) {
    let _ = unsafe { CredDeleteW(&s.target(), CRED_TYPE_GENERIC, None) };
}

// ---- reading what the user typed ----

/// Splits a command line at spaces. Quotes keep words together.
pub fn split(t: &str) -> Vec<String> {
    let (mut out, mut word, mut quote, mut open) = (vec![], String::new(), None, false);
    for c in t.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => (quote, open) = (Some(c), true),
            None if c.is_whitespace() => {
                if open || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            _ => word.push(c),
        }
    }
    if open || !word.is_empty() {
        out.push(word);
    }
    out
}

/// Reads `user@address`, `user@address:port`, `ssh://…` or a whole `ssh` command.
pub fn read(text: &str) -> Option<Server> {
    parse(text).map(|r| r.0)
}

/// Like `read`. Also gives the words after `ssh`, up to the address.
pub fn parse(text: &str) -> Option<(Server, Vec<String>)> {
    let mut words = split(text.trim());
    let first = words.first()?.rsplit(['/', '\\']).next()?.to_lowercase();
    let command = first == "ssh" || first == "ssh.exe";
    if command {
        words.remove(0);
    } else if words.len() > 1 {
        return None;
    }
    let mut s = Server { port: 22, ..Default::default() };
    let (mut to, mut i, mut options) = (None, 0, command);
    while i < words.len() && to.is_none() {
        let w = words[i].clone();
        i += 1;
        if options && w == "--" {
            options = false;
        } else if options && w.starts_with('-') && w.len() > 1 {
            // Letters can stand together. The first one that needs a value takes the rest of the word or the next word.
            if let Some(k) = w[1..].find(|c| "BbcDEeFIiJLlmOoPpQRSWw".contains(c)) {
                let mut v = w[k + 2..].to_string();
                if v.is_empty() {
                    v = words.get(i)?.clone();
                    i += 1;
                }
                let (name, value) = v.split_once('=').unwrap_or((&v, ""));
                match &w[k + 1..k + 2] {
                    "p" => s.port = v.parse().ok()?,
                    "l" => s.user = v,
                    "i" => s.key = v,
                    "o" if name.eq_ignore_ascii_case("port") => s.port = value.trim().parse().ok()?,
                    "o" if name.eq_ignore_ascii_case("user") => s.user = value.trim().into(),
                    "o" if name.eq_ignore_ascii_case("identityfile") => s.key = value.trim().into(),
                    _ => {}
                }
            }
        } else {
            to = Some(w);
        }
    }
    let to = to?;
    let (uri, to) = to.strip_prefix("ssh://").map_or((false, to.as_str()), |t| (true, t.trim_end_matches('/')));
    let host = match to.rsplit_once('@') {
        Some((u, h)) => {
            s.user = u.into();
            h
        }
        None => to,
    };
    // `address:port`, or `[address]:port` when the address itself contains colons.
    let (host, port) = match host.strip_prefix('[').and_then(|h| h.split_once(']')) {
        Some((h, rest)) => (h, rest.strip_prefix(':')),
        None if uri || !command && host.matches(':').count() == 1 => host.split_once(':').map_or((host, None), |(h, p)| (h, Some(p))),
        None => (host, None),
    };
    if let Some(p) = port {
        s.port = p.parse().ok()?;
    }
    s.host = host.into();
    if let Some(rest) = s.key.strip_prefix("~") {
        s.key = store::home().to_string_lossy().into_owned() + rest;
    }
    s.key = windows_path(&s.key).replace('/', "\\");
    words.truncate(i);
    (!s.host.is_empty()).then_some((s, words))
}

/// The command is a plain `ssh` sign-in: a shell on another machine will follow.
pub fn typed(cmd: &str) -> Option<Server> {
    let w = split(cmd);
    let first = w.first()?.rsplit(['/', '\\']).next()?.to_lowercase();
    if first != "ssh" && first != "ssh.exe" || cmd.contains(['|', ';', '\n']) { None } else { read(cmd) }
}

// ---- questions from ssh.exe ----

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum About {
    /// The key of a server that was never seen before.
    Trust,
    Password,
    /// Password of the key file.
    Key,
    Other,
}

pub struct Question {
    pub text: String,
    pub about: About,
    /// The saved password was sent and refused.
    pub refused: bool,
    /// `None` refuses. So does dropping it.
    pub reply: Sender<Option<String>>,
}

/// What ssh.exe wants to know. A password counts only if the question names exactly this user and address.
pub fn about(q: &str, s: &Server) -> About {
    let at = s.at();
    let t = q.trim();
    if t.contains("(yes/no") {
        About::Trust
    } else if t.eq_ignore_ascii_case(&format!("{at}'s password:")) || t.eq_ignore_ascii_case(&format!("({at}) password:")) {
        About::Password
    } else if t.starts_with("Enter passphrase for key") && !s.key.is_empty() {
        About::Key
    } else {
        About::Other
    }
}

/// Answers the questions of one `ssh.exe`. For each, `ssh.exe` starts `swishell.exe "<question>"`, which brings it here through a pipe.
pub struct Answers {
    name: String,
    stop: Arc<AtomicBool>,
    /// Process number of the `ssh.exe`. 0 until it runs.
    pub ssh: Arc<AtomicU32>,
}

impl Answers {
    pub fn new(s: Server, secret: impl Fn(About) -> Option<String> + Send + 'static, ask: impl Fn(Question) + Send + 'static) -> Result<Answers> {
        struct Pipe(HANDLE);
        unsafe impl Send for Pipe {}
        let a = Answers { name: format!("swishell-ask-{}", session::random()), stop: Default::default(), ssh: Default::default() };
        let pipe = Pipe(session::private_pipe(&a.name, PIPE_ACCESS_DUPLEX)?);
        let (stop, ssh) = (a.stop.clone(), a.ssh.clone());
        thread::spawn(move || {
            let all = pipe;
            let h = all.0;
            let mut used = false;
            loop {
                let there = unsafe { ConnectNamedPipe(h, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED };
                if stop.load(SeqCst) || !there {
                    break;
                }
                if let Some(near) = trusted(h, &ssh)
                    && let Some(text) = hear(h)
                {
                    let about = about(&text, &s);
                    let mut reply = None;
                    if near && !used && matches!(about, About::Password | About::Key) {
                        reply = secret(about);
                        used = reply.is_some();
                    }
                    let reply = reply.or_else(|| {
                        let (tx, rx) = channel();
                        ask(Question { text, about, refused: used && matches!(about, About::Password | About::Key), reply: tx });
                        rx.recv().ok().flatten()
                    });
                    let _ = session::write_all(h, reply.map_or("N".into(), |r| format!("Y{r}")).as_bytes());
                    let _ = unsafe { FlushFileBuffers(h) };
                }
                let _ = unsafe { DisconnectNamedPipe(h) };
            }
            let _ = unsafe { CloseHandle(h) };
        });
        Ok(a)
    }

    pub fn env(&self) -> Vec<(String, String)> {
        let own = std::env::current_exe().map_or(String::new(), |p| p.to_string_lossy().into());
        [("SSH_ASKPASS", own.as_str()), ("SSH_ASKPASS_REQUIRE", "force"), ("SWISHELL_ASK", &self.name)].map(|(k, v)| (k.into(), v.into())).into()
    }
}

impl Drop for Answers {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // Wakes the thread if it waits for the next question.
        drop(open(&self.name));
    }
}

fn open(name: &str) -> std::io::Result<File> {
    std::fs::OpenOptions::new().read(true).write(true).open(format!("\\\\.\\pipe\\{name}"))
}

/// Reads one question: its length in 4 bytes, then the text.
fn hear(h: HANDLE) -> Option<String> {
    let read = |n: usize| {
        let (mut b, mut have) = (vec![0; n], 0);
        while have < n {
            let mut got = 0;
            unsafe { ReadFile(h, Some(&mut b[have..]), Some(&mut got), None) }.ok().filter(|_| got > 0)?;
            have += got as usize;
        }
        Some(b)
    };
    let n = u32::from_le_bytes(read(4)?.try_into().unwrap()) as usize;
    if n > 65536 { None } else { String::from_utf8(read(n)?).ok() }
}

/// The other end is a `swishell.exe` that our `ssh.exe` started. True if it did so itself,
/// false if another program in between did, such as a second `ssh.exe` for a jump server.
fn trusted(h: HANDLE, ssh: &AtomicU32) -> Option<bool> {
    unsafe {
        let mut client = 0;
        GetNamedPipeClientProcessId(h, &mut client).ok()?;
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, client).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let named = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        named.ok()?;
        if !String::from_utf16_lossy(&b[..n as usize]).eq_ignore_ascii_case(&std::env::current_exe().ok()?.to_string_lossy()) {
            return None;
        }
        // ssh.exe can ask before Swishell has noted its number.
        let end = Instant::now() + Duration::from_secs(5);
        while ssh.load(SeqCst) == 0 && Instant::now() < end {
            thread::sleep(Duration::from_millis(5));
        }
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut parents = std::collections::HashMap::new();
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            parents.insert(e.th32ProcessID, e.th32ParentProcessID);
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        let mut at = client;
        for step in 0..8 {
            at = *parents.get(&at)?;
            if at == ssh.load(SeqCst) {
                return Some(step == 0);
            }
        }
        None
    }
}

/// `swishell.exe "<question>"`, started by ssh.exe: hands the question to the window and prints the answer.
pub fn helper(pipe: &str) -> i32 {
    let q = std::env::args().nth(1).unwrap_or_default();
    let Ok(mut f) = open(pipe) else { return 1 };
    let mut b = (q.len() as u32).to_le_bytes().to_vec();
    b.extend(q.as_bytes());
    let mut a = vec![];
    if f.write_all(&b).is_err() {
        return 1;
    }
    // The other end closes after the answer, which counts as an error here.
    let _ = f.read_to_end(&mut a);
    if a.first() != Some(&b'Y') {
        return 1;
    }
    a.push(b'\n');
    let mut out = std::io::stdout();
    if out.write_all(&a[1..]).and_then(|_| out.flush()).is_ok() { 0 } else { 1 }
}

// ---- testing a connection ----

/// Signs in, runs one harmless command and signs out. Returns the version of Bash there, or what went wrong.
pub fn test(s: &Server, a: &Answers, stop: &AtomicBool) -> std::result::Result<String, String> {
    let ssh = crate::app::Kind::Server.program().ok_or(MISSING)?;
    let mut c = Command::new(ssh);
    c.args(["-o", "NumberOfPasswordPrompts=1"]).args(s.args(Some("echo swishell-ok $BASH_VERSION"))).envs(a.env());
    let (code, out, err) = crate::app::quiet(&mut c, Duration::from_secs(600), stop, |pid| a.ssh.store(pid, SeqCst)).ok_or("Cancelled.")?;
    match out.split_once("swishell-ok") {
        Some((_, v)) => Ok(v.trim().into()),
        None if code == 255 => Err(why(&err, s)),
        // Signed in, but the shell there does not understand `echo`.
        None => Ok(String::new()),
    }
}

// ---- sending files ----

/// What the window hears about an upload.
pub enum Step {
    /// Percent.
    At(u8),
    /// These files are on the server already. `true` replaces them.
    Exists(Vec<String>, Sender<bool>),
    /// Number of files, or what went wrong. An empty text: the user stopped it.
    Ended(std::result::Result<usize, String>),
}

/// Runs on the server, with the folder and a code as arguments. First it gets all names and answers with those that exist.
/// Then each file comes as name, size and content. It gets its real name only once it is complete.
/// An existing file is written over in place, so that it keeps its owner and permissions. No single quotes in here.
const TAKE: &str = concat!(
    r#"cd "$0" || exit 3; printf "%s\n" "$1"; "#,
    r#"while IFS= read -r n && [ -n "$n" ]; do if [ -e "$n" ]; then printf "%s\n" "$n"; fi; done; echo; "#,
    r#"while IFS= read -r n && IFS= read -r s; do t=".$n.swishell-part"; "#,
    r#"if [ -d "$n" ]; then echo "a folder there has this name" >&2; exit 4; fi; "#,
    r#"if head -c "$s" >"$t" && [ "$(wc -c <"$t")" -eq "$s" ] && if [ -e "$n" ]; then cat "$t" >"$n"; else mv -- "$t" "$n"; fi; "#,
    r#"then rm -f -- "$t"; echo; else rm -f -- "$t"; exit 4; fi; done"#
);

pub fn take(dir: &str, code: &str) -> String {
    format!("exec sh -c '{TAKE}' '{}' {code}", dir.replace('\'', r"'\''"))
}

/// An `ssh.exe` for `upload` and `download`.
/// `typed`: words of the command that signed in, if the user typed it, and the folder where. Its options count here too.
/// `run`: what the server does.
pub fn carrier(s: &Server, typed: Option<&(Vec<String>, String)>, a: &Answers, run: String) -> std::result::Result<Command, String> {
    let mut c = Command::new(crate::app::Kind::Server.program().ok_or(MISSING)?);
    match typed {
        Some((words, at)) => {
            if std::path::Path::new(at).is_dir() {
                c.current_dir(at);
            }
            // The first sign-in holds the forwarded ports already.
            c.args(words).args(["-T", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3", "-o", "StrictHostKeyChecking=ask", "-o", "ClearAllForwardings=yes", &run])
        }
        None => c.args(s.args(Some(&run))),
    };
    c.envs(a.env());
    Ok(c)
}

/// Fetches one file from the folder `dir` on the server.
pub fn download(mut c: Command, s: &Server, code: &str, to: &std::path::Path, stop: &AtomicBool, started: impl FnOnce(u32)) -> std::result::Result<(), String> {
    let mut c = c.creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("ssh.exe could not start: {e}"))?;
    started(c.id());
    let (mut from, mut err) = (BufReader::new(c.stdout.take().unwrap()), c.stderr.take().unwrap());
    let said = thread::spawn(move || {
        let mut b = vec![];
        let _ = err.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    let part = to.with_file_name(format!("{}.swishell-part", to.file_name().unwrap_or_default().to_string_lossy()));
    let mut ready = false;
    let mut go = || -> std::io::Result<bool> {
        let mut l = vec![];
        // A greeting of the server may come first.
        while !String::from_utf8_lossy(&l).trim_end().ends_with(code) {
            l.clear();
            if from.read_until(b'\n', &mut l)? == 0 {
                return Ok(false);
            }
        }
        ready = true;
        l.clear();
        from.read_until(b'\n', &mut l)?;
        let size: u64 = String::from_utf8_lossy(&l).trim().parse().map_err(|_| std::io::Error::other("the server gave no size"))?;
        let got = std::io::copy(&mut from, &mut File::create(&part)?)?;
        Ok(got == size)
    };
    let r = go();
    if stop.load(SeqCst) || r.is_err() {
        let _ = c.kill();
    }
    let code = c.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    let said = said.join().unwrap_or_default();
    if let (Ok(true), true) = (&r, code == 0) {
        return std::fs::rename(&part, to).map_err(|e| format!("The file could not be saved: {e}"));
    }
    let _ = std::fs::remove_file(&part);
    Err(match r {
        Err(e) => format!("The file could not be saved: {e}"),
        _ if code == 5 => "There is no such file in this folder.".into(),
        _ if code == 3 => "The folder cannot be opened with this sign-in.".into(),
        _ if !ready => why(&said, s),
        _ if said.contains("ermission denied") => "This user may not read the file.".into(),
        _ => "The connection was lost.".into(),
    })
}

/// Runs on the server for `download`.
pub fn give(dir: &str, name: &str, code: &str) -> String {
    let q = |t: &str| t.replace('\'', r"'\''");
    format!("exec sh -c 'cd \"$0\" || exit 3; [ -f \"$1\" ] || exit 5; printf \"%s\\n\" \"$2\"; wc -c <\"$1\" && exec cat <\"$1\"' '{}' '{}' {code}", q(dir), q(name))
}

/// Sends files through `c`, which runs `take` on the server. Nothing there is replaced without a yes.
pub fn upload(mut c: Command, s: &Server, code: &str, files: &[PathBuf], stop: &Arc<AtomicBool>, started: impl FnOnce(u32), tell: impl Fn(Step)) -> std::result::Result<usize, String> {
    let mut open = vec![];
    for p in files {
        let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let (size, f) = File::open(p).and_then(|f| Ok((f.metadata()?.len(), f))).map_err(|e| format!("{name} cannot be read: {e}"))?;
        open.push((name, size, f));
    }
    let all = open.iter().map(|f| f.1).sum::<u64>().max(1);
    let mut c = c.creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("ssh.exe could not start: {e}"))?;
    started(c.id());
    let (mut to, from, mut err) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()), c.stderr.take().unwrap());
    let said = thread::spawn(move || {
        let mut b = vec![];
        let _ = err.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    // Ends ssh.exe when the user cancels. The work below may hang in a slow connection at that moment.
    let halt = stop.clone();
    let end = thread::spawn(move || {
        loop {
            match c.try_wait() {
                Ok(Some(s)) => return s.code().unwrap_or(-1),
                Ok(None) if halt.load(SeqCst) => drop(c.kill()),
                Ok(None) => {}
                Err(_) => return -1,
            }
            thread::sleep(Duration::from_millis(30));
        }
    });

    let (mut ready, mut at, mut sent) = (false, String::new(), 0);
    let mut lines = from.split(b'\n');
    let mut line = || lines.next().unwrap_or(Err(std::io::ErrorKind::UnexpectedEof.into())).map(|l| String::from_utf8_lossy(&l).into_owned());
    let mut go = || -> std::io::Result<()> {
        to.write_all(open.iter().map(|f| f.0.clone() + "\n").chain(["\n".into()]).collect::<String>().as_bytes())?;
        while !line()?.ends_with(code) {}
        ready = true;
        let mut there = vec![];
        loop {
            match line()? {
                l if l.is_empty() => break,
                l => there.push(l),
            }
        }
        if !there.is_empty() {
            let (tx, rx) = channel();
            tell(Step::Exists(there, tx));
            if !rx.recv().unwrap_or(false) {
                stop.store(true, SeqCst);
                return Err(std::io::ErrorKind::Interrupted.into());
            }
        }
        let (mut b, mut done, mut shown) = (vec![0; 1 << 16], 0, 0);
        for (name, size, f) in &mut open {
            at = name.clone();
            to.write_all(format!("{name}\n{size}\n").as_bytes())?;
            let mut left = *size;
            while left > 0 {
                let most = left.min(b.len() as u64) as usize;
                let n = f.read(&mut b[..most]).map_err(|e| std::io::Error::other(format!("{name} could not be read: {e}")))?;
                if n == 0 {
                    return Err(std::io::Error::other(format!("{name} became shorter while Swishell read it.")));
                }
                to.write_all(&b[..n])?;
                (left, done) = (left - n as u64, done + n as u64);
                let p = (done * 100 / all) as u8;
                if std::mem::replace(&mut shown, p) != p {
                    tell(Step::At(p));
                }
            }
            // The server answers once the file is complete.
            line()?;
            sent += 1;
        }
        Ok(())
    };
    let r = go();
    let halted = stop.load(SeqCst);
    drop(to);
    // ssh.exe ends by itself now. If it does not, it gets two seconds.
    let late = Instant::now() + Duration::from_secs(2);
    while !end.is_finished() && Instant::now() < late {
        thread::sleep(Duration::from_millis(20));
    }
    stop.store(true, SeqCst);
    let (exit, said) = (end.join().unwrap_or(-1), said.join().unwrap_or_default());
    let Err(e) = r else { return Ok(sent) };
    if halted {
        return Err(String::new());
    }
    let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("the server gave no reason");
    let why = match () {
        _ if !ready && exit == 3 => "The folder cannot be opened with this sign-in.".into(),
        _ if !ready => why(&said, s),
        _ if e.kind() == std::io::ErrorKind::Other => e.to_string(),
        _ if exit == 255 => format!("The connection was lost. {at} was not uploaded."),
        _ if said.contains("No space left") => format!("The disk of the server is full. {at} was not uploaded."),
        _ if said.contains("ermission denied") => format!("{at} was not uploaded. This user may not write here."),
        _ => format!("{at} was not uploaded: {}", session::clean(last)),
    };
    Err(if sent > 0 { format!("{why}\n\n{sent} of {} files were uploaded before.", files.len()) } else { why })
}

pub const MISSING: &str = "Windows' SSH program is missing. Add \"OpenSSH Client\" under Settings, System, Optional features.";

/// Turns the last words of ssh.exe into something the user can act on.
pub fn why(err: &str, s: &Server) -> String {
    let has = |t: &str| err.contains(t);
    if has("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        let at = if s.port == 22 { s.host.clone() } else { format!("[{}]:{}", s.host, s.port) };
        return format!("The key of this server has changed. Either the server was set up again, or someone is in between. No password was sent. If you know why it changed, run this and connect again: ssh-keygen -R \"{at}\"");
    }
    let said = [
        ("Host key verification failed", "Not connected, because the server's key was not trusted."),
        ("Could not resolve hostname", "Address not found. Check the spelling."),
        ("Connection refused", "The server is there, but does not accept SSH on this port."),
        ("onnection timed out", "No answer from the server within 10 seconds."),
        ("invalid format", "Swishell could not read the key file. It may be the public half (.pub) or not a key."),
        ("bad permissions", "Windows' SSH refuses this key file, because other users of this PC can read it."),
        ("Permission denied", if s.key.is_empty() { "Wrong user or password." } else { "The server does not accept this key file for this user." }),
        ("Too many authentication failures", "The server gave up after too many tries."),
    ];
    if let Some((_, t)) = said.iter().find(|(k, _)| has(k)) {
        return (*t).into();
    }
    let last = err.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if last.is_empty() { "The connection failed.".into() } else { format!("The connection failed: {}", session::clean(last)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_addresses_and_commands() {
        let r = |t: &str| read(t).map(|s| (s.user, s.host, s.port, s.key)).unwrap_or_default();
        let e = |u: &str, h: &str, p: u16, k: &str| (u.to_string(), h.to_string(), p, k.to_string());
        assert_eq!(r(" root@10.0.0.1 "), e("root", "10.0.0.1", 22, ""));
        assert_eq!(r("root@host:2222"), e("root", "host", 2222, ""));
        assert_eq!(r("root@[::1]:2222"), e("root", "::1", 2222, ""));
        assert_eq!(r("root@fe80::1"), e("root", "fe80::1", 22, ""));
        assert_eq!(r("ssh://me@host:23/"), e("me", "host", 23, ""));
        assert_eq!(r("ssh -i \"C:\\my keys\\a.pem\" -p2200 ubuntu@host uptime"), e("ubuntu", "host", 2200, "C:\\my keys\\a.pem"));
        assert_eq!(r("ssh.exe -Ct -l me -o Port=5 -- host"), e("me", "host", 5, ""));
        assert_eq!(r("two words"), Default::default());
        assert_eq!(parse("ssh -p 23 -i 'my key' a@b -t top").unwrap().1, ["-p", "23", "-i", "my key", "a@b"]);
        assert!(typed("ssh a@b").is_some() && typed("ssh a@b | cat").is_none() && typed("ssh-keygen").is_none() && typed("git push").is_none());
    }

    #[test]
    fn refuses_addresses_that_are_options() {
        let s = |u: &str, h: &str| Server { user: u.into(), host: h.into(), port: 22, ..Default::default() }.check().is_ok();
        assert!(s("root", "host.example") && !s("root", "-oProxyCommand=calc") && !s("-x", "h") && !s("a", "b c") && !s("", "h") && !s("a", "b\n"));
    }

    #[test]
    fn gives_the_password_only_to_its_own_server() {
        let s = Server { user: "me".into(), host: "h1".into(), port: 22, ..Default::default() };
        assert_eq!(about("me@h1's password: ", &s), About::Password);
        assert_eq!(about("(me@h1) Password: ", &s), About::Password);
        assert_eq!(about("me@h2's password: ", &s), About::Other);
        assert_eq!(about("(me@h2) me@h1's password: ", &s), About::Other);
        assert_eq!(about("(me@h1) Verification code: ", &s), About::Other);
        assert_eq!(about("Are you sure you want to continue connecting (yes/no/[fingerprint])? ", &s), About::Trust);
    }

    /// Runs the server's side in Git Bash on this PC.
    #[test]
    fn uploads_files() {
        let Some(bash) = crate::app::Kind::GitBash.program() else { return };
        let d = std::env::temp_dir().join(format!("swishell-upload-{}", std::process::id()));
        let to = d.join("it's there");
        std::fs::create_dir_all(&to).unwrap();
        let big: Vec<u8> = (0..300_000u32).map(|i| (i * 7 >> 3) as u8).collect();
        std::fs::write(d.join("a b.bin"), &big).unwrap();
        std::fs::write(d.join("$x.txt"), "new\n").unwrap();
        std::fs::write(d.join("empty"), "").unwrap();
        std::fs::write(to.join("$x.txt"), "old").unwrap();
        let go = |dir: &std::path::Path, yes: bool| {
            let mut c = Command::new(&bash);
            c.args(["-c", &format!("echo Welcome; {}", take(&dir.to_string_lossy().replace('\\', "/"), "CODE"))]);
            let files = ["a b.bin", "$x.txt", "empty"].map(|n| d.join(n));
            upload(c, &Server::default(), "CODE", &files, &Default::default(), |_| (), |s| {
                if let Step::Exists(n, reply) = s {
                    assert_eq!(n, ["$x.txt"]);
                    reply.send(yes).unwrap();
                }
            })
        };
        let count = || std::fs::read_dir(&to).unwrap().count();
        assert_eq!(go(&to, false), Err(String::new()));
        assert_eq!((std::fs::read(to.join("$x.txt")).unwrap(), count()), (b"old".to_vec(), 1));
        assert_eq!(go(&to, true), Ok(3));
        assert!(std::fs::read(to.join("a b.bin")).unwrap() == big && std::fs::read(to.join("$x.txt")).unwrap() == b"new\n" && count() == 3);
        assert!(go(&d.join("missing"), true).unwrap_err().contains("cannot be opened"));
        let get = |name: &str| {
            let mut c = Command::new(&bash);
            c.args(["-c", &format!("echo Welcome; {}", give(&to.to_string_lossy().replace('\\', "/"), name, "CODE"))]);
            download(c, &Server::default(), "CODE", &d.join("back"), &Default::default(), |_| ())
        };
        assert_eq!(get("a b.bin"), Ok(()));
        assert!(std::fs::read(d.join("back")).unwrap() == big && get("no").unwrap_err().contains("no such file"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn imports_a_config_file() {
        let v = import("# mine\nHost web web2\n  HostName 10.0.0.1\n  User=root\n  Port 2222\nHost *\n  User x\n\nHost \"db\"\n IdentityFile ~/.ssh/id\n");
        assert_eq!(v.iter().map(|s| (s.name.as_str(), s.host.as_str(), s.user.as_str(), s.port)).collect::<Vec<_>>(), [("web", "10.0.0.1", "root", 2222), ("web2", "10.0.0.1", "root", 2222), ("db", "db", "", 22)]);
        assert!(v[2].key.ends_with("\\.ssh\\id") && !v[2].key.contains('~'));
    }

    #[test]
    fn keeps_a_password() {
        let s = Server { user: "swishell-self-check".into(), host: format!("test-{}.invalid", std::process::id()), port: 1, ..Default::default() };
        assert!(keep(&s, "p ä$\"'") && kept(&s).as_deref() == Some("p ä$\"'"));
        forget(&s);
        assert_eq!(kept(&s), None);
    }
}
