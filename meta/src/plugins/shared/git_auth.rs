//! Credentials for libgit2 clones and fetches.
//!
//! libgit2 calls the credentials callback again each time the server rejects
//! what it was given, so [`CredentialProvider`] is a small state machine that
//! hands out the next candidate on every call and records what it tried:
//!
//! - HTTPS: whatever `git credential fill` returns, so every
//!   `credential.helper` the git CLI would use (gh, osxkeychain, manager,
//!   store, URL-scoped helpers) works unchanged.
//!   A credential the server accepts is passed to `git credential approve`
//!   and one it rejects to `git credential reject`, so helpers that store
//!   what they obtained (or forget what failed) behave as they do under git.
//! - SSH: ssh-agent first, then the `IdentityFile` keys `~/.ssh/config` lists
//!   for the host, then the default key names.

use super::ssh_config::HostConfig;
use git2::{Cred, CredentialType};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Default key names, in the order they are offered.
pub const DEFAULT_KEYS: [&str; 4] = ["id_ed25519", "id_ecdsa", "id_rsa", "id_dsa"];

/// One SSH identity to offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshCandidate {
    Agent,
    Key { private: PathBuf, from_config: bool },
}

impl SshCandidate {
    fn label(&self) -> String {
        match self {
            SshCandidate::Agent => "ssh-agent".to_string(),
            SshCandidate::Key {
                private,
                from_config: true,
            } => format!("{} (IdentityFile in ~/.ssh/config)", private.display()),
            SshCandidate::Key { private, .. } => format!("{} (default key)", private.display()),
        }
    }
}

/// The SSH identities to offer, in order: the agent (when one is reachable),
/// existing config `IdentityFile`s, then existing default keys. Missing files
/// are reported in `notes` rather than offered.
pub fn ssh_candidates(
    host: &HostConfig,
    home: Option<&Path>,
    agent_available: bool,
) -> (Vec<SshCandidate>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    if agent_available {
        out.push(SshCandidate::Agent);
    } else {
        notes.push("ssh-agent: skipped, SSH_AUTH_SOCK is not set".to_string());
    }
    for f in &host.identity_files {
        if f.exists() {
            push_key(&mut out, f.clone(), true);
        } else {
            notes.push(format!(
                "{} (IdentityFile in ~/.ssh/config): not found",
                f.display()
            ));
        }
    }
    if let Some(home) = home {
        let ssh_dir = home.join(".ssh");
        let found: Vec<_> = DEFAULT_KEYS
            .iter()
            .map(|k| ssh_dir.join(k))
            .filter(|p| p.exists())
            .collect();
        if found.is_empty() {
            notes.push(format!(
                "default keys: none of {} exist in {}",
                DEFAULT_KEYS.join(", "),
                ssh_dir.display()
            ));
        }
        for p in found {
            push_key(&mut out, p, false);
        }
    }
    (out, notes)
}

fn push_key(out: &mut Vec<SshCandidate>, private: PathBuf, from_config: bool) {
    let dup = out
        .iter()
        .any(|c| matches!(c, SshCandidate::Key { private: p, .. } if *p == private));
    if !dup {
        out.push(SshCandidate::Key {
            private,
            from_config,
        });
    }
}

/// Whether an ssh-agent can be reached. libssh2 talks to Pageant on Windows.
pub fn agent_available() -> bool {
    cfg!(windows) || std::env::var_os("SSH_AUTH_SOCK").is_some_and(|s| !s.is_empty())
}

/// Looks up HTTPS credentials for a URL (`git credential fill` outside tests).
type FillFn = fn(&str, Option<&str>) -> Result<Option<(String, String)>, String>;

/// Tells git what became of a credential: `approve` or `reject`, with the
/// URL, user name and password.
type ReportFn = fn(&str, &str, &str, &str);

/// Hands libgit2 one credential per callback and keeps a log of attempts.
pub struct CredentialProvider {
    ssh_user: String,
    candidates: Vec<SshCandidate>,
    next: usize,
    helper_tried: bool,
    /// Why some SSH identities were not offered; logged once SSH is in play.
    ssh_notes: Vec<String>,
    log: Vec<String>,
    pending: Option<String>,
    /// Set once every SSH identity was offered and none worked.
    pub ssh_exhausted: bool,
    /// Set once there was nothing left to offer for any credential type.
    pub exhausted: bool,
    fill: FillFn,
    report: ReportFn,
    /// The helper-provided credential in flight: (url, user, password).
    offered_helper: Option<(String, String, String)>,
}

impl CredentialProvider {
    /// `ssh_user` is used when the URL names no user.
    pub fn new(ssh_user: &str, candidates: Vec<SshCandidate>, notes: Vec<String>) -> Self {
        Self {
            ssh_user: ssh_user.to_string(),
            candidates,
            next: 0,
            helper_tried: false,
            ssh_notes: notes,
            log: Vec::new(),
            pending: None,
            ssh_exhausted: false,
            exhausted: false,
            fill: git_credential_fill,
            report: git_credential_report,
            offered_helper: None,
        }
    }

    /// Build a provider from a host's `~/.ssh/config` settings, the reachable
    /// ssh-agent, and the default keys in `~/.ssh`.
    pub fn for_host(host_cfg: &HostConfig) -> Self {
        let home = super::ssh_config::home_dir();
        let (c, notes) = ssh_candidates(host_cfg, home.as_deref(), agent_available());
        let user = host_cfg.user.clone().unwrap_or_else(|| "git".to_string());
        Self::new(&user, c, notes)
    }

    /// The libgit2 credentials callback.
    pub fn credentials(
        &mut self,
        url: &str,
        username_from_url: Option<&str>,
        allowed: CredentialType,
    ) -> Result<Cred, git2::Error> {
        if let Some(p) = self.pending.take() {
            self.log.push(format!("{}: rejected", p));
        }
        // Asked again, so the server turned down the helper's credential.
        if let Some((u, name, pass)) = self.offered_helper.take() {
            (self.report)("reject", &u, &name, &pass);
        }
        let user = username_from_url.unwrap_or(&self.ssh_user).to_string();
        if allowed.contains(CredentialType::USERNAME) {
            return Cred::username(&user);
        }
        if allowed.contains(CredentialType::SSH_KEY) {
            self.log.append(&mut self.ssh_notes);
            while let Some(c) = self.candidates.get(self.next).cloned() {
                self.next += 1;
                let cred = match &c {
                    SshCandidate::Agent => Cred::ssh_key_from_agent(&user),
                    SshCandidate::Key { private, .. } => {
                        let public = private.with_extension(match private.extension() {
                            Some(e) => format!("{}.pub", e.to_string_lossy()),
                            None => "pub".to_string(),
                        });
                        let public = public.exists().then_some(public);
                        Cred::ssh_key(&user, public.as_deref(), private, None)
                    }
                };
                match cred {
                    Ok(cred) => {
                        self.pending = Some(format!("{} as {}", c.label(), user));
                        return Ok(cred);
                    }
                    Err(e) => self.log.push(format!("{}: {}", c.label(), e.message())),
                }
            }
            self.ssh_exhausted = true;
            self.exhausted = true;
            return Err(git2::Error::from_str("no more SSH identities to try"));
        }
        if allowed.contains(CredentialType::USER_PASS_PLAINTEXT) && !self.helper_tried {
            self.helper_tried = true;
            match (self.fill)(url, username_from_url) {
                Ok(Some((u, p))) => {
                    self.pending = Some(format!("git credential helper (user {})", u));
                    self.offered_helper = Some((url.to_string(), u.clone(), p.clone()));
                    return Cred::userpass_plaintext(&u, &p);
                }
                Ok(None) => self
                    .log
                    .push("git credential helper: no credentials for this URL".to_string()),
                Err(e) => self.log.push(format!("git credential helper: {}", e)),
            }
        }
        self.exhausted = true;
        Err(git2::Error::from_str("no more credentials to try"))
    }

    /// The operation succeeded: tell git its helper's credential worked.
    pub fn finish_ok(&mut self) {
        if let Some((u, name, pass)) = self.offered_helper.take() {
            (self.report)("approve", &u, &name, &pass);
        }
    }

    /// Everything tried so far, including the identity in flight when the
    /// operation stopped.
    pub fn attempts(&self) -> Vec<String> {
        let mut out = self.log.clone();
        if let Some(p) = &self.pending {
            out.push(format!("{}: offered, then the operation failed", p));
        }
        out
    }
}

/// Ask git for credentials (`git credential fill`), which runs the configured
/// `credential.helper`s. Terminal prompts are disabled so a spinner is never
/// left waiting on hidden input. `Ok(None)` means no helper had anything.
pub fn git_credential_fill(
    url: &str,
    username: Option<&str>,
) -> Result<Option<(String, String)>, String> {
    if !credential_value_ok(url) || username.is_some_and(|u| !credential_value_ok(u)) {
        return Ok(None);
    }
    let mut child = Command::new("git")
        .args(["credential", "fill"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not run git: {}", e))?;
    let mut input = format!("url={}\n", url);
    if let Some(u) = username {
        input.push_str(&format!("username={}\n", u));
    }
    input.push('\n');
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input.as_bytes())
            .map_err(|e| format!("could not talk to git: {}", e))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("git credential fill failed: {}", e))?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(parse_credential_output(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

/// Whether a value is safe to write into git's line-based credential
/// protocol. A newline, carriage return or NUL would let a crafted URL add
/// lines of its own (CVE-2020-5260) and get credentials for another host.
pub fn credential_value_ok(v: &str) -> bool {
    !v.contains(['\n', '\r', '\0'])
}

/// Tell git whether a credential worked (`action` is `approve` or `reject`),
/// so its helpers can store or erase it. Best effort: failures are ignored.
pub fn git_credential_report(action: &str, url: &str, username: &str, password: &str) {
    if !matches!(action, "approve" | "reject")
        || ![url, username, password]
            .iter()
            .all(|v| credential_value_ok(v))
    {
        return;
    }
    let Ok(mut child) = Command::new("git")
        .args(["credential", action])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(
            format!(
                "url={}\nusername={}\npassword={}\n\n",
                url, username, password
            )
            .as_bytes(),
        );
    }
    let _ = child.wait();
}

/// Pull `username` and `password` out of `git credential` output.
pub fn parse_credential_output(text: &str) -> Option<(String, String)> {
    let mut user = None;
    let mut pass = None;
    for line in text.lines() {
        match line.split_once('=') {
            Some(("username", v)) => user = Some(v.to_string()),
            Some(("password", v)) => pass = Some(v.to_string()),
            _ => {}
        }
    }
    Some((user?, pass?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_order_agent_config_then_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        for f in ["work", "id_rsa", "id_ed25519"] {
            std::fs::write(ssh.join(f), "k").unwrap();
        }
        let host = HostConfig {
            identity_files: vec![ssh.join("work"), ssh.join("missing"), ssh.join("id_rsa")],
            ..Default::default()
        };
        let (c, notes) = ssh_candidates(&host, Some(dir.path()), true);
        assert_eq!(
            c,
            vec![
                SshCandidate::Agent,
                SshCandidate::Key {
                    private: ssh.join("work"),
                    from_config: true
                },
                SshCandidate::Key {
                    private: ssh.join("id_rsa"),
                    from_config: true
                },
                SshCandidate::Key {
                    private: ssh.join("id_ed25519"),
                    from_config: false
                },
            ]
        );
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("missing") && notes[0].contains("not found"));
    }

    #[test]
    fn no_agent_and_no_keys_is_explained() {
        let dir = tempfile::tempdir().unwrap();
        let (c, notes) = ssh_candidates(&HostConfig::default(), Some(dir.path()), false);
        assert!(c.is_empty());
        assert!(notes[0].contains("SSH_AUTH_SOCK"));
        assert!(notes[1].contains("id_ed25519"));
    }

    #[test]
    fn walks_ssh_candidates_and_records_rejections() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("k1");
        std::fs::write(&key, "k").unwrap();
        let mut p = CredentialProvider::new(
            "git",
            vec![SshCandidate::Key {
                private: key,
                from_config: true,
            }],
            vec!["ssh-agent: skipped".into()],
        );
        let url = "ssh://git@github.com/o/r.git";
        assert!(p
            .credentials(url, Some("git"), CredentialType::SSH_KEY)
            .is_ok());
        // The server rejected k1: libgit2 asks again and there is nothing left.
        assert!(p
            .credentials(url, Some("git"), CredentialType::SSH_KEY)
            .is_err());
        assert!(p.ssh_exhausted);
        let a = p.attempts();
        assert_eq!(a[0], "ssh-agent: skipped");
        assert!(a[1].contains("k1") && a[1].ends_with("rejected"), "{:?}", a);
    }

    #[test]
    fn https_uses_credential_helper_once() {
        let mut p = CredentialProvider::new("git", vec![], vec![]);
        p.fill = |url, _| {
            assert_eq!(url, "https://github.com/o/r.git");
            Ok(Some(("codes".into(), "token".into())))
        };
        let url = "https://github.com/o/r.git";
        assert!(p
            .credentials(url, None, CredentialType::USER_PASS_PLAINTEXT)
            .is_ok());
        assert!(p
            .credentials(url, None, CredentialType::USER_PASS_PLAINTEXT)
            .is_err());
        assert!(!p.ssh_exhausted);
        assert!(p.attempts()[0].contains("user codes") && p.attempts()[0].ends_with("rejected"));
    }

    #[test]
    fn helper_with_nothing_is_logged() {
        let mut p = CredentialProvider::new("git", vec![], vec!["ssh-agent: skipped".into()]);
        p.fill = |_, _| Ok(None);
        let err = match p.credentials("https://h/x", None, CredentialType::USER_PASS_PLAINTEXT) {
            Err(e) => e,
            Ok(_) => panic!("no helper credentials means no credential"),
        };
        assert!(err.message().contains("no more credentials"));
        assert!(p.exhausted && !p.ssh_exhausted);
        assert_eq!(
            p.attempts(),
            vec!["git credential helper: no credentials for this URL"]
        );
    }

    #[test]
    fn username_request_uses_url_user_then_default() {
        let mut p = CredentialProvider::new("deploy", vec![], vec![]);
        assert!(p.credentials("x", None, CredentialType::USERNAME).is_ok());
        assert!(p
            .credentials("x", Some("git"), CredentialType::USERNAME)
            .is_ok());
    }

    #[test]
    fn parses_git_credential_output() {
        assert_eq!(
            parse_credential_output("protocol=https\nhost=github.com\nusername=u\npassword=p=q\n"),
            Some(("u".into(), "p=q".into()))
        );
        assert_eq!(parse_credential_output("protocol=https\n"), None);
    }

    #[test]
    fn fill_refuses_values_that_could_inject_protocol_lines() {
        for bad in [
            "https://a/x\nhost=evil.example",
            "https://a/x\rhost=e",
            "https://a/\0x",
        ] {
            assert_eq!(git_credential_fill(bad, None), Ok(None), "{:?}", bad);
            assert_eq!(
                git_credential_fill("https://github.com/o/r.git", Some(bad)),
                Ok(None)
            );
        }
        assert!(credential_value_ok("https://github.com/o/r.git"));
        assert!(!credential_value_ok("a\nb"));
    }

    thread_local! {
        static REPORTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn record(action: &str, url: &str, user: &str, pass: &str) {
        REPORTS.with(|r| {
            r.borrow_mut()
                .push(format!("{} {} {} {}", action, url, user, pass))
        });
    }

    fn reports() -> Vec<String> {
        REPORTS.with(|r| std::mem::take(&mut *r.borrow_mut()))
    }

    fn helper_provider() -> CredentialProvider {
        let mut p = CredentialProvider::new("git", vec![], vec![]);
        p.fill = |_, _| Ok(Some(("codes".into(), "tok".into())));
        p.report = record;
        reports();
        p
    }

    #[test]
    fn accepted_helper_credential_is_approved() {
        let mut p = helper_provider();
        let url = "https://github.com/o/r.git";
        assert!(p
            .credentials(url, None, CredentialType::USER_PASS_PLAINTEXT)
            .is_ok());
        assert!(
            reports().is_empty(),
            "nothing is reported before the outcome"
        );
        p.finish_ok();
        assert_eq!(reports(), vec![format!("approve {} codes tok", url)]);
        p.finish_ok();
        assert!(reports().is_empty(), "approved once only");
    }

    #[test]
    fn rejected_helper_credential_is_rejected_not_approved() {
        let mut p = helper_provider();
        let url = "https://github.com/o/r.git";
        assert!(p
            .credentials(url, None, CredentialType::USER_PASS_PLAINTEXT)
            .is_ok());
        // libgit2 asks again: the server refused it.
        assert!(p
            .credentials(url, None, CredentialType::USER_PASS_PLAINTEXT)
            .is_err());
        assert_eq!(reports(), vec![format!("reject {} codes tok", url)]);
        p.finish_ok();
        assert!(reports().is_empty());
    }

    #[test]
    fn ssh_success_reports_nothing() {
        let mut p = helper_provider();
        p.finish_ok();
        assert!(reports().is_empty());
    }
}
