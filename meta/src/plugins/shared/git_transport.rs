//! Which URL a clone actually uses: `insteadOf` rewrites, the HTTPS
//! preference, `~/.ssh/config` host resolution, and the HTTPS fallback for
//! known forges when SSH cannot be reached.

use super::git_url::{is_ssh, parse_ssh, to_https, Direction, UrlRewrites};
use super::ssh_config::HostConfig;
use anyhow::Result;
use std::str::FromStr;
use std::sync::atomic::{AtomicU8, Ordering};

/// Environment variable selecting the clone protocol (`auto`, `ssh`, `https`).
pub const PROTOCOL_ENV: &str = "METAREPO_GIT_PROTOCOL";

/// How clones pick a transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GitProtocol {
    /// Use the URL as written (after `insteadOf`). If SSH to a known forge
    /// fails, retry over HTTPS.
    #[default]
    Auto,
    /// Use the URL as written and never fall back.
    Ssh,
    /// Turn SSH URLs into HTTPS before cloning.
    Https,
}

impl FromStr for GitProtocol {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "ssh" => Ok(Self::Ssh),
            "https" => Ok(Self::Https),
            other => Err(anyhow::anyhow!(
                "Invalid git protocol '{}': expected auto, ssh, or https",
                other
            )),
        }
    }
}

static OVERRIDE: AtomicU8 = AtomicU8::new(0);

/// Record a `--https` / `--ssh` flag for the rest of this process.
pub fn set_protocol_override(p: Option<GitProtocol>) {
    let v = match p {
        None => 0,
        Some(GitProtocol::Auto) => 1,
        Some(GitProtocol::Ssh) => 2,
        Some(GitProtocol::Https) => 3,
    };
    OVERRIDE.store(v, Ordering::SeqCst);
}

fn protocol_override() -> Option<GitProtocol> {
    match OVERRIDE.load(Ordering::SeqCst) {
        1 => Some(GitProtocol::Auto),
        2 => Some(GitProtocol::Ssh),
        3 => Some(GitProtocol::Https),
        _ => None,
    }
}

/// Precedence: flag > env > workspace config > auto.
pub fn resolve_protocol(
    flag: Option<GitProtocol>,
    env: Option<&str>,
    config: Option<&str>,
) -> Result<GitProtocol> {
    if let Some(f) = flag {
        return Ok(f);
    }
    if let Some(e) = env.filter(|e| !e.trim().is_empty()) {
        return e
            .parse()
            .map_err(|err| anyhow::anyhow!("{} (from {})", err, PROTOCOL_ENV));
    }
    if let Some(c) = config {
        return c
            .parse()
            .map_err(|err| anyhow::anyhow!("{} (from git.protocol in .metarepo)", err));
    }
    Ok(GitProtocol::Auto)
}

/// The protocol for clones in this process, from the flag, the environment,
/// and the nearest workspace config's `git.protocol`.
pub fn effective_protocol() -> Result<GitProtocol> {
    let env = std::env::var(PROTOCOL_ENV).ok();
    let config = metarepo_core::MetaConfig::find_meta_file()
        .and_then(|f| metarepo_core::MetaConfig::load_from_file(&f).ok())
        .and_then(|c| c.git.and_then(|g| g.protocol));
    resolve_protocol(protocol_override(), env.as_deref(), config.as_deref())
}

/// What a clone will try, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClonePlan {
    /// The URL to clone first (rewrites and protocol applied).
    pub primary: String,
    /// The HTTPS URL to retry with if SSH fails, in auto mode.
    pub fallback: Option<String>,
    /// The URL to leave in `remote.origin.url`: what the user wrote, so the
    /// git CLI applies `insteadOf` / `pushInsteadOf` itself, unless the
    /// protocol was switched to HTTPS.
    pub stored: String,
    /// Lines worth telling the user.
    pub notes: Vec<String>,
}

/// Work out the clone URLs for `url`. `ssh_host` looks up `~/.ssh/config`
/// for an SSH host, so an alias such as `github-work:` counts as github.com
/// when choosing an HTTPS equivalent.
pub fn plan_clone(
    url: &str,
    rewrites: &UrlRewrites,
    protocol: GitProtocol,
    ssh_host: &dyn Fn(&str) -> HostConfig,
) -> Result<ClonePlan> {
    let mut notes = Vec::new();
    let effective = match rewrites.rewrite(url, Direction::Fetch) {
        Some(r) => {
            notes.push(format!("Using {} (from {})", r.url, r.rule));
            r.url
        }
        None => url.to_string(),
    };
    if let Some(push) = rewrites.rewrite(url, Direction::Push) {
        if push.url != effective {
            notes.push(format!(
                "Pushes will go to {} (from {})",
                push.url, push.rule
            ));
        }
    }
    let dialed = match parse_ssh(&effective) {
        Some(s) => ssh_transport_url(&effective, &ssh_host(&s.host)),
        None => effective.clone(),
    };
    // libgit2 applies insteadOf once more to whatever URL it is given, so an
    // HTTPS URL that a rule turns back into SSH would be dialed over SSH.
    let rewritten_to_ssh = |https: &str| {
        rewrites
            .rewrite(https, Direction::Fetch)
            .filter(|r| is_ssh(&r.url))
    };
    Ok(match protocol {
        GitProtocol::Https if is_ssh(&effective) => match to_https(&dialed, true) {
            Some(https) => {
                if let Some(back) = rewritten_to_ssh(&https) {
                    return Err(anyhow::anyhow!(
                        "Cannot clone {} over HTTPS: {} rewrites {} back to {}. Remove that rule or clone with --ssh",
                        url,
                        back.rule,
                        https,
                        back.url
                    ));
                }
                notes.push(format!("Using HTTPS: {}", https));
                ClonePlan {
                    primary: https.clone(),
                    fallback: None,
                    stored: https,
                    notes,
                }
            }
            None => ClonePlan {
                primary: effective,
                fallback: None,
                stored: url.to_string(),
                notes,
            },
        },
        GitProtocol::Auto => ClonePlan {
            fallback: to_https(&dialed, false).filter(|https| match rewritten_to_ssh(https) {
                Some(back) => {
                    notes.push(format!(
                        "No HTTPS fallback: {} rewrites {} back to {}",
                        back.rule, https, back.url
                    ));
                    false
                }
                None => true,
            }),
            primary: effective,
            stored: url.to_string(),
            notes,
        },
        _ => ClonePlan {
            primary: effective,
            fallback: None,
            stored: url.to_string(),
            notes,
        },
    })
}

/// The URL libgit2 should dial for an SSH remote, with the alias's
/// `HostName`, `Port` and `User` from `~/.ssh/config` applied. Returns the
/// input unchanged for non-SSH URLs or when the config changes nothing.
pub fn ssh_transport_url(url: &str, host: &HostConfig) -> String {
    let Some(mut ssh) = parse_ssh(url) else {
        return url.to_string();
    };
    let mut changed = false;
    if let Some(h) = host.hostname.as_ref().filter(|h| **h != ssh.host) {
        ssh.host = h.clone();
        changed = true;
    }
    if ssh.port.is_none() && host.port.is_some_and(|p| p != 22) {
        ssh.port = host.port;
        changed = true;
    }
    if ssh.user.is_none() {
        ssh.user = Some(host.user.clone().unwrap_or_else(|| "git".to_string()));
        changed = true;
    }
    if changed {
        ssh.render()
    } else {
        url.to_string()
    }
}

/// Whether a failed SSH attempt should be retried over HTTPS: the connection
/// or the SSH handshake failed, or authentication ran out of identities.
pub fn is_fallback_error(e: &git2::Error, ssh_exhausted: bool) -> bool {
    use git2::{ErrorClass, ErrorCode};
    ssh_exhausted
        || e.code() == ErrorCode::Auth
        || matches!(
            e.class(),
            ErrorClass::Ssh | ErrorClass::Net | ErrorClass::Os | ErrorClass::Callback
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_ssh_config(_: &str) -> HostConfig {
        HostConfig::default()
    }

    fn plan(url: &str, r: &UrlRewrites, p: GitProtocol) -> ClonePlan {
        plan_clone(url, r, p, &no_ssh_config).unwrap()
    }

    fn https_to_ssh() -> UrlRewrites {
        UrlRewrites::from_entries(vec![(
            "url.git@github.com:.insteadof",
            "https://github.com/",
        )])
    }

    #[test]
    fn https_mode_fails_when_a_rule_rewrites_it_back_to_ssh() {
        let err = plan_clone(
            "git@github.com:o/r.git",
            &https_to_ssh(),
            GitProtocol::Https,
            &no_ssh_config,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("url.git@github.com:.insteadOf"), "{}", err);
        assert!(err.contains("https://github.com/o/r.git"), "{}", err);
        assert!(err.contains("--ssh"), "{}", err);
    }

    #[test]
    fn auto_mode_drops_a_fallback_that_a_rule_rewrites_back_to_ssh() {
        let p = plan("git@github.com:o/r.git", &https_to_ssh(), GitProtocol::Auto);
        assert_eq!(p.primary, "git@github.com:o/r.git");
        assert_eq!(p.fallback, None);
        assert!(p.notes.iter().any(
            |n| n.contains("No HTTPS fallback") && n.contains("url.git@github.com:.insteadOf")
        ));
    }

    #[test]
    fn ssh_config_alias_counts_as_its_real_host() {
        let alias = |h: &str| HostConfig {
            hostname: (h == "gh-work").then(|| "github.com".to_string()),
            ..Default::default()
        };
        let none = UrlRewrites::default();
        let p = plan_clone("gh-work:o/r.git", &none, GitProtocol::Auto, &alias).unwrap();
        assert_eq!(p.primary, "gh-work:o/r.git");
        assert_eq!(p.fallback.as_deref(), Some("https://github.com/o/r.git"));
        let p = plan_clone("gh-work:o/r.git", &none, GitProtocol::Https, &alias).unwrap();
        assert_eq!(p.primary, "https://github.com/o/r.git");
    }

    fn gh_rewrite() -> UrlRewrites {
        UrlRewrites::from_entries(vec![(
            "url.https://github.com/.insteadof",
            "git@github.com:",
        )])
    }

    #[test]
    fn protocol_precedence_flag_env_config_default() {
        let https = Some(GitProtocol::Https);
        assert_eq!(
            resolve_protocol(https, Some("ssh"), Some("ssh")).unwrap(),
            GitProtocol::Https
        );
        assert_eq!(
            resolve_protocol(None, Some("SSH"), Some("https")).unwrap(),
            GitProtocol::Ssh
        );
        assert_eq!(
            resolve_protocol(None, Some(""), Some("https")).unwrap(),
            GitProtocol::Https
        );
        assert_eq!(
            resolve_protocol(None, None, None).unwrap(),
            GitProtocol::Auto
        );
        let err = resolve_protocol(None, Some("ftp"), None).unwrap_err();
        assert!(err.to_string().contains(PROTOCOL_ENV));
        let err = resolve_protocol(None, None, Some("nope")).unwrap_err();
        assert!(err.to_string().contains("git.protocol"));
    }

    #[test]
    fn insteadof_rewrite_is_used_and_original_is_stored() {
        let p = plan("git@github.com:o/r.git", &gh_rewrite(), GitProtocol::Auto);
        assert_eq!(p.primary, "https://github.com/o/r.git");
        assert_eq!(p.stored, "git@github.com:o/r.git");
        assert_eq!(p.fallback, None);
        assert!(p.notes[0].contains("url.https://github.com/.insteadOf"));
    }

    #[test]
    fn auto_falls_back_for_known_forges_only() {
        let none = UrlRewrites::default();
        let p = plan("git@github.com:o/r.git", &none, GitProtocol::Auto);
        assert_eq!(p.primary, "git@github.com:o/r.git");
        assert_eq!(p.fallback.as_deref(), Some("https://github.com/o/r.git"));

        let p = plan("git@git.corp.example:o/r.git", &none, GitProtocol::Auto);
        assert_eq!(p.fallback, None);

        let p = plan("git@github.com:o/r.git", &none, GitProtocol::Ssh);
        assert_eq!(p.fallback, None);
    }

    #[test]
    fn https_mode_switches_ssh_urls_and_stores_https() {
        let none = UrlRewrites::default();
        let p = plan("git@github.com:o/r.git", &none, GitProtocol::Https);
        assert_eq!(p.primary, "https://github.com/o/r.git");
        assert_eq!(p.stored, "https://github.com/o/r.git");
        assert_eq!(p.fallback, None);

        let p = plan("https://gitlab.com/o/r.git", &none, GitProtocol::Https);
        assert_eq!(p.primary, "https://gitlab.com/o/r.git");
        assert!(p.notes.is_empty());
    }

    #[test]
    fn push_rewrite_is_reported() {
        let r = UrlRewrites::from_entries(vec![(
            "url.git@github.com:.pushinsteadof",
            "https://github.com/",
        )]);
        let p = plan("https://github.com/o/r.git", &r, GitProtocol::Auto);
        assert_eq!(p.primary, "https://github.com/o/r.git");
        assert!(p.notes[0].contains("Pushes will go to git@github.com:o/r.git"));
    }

    #[test]
    fn ssh_config_alias_becomes_transport_url() {
        let alias = HostConfig {
            hostname: Some("ssh.github.com".into()),
            port: Some(443),
            ..Default::default()
        };
        assert_eq!(
            ssh_transport_url("github.com:o/r.git", &alias),
            "ssh://git@ssh.github.com:443/~/o/r.git"
        );
        let plain = HostConfig::default();
        assert_eq!(
            ssh_transport_url("git@github.com:o/r.git", &plain),
            "git@github.com:o/r.git"
        );
        assert_eq!(
            ssh_transport_url("https://github.com/o/r.git", &alias),
            "https://github.com/o/r.git"
        );
    }

    #[test]
    fn fallback_errors() {
        let net = git2::Error::new(
            git2::ErrorCode::GenericError,
            git2::ErrorClass::Net,
            "connection refused",
        );
        assert!(is_fallback_error(&net, false));
        let notfound =
            git2::Error::new(git2::ErrorCode::NotFound, git2::ErrorClass::Repository, "x");
        assert!(!is_fallback_error(&notfound, false));
        assert!(is_fallback_error(&notfound, true));
    }
}
