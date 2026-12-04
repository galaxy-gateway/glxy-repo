//! Git remote URL handling for clones: SSH URL parsing, the
//! `url.<base>.insteadOf` / `pushInsteadOf` rewrites the git CLI applies, and
//! the HTTPS equivalent of an SSH URL on a known forge.

/// The parts of an SSH remote, from either `ssh://[user@]host[:port]/path` or
/// the scp-like `[user@]host:path` form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshUrl {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    /// Path as written. For the scp-like form it has no leading slash.
    pub path: String,
    /// True for the scp-like form, which has no room for a port.
    pub scp_like: bool,
}

impl SshUrl {
    /// Render back to a URL, picking the scp-like form when it can express it.
    pub fn render(&self) -> String {
        let user = self
            .user
            .as_deref()
            .map(|u| format!("{}@", u))
            .unwrap_or_default();
        if self.scp_like && self.port.is_none() {
            return format!("{}{}:{}", user, self.host, self.path);
        }
        let port = self.port.map(|p| format!(":{}", p)).unwrap_or_default();
        // An scp-like path with no leading slash is home-relative. That is
        // spelled /~/path (libgit2 and OpenSSH both read it that way).
        // Known forges are the exception: their scp paths are already
        // absolute from the repo root, and GitHub rejects ~/org/repo.git
        // as "not a valid repository name".
        let path = if self.scp_like && !self.path.starts_with('/') {
            if known_forge_https_host(&self.host).is_some() {
                format!("/{}", self.path)
            } else {
                format!("/~/{}", self.path)
            }
        } else {
            self.path.clone()
        };
        format!("ssh://{}{}{}{}", user, self.host, port, path)
    }
}

/// Parse an SSH remote URL. Returns `None` for every other transport.
pub fn parse_ssh(url: &str) -> Option<SshUrl> {
    for scheme in ["ssh://", "git+ssh://", "ssh+git://"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            let (authority, path) = rest.split_at(rest.find('/')?);
            let (user, hostport) = split_user(authority);
            let (host, port) = match hostport.rsplit_once(':') {
                Some((h, p)) if !h.is_empty() => (h, Some(p.parse().ok()?)),
                _ => (hostport, None),
            };
            if host.is_empty() {
                return None;
            }
            return Some(SshUrl {
                user,
                host: host.to_string(),
                port,
                path: path.to_string(),
                scp_like: false,
            });
        }
    }
    if url.contains("://") {
        return None;
    }
    // scp-like: a colon before any slash. A single letter before the colon is
    // a Windows drive (C:\x), not a host.
    let colon = url.find(':')?;
    if url.find('/').is_some_and(|slash| slash < colon) {
        return None;
    }
    let (authority, path) = (&url[..colon], &url[colon + 1..]);
    let (user, host) = split_user(authority);
    if host.len() <= 1 || path.is_empty() {
        return None;
    }
    Some(SshUrl {
        user,
        host: host.to_string(),
        port: None,
        path: path.to_string(),
        scp_like: true,
    })
}

fn split_user(authority: &str) -> (Option<String>, &str) {
    match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u.to_string()), h),
        None => (None, authority),
    }
}

/// Whether `url` uses the SSH transport.
pub fn is_ssh(url: &str) -> bool {
    parse_ssh(url).is_some()
}

/// The HTTPS host serving the same repositories as an SSH host, for the
/// public forges whose SSH and HTTPS paths line up.
pub fn known_forge_https_host(ssh_host: &str) -> Option<&'static str> {
    match ssh_host.to_ascii_lowercase().as_str() {
        "github.com" | "ssh.github.com" => Some("github.com"),
        "gitlab.com" | "altssh.gitlab.com" => Some("gitlab.com"),
        "bitbucket.org" | "altssh.bitbucket.org" => Some("bitbucket.org"),
        "codeberg.org" => Some("codeberg.org"),
        "git.sr.ht" => Some("git.sr.ht"),
        _ => None,
    }
}

/// The HTTPS form of an SSH URL. Known forges map to their HTTPS host; any
/// other host maps to `https://<host>/<path>` only when `any_host` is set
/// (the user asked for HTTPS explicitly), since self-hosted servers often
/// serve HTTPS on a different path.
pub fn to_https(url: &str, any_host: bool) -> Option<String> {
    let ssh = parse_ssh(url)?;
    let host = match known_forge_https_host(&ssh.host) {
        Some(h) => h.to_string(),
        None if any_host => ssh.host.clone(),
        None => return None,
    };
    Some(format!(
        "https://{}/{}",
        host,
        ssh.path.trim_start_matches('/').trim_start_matches("~/")
    ))
}

/// Which side of a remote a URL is used for. Push consults `pushInsteadOf`
/// before `insteadOf`, the same as the git CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Fetch,
    Push,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    base: String,
    prefix: String,
    push: bool,
}

/// The `url.<base>.insteadOf` and `url.<base>.pushInsteadOf` rules from git
/// config.
#[derive(Debug, Clone, Default)]
pub struct UrlRewrites {
    rules: Vec<Rule>,
}

/// A rewritten URL and the config key responsible for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewritten {
    pub url: String,
    pub rule: String,
}

impl UrlRewrites {
    /// Load rules from the user's global, XDG, and system git config.
    pub fn from_git_config() -> Self {
        let mut entries = Vec::new();
        if let Ok(cfg) = git2::Config::open_default() {
            if let Ok(iter) = cfg.entries(Some(r"^url\..*insteadof$")) {
                let _ = iter.for_each(|e| {
                    if let (Ok(k), Ok(v)) = (e.name(), e.value()) {
                        entries.push((k.to_string(), v.to_string()));
                    }
                });
            }
        }
        Self::from_entries(entries)
    }

    /// Build from `(key, value)` config pairs such as
    /// `("url.https://github.com/.insteadof", "git@github.com:")`.
    pub fn from_entries<K: AsRef<str>, V: AsRef<str>>(entries: Vec<(K, V)>) -> Self {
        let rules = entries
            .iter()
            .filter_map(|(k, v)| {
                let k = k.as_ref();
                let rest = k.get(..4)?.eq_ignore_ascii_case("url.").then(|| &k[4..])?;
                let lower = rest.to_ascii_lowercase();
                let (base, push) = if lower.ends_with(".pushinsteadof") {
                    (&rest[..rest.len() - ".pushinsteadof".len()], true)
                } else if lower.ends_with(".insteadof") {
                    (&rest[..rest.len() - ".insteadof".len()], false)
                } else {
                    return None;
                };
                Some(Rule {
                    base: base.to_string(),
                    prefix: v.as_ref().to_string(),
                    push,
                })
            })
            .collect();
        Self { rules }
    }

    /// Apply the longest matching rule, or `None` when no rule matches. Like
    /// git, at most one rewrite is applied (rules do not chain).
    pub fn rewrite(&self, url: &str, direction: Direction) -> Option<Rewritten> {
        let best = |push: bool| {
            self.rules
                .iter()
                .filter(|r| r.push == push && !r.prefix.is_empty() && url.starts_with(&r.prefix))
                .max_by_key(|r| r.prefix.len())
        };
        let rule = match direction {
            Direction::Push => best(true).or_else(|| best(false)),
            Direction::Fetch => best(false),
        }?;
        let key = if rule.push {
            "pushInsteadOf"
        } else {
            "insteadOf"
        };
        Some(Rewritten {
            url: format!("{}{}", rule.base, &url[rule.prefix.len()..]),
            rule: format!("url.{}.{}", rule.base, key),
        })
    }

    /// The URL git would use, rewritten or not.
    pub fn resolve(&self, url: &str, direction: Direction) -> String {
        self.rewrite(url, direction)
            .map(|r| r.url)
            .unwrap_or_else(|| url.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scp_like_and_ssh_scheme() {
        let s = parse_ssh("git@github.com:org/repo.git").unwrap();
        assert_eq!(s.user.as_deref(), Some("git"));
        assert_eq!(s.host, "github.com");
        assert_eq!(s.path, "org/repo.git");
        assert!(s.scp_like);

        let s = parse_ssh("ssh://git@ssh.github.com:443/org/repo.git").unwrap();
        assert_eq!(s.host, "ssh.github.com");
        assert_eq!(s.port, Some(443));
        assert_eq!(s.path, "/org/repo.git");
        assert!(!s.scp_like);
        assert_eq!(s.render(), "ssh://git@ssh.github.com:443/org/repo.git");

        assert!(parse_ssh("github-work:org/repo.git").is_some());
    }

    #[test]
    fn rejects_non_ssh_urls() {
        for url in [
            "https://github.com/org/repo.git",
            "file:///tmp/repo",
            "/tmp/repo",
            "./a:b",
            "C:\\repos\\x",
        ] {
            assert!(parse_ssh(url).is_none(), "{} is not ssh", url);
        }
    }

    #[test]
    fn render_switches_to_ssh_scheme_when_a_port_is_needed() {
        let mut s = parse_ssh("git@github.com:org/repo.git").unwrap();
        assert_eq!(s.render(), "git@github.com:org/repo.git");
        s.host = "ssh.github.com".into();
        s.port = Some(443);
        // Forges keep an absolute path: GitHub rejects ~/org/repo.git.
        assert_eq!(s.render(), "ssh://git@ssh.github.com:443/org/repo.git");

        let mut gh = parse_ssh("git@github.com:org/repo.git").unwrap();
        gh.port = Some(443);
        assert_eq!(gh.render(), "ssh://git@github.com:443/org/repo.git");

        // Self-hosted scp paths stay home-relative behind a port.
        let mut self_hosted = parse_ssh("git@git.example.com:org/r.git").unwrap();
        self_hosted.port = Some(2222);
        assert_eq!(
            self_hosted.render(),
            "ssh://git@git.example.com:2222/~/org/r.git"
        );

        // An absolute scp path stays absolute.
        let mut abs = parse_ssh("git@host:/srv/git/r.git").unwrap();
        abs.port = Some(2222);
        assert_eq!(abs.render(), "ssh://git@host:2222/srv/git/r.git");
        assert_eq!(
            to_https("ssh://git@github.com/~/org/r.git", false).as_deref(),
            Some("https://github.com/org/r.git")
        );
        assert_eq!(
            to_https("ssh://git@git.example.com:2222/~/org/r.git", true).as_deref(),
            Some("https://git.example.com/org/r.git")
        );
    }

    #[test]
    fn known_forge_hosts_include_altssh_aliases() {
        assert_eq!(known_forge_https_host("ssh.github.com"), Some("github.com"));
        assert_eq!(
            known_forge_https_host("altssh.gitlab.com"),
            Some("gitlab.com")
        );
        assert_eq!(
            known_forge_https_host("altssh.bitbucket.org"),
            Some("bitbucket.org")
        );
        assert_eq!(known_forge_https_host("git.example.com"), None);
    }

    #[test]
    fn https_equivalent_for_known_forges_only_unless_forced() {
        assert_eq!(
            to_https("git@github.com:org/repo.git", false).as_deref(),
            Some("https://github.com/org/repo.git")
        );
        assert_eq!(
            to_https("ssh://git@ssh.github.com:443/org/repo.git", false).as_deref(),
            Some("https://github.com/org/repo.git")
        );
        assert_eq!(to_https("git@git.example.com:org/r.git", false), None);
        assert_eq!(
            to_https("git@git.example.com:org/r.git", true).as_deref(),
            Some("https://git.example.com/org/r.git")
        );
        assert_eq!(to_https("https://github.com/org/r.git", true), None);
    }

    fn rules() -> UrlRewrites {
        UrlRewrites::from_entries(vec![
            ("url.https://github.com/.insteadof", "git@github.com:"),
            (
                "url.https://github.com/acme/.insteadOf",
                "git@github.com:acme/",
            ),
            ("url.git@github.com:.pushinsteadof", "https://github.com/"),
            ("user.name", "ignored"),
        ])
    }

    #[test]
    fn insteadof_rewrites_with_longest_prefix() {
        let r = rules()
            .rewrite("git@github.com:org/x.git", Direction::Fetch)
            .unwrap();
        assert_eq!(r.url, "https://github.com/org/x.git");
        assert_eq!(r.rule, "url.https://github.com/.insteadOf");

        let r = rules()
            .rewrite("git@github.com:acme/x.git", Direction::Fetch)
            .unwrap();
        assert_eq!(r.url, "https://github.com/acme/x.git");
        assert_eq!(r.rule, "url.https://github.com/acme/.insteadOf");
    }

    #[test]
    fn rewrites_do_not_chain_and_miss_returns_none() {
        // The fetch rewrite produces an https URL; the push rule must not then
        // turn it back for a fetch.
        assert_eq!(
            rules().resolve("git@github.com:o/x.git", Direction::Fetch),
            "https://github.com/o/x.git"
        );
        assert!(rules()
            .rewrite("https://gitlab.com/o/x.git", Direction::Fetch)
            .is_none());
    }

    #[test]
    fn push_prefers_pushinsteadof_then_falls_back_to_insteadof() {
        let r = rules();
        assert_eq!(
            r.resolve("https://github.com/o/x.git", Direction::Push),
            "git@github.com:o/x.git"
        );
        assert_eq!(
            r.resolve("https://github.com/o/x.git", Direction::Fetch),
            "https://github.com/o/x.git"
        );
        assert_eq!(
            r.resolve("git@github.com:o/x.git", Direction::Push),
            "https://github.com/o/x.git"
        );
    }
}
