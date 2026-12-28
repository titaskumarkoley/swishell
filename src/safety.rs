//! Commands that destroy something, and secrets on the screen.

use std::ops::Range;

/// Says what a command would destroy, if it is one that people regret.
/// ponytail: looks at the words only. A command hidden in a script or a variable is not found.
pub fn destructive(cmd: &str) -> Option<&'static str> {
    // Each command of a line on its own.
    cmd.split(['\n', ';', '|', '&']).find_map(|c| {
        let low = c.to_lowercase();
        let mut w: Vec<&str> = low.split_whitespace().map(|w| w.trim_matches(['"', '\'', '(', ')'])).collect();
        while let Some(f) = w.first() {
            if ["sudo", "doas", "time", "nohup", "env", "command"].contains(f) || f.contains('=') && !f.starts_with('-') {
                w.remove(0);
                while let Some(o) = w.first().copied().filter(|x| x.starts_with('-')) {
                    // sudo -u name
                    w.drain(..if ["-u", "-g", "-h", "-p"].contains(&o) { 2.min(w.len()) } else { 1 });
                }
            } else {
                break;
            }
        }
        let first = *w.first()?;
        let first = first.rsplit(['/', '\\']).next().unwrap_or(first).trim_end_matches(".exe");
        let rest = &w[1..];
        let has = |x: &str| rest.contains(&x);
        let plain: Vec<&str> = rest.iter().copied().filter(|x| !x.starts_with('-')).collect();
        let sub = |i: usize| plain.get(i).copied().unwrap_or("");
        // -rf, -fr, -r -f
        let flag = |f: char| rest.iter().any(|x| x.starts_with('-') && !x.starts_with("--") && x.contains(f));
        match first {
            "rm" if (flag('r') || has("--recursive")) && (flag('f') || has("--force")) => Some("This deletes folders with everything in them. They do not go to a recycle bin."),
            "remove-item" | "ri" | "rd" | "rmdir" | "del" if rest.iter().any(|x| x.len() > 2 && "-recurse".starts_with(x) || *x == "/s") => Some("This deletes folders with everything in them. They do not go to the recycle bin."),
            "mkfs" | "wipefs" | "shred" | "fdisk" | "parted" | "diskpart" => Some("This can erase a whole disk."),
            _ if first.starts_with("mkfs.") => Some("This erases a whole disk."),
            "format" if rest.iter().any(|x| x.ends_with(':')) => Some("This erases a whole disk."),
            "dd" if rest.iter().any(|x| x.starts_with("of=/dev/")) => Some("This writes straight onto a disk."),
            "shutdown" | "reboot" | "halt" | "poweroff" | "stop-computer" | "restart-computer" => Some("This stops the whole machine."),
            // An option such as `-n prod` can come first.
            "kubectl" | "oc" | "k" if plain.iter().take(3).any(|x| *x == "delete" || *x == "drain") => Some("This removes things from the cluster."),
            "helm" if ["uninstall", "delete", "rollback"].contains(&sub(0)) => Some("This removes or replaces a running release."),
            "pm2" if ["delete", "del", "kill"].contains(&sub(0)) || sub(0) == "stop" && sub(1) == "all" => Some("This stops running programs of pm2."),
            "systemctl" | "service" if rest.iter().any(|x| ["stop", "disable", "mask"].contains(x)) => Some("This stops a service."),
            "docker" | "podman" if sub(1) == "prune" || ["volume", "image", "container", "network"].contains(&sub(0)) && sub(1) == "rm" || ["rm", "rmi", "kill"].contains(&sub(0)) => Some("This removes containers, images or data."),
            "docker" | "podman" if sub(0) == "compose" && sub(1) == "down" => Some("This stops and removes all containers of the project."),
            "docker-compose" if sub(0) == "down" => Some("This stops and removes all containers of the project."),
            "terraform" | "tofu" | "pulumi" | "cdk" if has("destroy") => Some("This removes real infrastructure."),
            "git" if has("push") && (has("--force") || flag('f') || rest.iter().any(|x| x.starts_with('+'))) => Some("This replaces commits on the remote. Work of others can get lost."),
            "git" if has("reset") && has("--hard") || has("clean") && flag('f') => Some("This throws away changes that are not committed."),
            "chmod" | "chown" if (flag('r') || rest.contains(&"--recursive")) && rest.iter().any(|x| *x == "/" || *x == "/*") => Some("This changes the permissions of the whole system."),
            "crontab" if flag('r') => Some("This removes all scheduled jobs of this user."),
            _ if ["mysql", "psql", "sqlite3", "mongosh", "redis-cli"].contains(&first) || first == "drop" || first == "truncate" => {
                ["drop table", "drop database", "drop schema", "truncate ", "delete from", "flushall", "flushdb", "dropdatabase"].iter().any(|x| low.contains(x)).then_some("This deletes data from a database.")
            }
            _ => None,
        }
    })
}

/// Names whose value is secret, in lower case.
const NAMES: &[&str] = &["password", "passwd", "passphrase", "secret", "token", "api_key", "apikey", "api-key", "access_key", "private_key", "client_secret", "credentials", "auth_key"];

/// Beginnings of well-known keys, and the least length of the whole.
const STARTS: &[(&str, usize)] = &[
    ("sk-", 20), ("sk_live_", 16), ("sk_test_", 16), ("rk_live_", 16), ("pk_live_", 16), ("ghp_", 30), ("gho_", 30), ("ghs_", 30), ("ghu_", 30), ("github_pat_", 30), ("glpat-", 20), ("xoxb-", 20), ("xoxp-", 20), ("xoxa-", 20), ("AKIA", 20), ("ASIA", 20),
    ("AIza", 35), ("ya29.", 20), ("eyJ", 40), ("npm_", 30), ("pypi-", 30), ("dop_v1_", 30), ("SG.", 40), ("hf_", 30), ("whsec_", 20), ("shpat_", 30), ("AGE-SECRET-KEY-", 30),
];

/// The parts of a line that hold a secret.
pub fn secrets(l: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    // Most lines hold nothing. This keeps them cheap.
    if l.len() < 8 {
        return out;
    }
    if l.contains("-----BEGIN") && l.contains("PRIVATE KEY") {
        out.push(0..l.len());
        return out;
    }
    // A line out of the middle of a private key: nothing but base64 of the usual width.
    let t = l.trim();
    if (60..=76).contains(&t.len()) && !t.starts_with('/') && t.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)) && [char::is_lowercase, char::is_uppercase, char::is_numeric].iter().all(|f| t.contains(*f)) {
        out.push(0..l.len());
        return out;
    }
    let part = |c: char| c.is_ascii_alphanumeric() || "_-./+=~".contains(c);
    for (s, least) in STARTS {
        for (i, _) in l.match_indices(s) {
            if l[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            let n = l[i..].find(|c| !part(c)).unwrap_or(l.len() - i);
            if n >= *least {
                out.push(i + s.len()..i + n);
            }
        }
    }
    // name=value, "name": "value", --name value
    let low = l.to_ascii_lowercase();
    for name in NAMES {
        for (i, _) in low.match_indices(name) {
            let mut at = i + name.len();
            // The rest of a longer name, such as TOKEN_PROD.
            at += low[at..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(low.len() - at);
            let after = &low[at..];
            let gap = after.len() - after.trim_start_matches(['"', '\'']).trim_start().trim_start_matches([':', '=']).trim_start().trim_start_matches(['"', '\'']).len();
            let sign = after[..gap].contains([':', '=']);
            // "--password x" has no sign between, normal sentences do not start with dashes.
            let option = l[..i].ends_with("--") || l[..i].rsplit(char::is_whitespace).next().is_some_and(|w| w.starts_with("--"));
            if !(sign || option && gap > 0) {
                continue;
            }
            let from = at + gap;
            let n = l[from..].find(|c: char| c.is_whitespace() || "\"',;".contains(c)).unwrap_or(l.len() - from);
            let v = &l[from..from + n];
            if n >= 4 && !["true", "false", "null", "none", "undefined"].contains(&v.to_ascii_lowercase().as_str()) && !v.starts_with(['$', '<', '{', '*']) {
                out.push(from..from + n);
            }
        }
    }
    // https://user:password@host
    for (i, _) in l.match_indices("://") {
        let rest = &l[i + 3..];
        let end = rest.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(rest.len());
        if let Some(at) = rest[..end].rfind('@')
            && let Some(colon) = rest[..at].find(':')
            && at > colon + 1
        {
            out.push(i + 3 + colon + 1..i + 3 + at);
        }
    }
    out.sort_by_key(|r| r.start);
    out
}

/// The text with its secrets as dots.
pub fn masked(t: &str) -> String {
    let mut inside = false;
    t.split('\n').map(|l| {
        // All lines of a private key.
        if l.contains("-----BEGIN") && l.contains("PRIVATE KEY") {
            inside = true;
        }
        if inside {
            inside = !l.contains("-----END");
            return "••••••••".into();
        }
        let mut o = String::with_capacity(l.len());
        let mut at = 0;
        for r in secrets(l) {
            if r.start >= at {
                o.push_str(&l[at..r.start]);
                o.push_str("••••••••");
                at = r.end;
            } else {
                at = at.max(r.end);
            }
        }
        o + &l[at..]
    }).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_destructive_commands() {
        for c in ["rm -rf build", "sudo rm -r -f /var/x", "cd a && rm -fr *", "/bin/rm --recursive --force x", "Remove-Item x -Recurse", "kubectl -n prod delete pod x", "pm2 delete all", "pm2 stop all", "git push -f origin main", "git push --force", "git reset --hard HEAD~1", "git clean -fd", "docker system prune", "docker compose down",
            "mysql -e 'DROP TABLE users'", "terraform destroy", "sudo -u root systemctl stop nginx", "FOO=1 reboot", "dd if=x of=/dev/sda", "mkfs.ext4 /dev/sdb1", "echo y | crontab -r"] {
            assert!(destructive(c).is_some(), "{c}");
        }
        for c in ["rm x.txt", "rm -r dir", "git push origin main", "kubectl get pods", "pm2 restart api", "docker ps", "echo rm -rf", "grep -rf list x", "git reset file", "ls", "", "systemctl status nginx", "npm run format", "Remove-Item x", "dd if=/dev/zero of=file"] {
            assert_eq!(destructive(c), None, "{c}");
        }
    }

    #[test]
    fn hides_secrets() {
        assert_eq!(masked("export API_KEY=abcd1234 x"), "export API_KEY=•••••••• x");
        assert_eq!(masked("  \"client_secret\": \"s3cr3t!\","), "  \"client_secret\": \"••••••••\",");
        assert_eq!(masked("postgres://me:hunter2@db:5432/x"), "postgres://me:••••••••@db:5432/x");
        assert_eq!(masked("mysql --password hunter2 -u me"), "mysql --password •••••••• -u me");
        assert_eq!(masked(&format!("key sk-{} end", "a1B2".repeat(8))), "key sk-•••••••• end");
        assert_eq!(masked("a\n-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\nb"), "a\n••••••••\n••••••••\n••••••••\nb");
        assert_eq!(masked(&"aB3+".repeat(16)), "••••••••");
        assert_eq!(masked(&"0a1b".repeat(16)), "0a1b".repeat(16), "a SHA-256 checksum is no secret");
        for t in ["Enter your password to go on", "token: true", "password=$PASS", "the secret of good food", "git commit -m 'reset password form'", "é password é", "sk-learn"] {
            assert_eq!(masked(t), t);
        }
    }
}
