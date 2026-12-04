//! A small reader for `~/.ssh/config`, covering what a clone needs to reach a
//! host the way `ssh` would: `Host` blocks (with `*`, `?` and `!` patterns),
//! `HostName`, `Port`, `User`, `IdentityFile`, and `Include`. libgit2's SSH
//! transport reads none of this on its own.

use std::path::{Path, PathBuf};

/// Settings that apply to one host alias. As in `ssh`, the first value seen
/// for a keyword wins, except `IdentityFile`, which accumulates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostConfig {
    pub hostname: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub identity_files: Vec<PathBuf>,
}

const MAX_INCLUDE_DEPTH: usize = 8;

/// Settings for `host` from `~/.ssh/config`, or defaults when there is none.
pub fn load_for_host(host: &str) -> HostConfig {
    let Some(home) = home_dir() else {
        return HostConfig::default();
    };
    let path = home.join(".ssh").join("config");
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_for_host(&text, host, &home),
        Err(_) => HostConfig::default(),
    }
}

/// The user's home directory (`HOME`, or `USERPROFILE` on Windows).
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Resolve `host` against config text. `home` anchors `~` and relative
/// `Include` paths (which are relative to `~/.ssh`).
pub fn parse_for_host(text: &str, host: &str, home: &Path) -> HostConfig {
    let mut out = HostConfig::default();
    apply(text, host, home, &mut out, 0);
    let target = out.hostname.clone().unwrap_or_else(|| host.to_string());
    let user = out.user.clone().unwrap_or_default();
    for f in &mut out.identity_files {
        *f = expand_tokens(&f.to_string_lossy(), home, &target, &user);
    }
    out
}

fn apply(text: &str, host: &str, home: &Path, out: &mut HostConfig, depth: usize) {
    // Lines before the first Host block apply to every host.
    let mut active = true;
    for line in text.lines() {
        let Some((key, value)) = split_line(line) else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "host" => active = host_matches(&value, host),
            // Match criteria are not evaluated; skip those blocks entirely.
            "match" => active = false,
            _ if !active => {}
            "hostname" => {
                out.hostname.get_or_insert(value);
            }
            "port" => {
                if out.port.is_none() {
                    out.port = value.parse().ok();
                }
            }
            "user" => {
                out.user.get_or_insert(value);
            }
            "identityfile" => out.identity_files.push(PathBuf::from(value)),
            "include" if depth < MAX_INCLUDE_DEPTH => {
                for path in include_paths(&value, home) {
                    if let Ok(t) = std::fs::read_to_string(&path) {
                        apply(&t, host, home, out, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Split `Keyword value` or `Keyword=value`, dropping comments and quotes.
fn split_line(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let idx = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = &line[..idx];
    let value = line[idx..]
        .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
        .trim();
    let value = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value);
    Some((key.to_string(), value.to_string()))
}

/// `Host` patterns: whitespace-separated, any positive match wins unless a
/// negated (`!`) pattern also matches.
fn host_matches(patterns: &str, host: &str) -> bool {
    let mut matched = false;
    for p in patterns.split_whitespace() {
        if let Some(neg) = p.strip_prefix('!') {
            if glob_match(neg, host) {
                return false;
            }
        } else if glob_match(p, host) {
            matched = true;
        }
    }
    matched
}

/// Case-insensitive glob supporting `*` and `?`.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

fn include_paths(value: &str, home: &Path) -> Vec<PathBuf> {
    value
        .split_whitespace()
        .flat_map(|v| {
            let p = expand_tilde(v, home);
            let p = if p.is_absolute() {
                p
            } else {
                home.join(".ssh").join(p)
            };
            match glob::glob(&p.to_string_lossy()) {
                Ok(paths) => paths.filter_map(Result::ok).collect::<Vec<_>>(),
                Err(_) => vec![p],
            }
        })
        .collect()
}

fn expand_tilde(value: &str, home: &Path) -> PathBuf {
    match value.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if value == "~" => home.to_path_buf(),
        None => PathBuf::from(value),
    }
}

/// Expand `~` and the `%d` (home), `%h` (host), `%r` (user), `%%` tokens.
fn expand_tokens(value: &str, home: &Path, host: &str, user: &str) -> PathBuf {
    let mut s = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            s.push(c);
            continue;
        }
        match chars.next() {
            Some('d') => s.push_str(&home.to_string_lossy()),
            Some('h') => s.push_str(host),
            Some('r') => s.push_str(user),
            Some('%') => s.push('%'),
            Some(other) => {
                s.push('%');
                s.push(other);
            }
            None => s.push('%'),
        }
    }
    expand_tilde(&s, home)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "\
# global defaults
IdentityFile ~/.ssh/global_key

Host github-work
    HostName github.com
    User git
    IdentityFile ~/.ssh/work_ed25519

Host github.com
    HostName ssh.github.com
    Port 443
    IdentityFile=\"%d/.ssh/gh_%h\"

Host *.internal !secret.internal
    User deploy

Match host foo
    IdentityFile ~/.ssh/never

Host *
    User fallback
";

    #[test]
    fn alias_resolves_hostname_user_and_keys() {
        let home = Path::new("/home/u");
        let c = parse_for_host(CONFIG, "github-work", home);
        assert_eq!(c.hostname.as_deref(), Some("github.com"));
        assert_eq!(c.user.as_deref(), Some("git"));
        assert_eq!(c.port, None);
        assert_eq!(
            c.identity_files,
            vec![
                PathBuf::from("/home/u/.ssh/global_key"),
                PathBuf::from("/home/u/.ssh/work_ed25519"),
            ]
        );
    }

    #[test]
    fn port_443_setup_and_token_expansion() {
        let c = parse_for_host(CONFIG, "github.com", Path::new("/h"));
        assert_eq!(c.hostname.as_deref(), Some("ssh.github.com"));
        assert_eq!(c.port, Some(443));
        // First User seen wins: the trailing Host * block.
        assert_eq!(c.user.as_deref(), Some("fallback"));
        assert!(c
            .identity_files
            .contains(&PathBuf::from("/h/.ssh/gh_ssh.github.com")));
        assert!(!c.identity_files.iter().any(|p| p.ends_with("never")));
    }

    #[test]
    fn negated_patterns_and_wildcards() {
        let home = Path::new("/h");
        assert_eq!(
            parse_for_host(CONFIG, "db.internal", home).user.as_deref(),
            Some("deploy")
        );
        assert_eq!(
            parse_for_host(CONFIG, "secret.internal", home)
                .user
                .as_deref(),
            Some("fallback")
        );
        assert!(glob_match("gith?b.*", "GitHub.com"));
        assert!(!glob_match("*.org", "github.com"));
    }

    #[test]
    fn include_is_read_relative_to_ssh_dir() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh").join("conf.d");
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::write(
            ssh.join("work.conf"),
            "Host gl\n  HostName gitlab.com\n  IdentityFile ~/.ssh/gl\n",
        )
        .unwrap();
        let c = parse_for_host("Include conf.d/*.conf\n", "gl", dir.path());
        assert_eq!(c.hostname.as_deref(), Some("gitlab.com"));
        assert_eq!(c.identity_files, vec![dir.path().join(".ssh/gl")]);
    }
}
