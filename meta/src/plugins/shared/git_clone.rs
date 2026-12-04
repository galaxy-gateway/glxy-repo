//! Cloning and fetching through libgit2 with the same remote handling the git
//! CLI gives you: `insteadOf` rewrites, credential helpers, ssh-agent and
//! `~/.ssh/config`, plus an HTTPS preference and fallback.

use super::git_auth::CredentialProvider;
use super::git_operations::{cancel_aware, is_cancelled};
use super::git_transport::{
    effective_protocol, is_fallback_error, plan_clone, ssh_transport_url, ClonePlan, PROTOCOL_ENV,
};
use super::git_url::{parse_ssh, UrlRewrites};
use super::ssh_config::{self, HostConfig};
use anyhow::Result;
use colored::*;
use git2::{FetchOptions, RemoteCallbacks, Repository};
use std::cell::RefCell;
use std::path::Path;

/// Clone a repository with authentication support.
///
/// `depth` optionally requests a shallow clone with the given history depth.
/// A value of `Some(d)` with `d <= 0` is rejected.
pub fn clone_with_auth(
    url: &str,
    path: &Path,
    bare: bool,
    depth: Option<i32>,
) -> Result<Repository> {
    if let Some(d) = depth {
        if d <= 0 {
            return Err(anyhow::anyhow!(
                "Invalid clone depth {}: depth must be a positive integer",
                d
            ));
        }
    }

    let plan = plan_clone(
        url,
        &UrlRewrites::from_git_config(),
        effective_protocol()?,
        &ssh_config::load_for_host,
    )?;
    clone_with_plan(&plan, path, bare, depth)
}

/// Clone according to an already made plan.
fn clone_with_plan(
    plan: &ClonePlan,
    path: &Path,
    bare: bool,
    depth: Option<i32>,
) -> Result<Repository> {
    for note in &plan.notes {
        println!("     {}", note.bright_black());
    }

    let existed = path.exists();
    let (repo, stored) = match clone_once(&plan.primary, path, bare, depth) {
        Ok(repo) => (repo, plan.stored.clone()),
        Err(first) => {
            let retry = plan
                .fallback
                .as_ref()
                .filter(|_| !is_cancelled() && first.ssh && first.wants_fallback());
            let Some(https) = retry else {
                return Err(anyhow::anyhow!(first.render()));
            };
            if !existed && path.exists() {
                let _ = std::fs::remove_dir_all(path);
            }
            println!(
                "     {} SSH to {} failed ({}); retrying over HTTPS: {}",
                "↻".yellow(),
                first.host,
                first.error.message(),
                https
            );
            match clone_once(https, path, bare, depth) {
                Ok(repo) => (repo, https.clone()),
                Err(second) => {
                    return Err(anyhow::anyhow!(
                        "{}\n\nThe HTTPS retry also failed:\n{}",
                        first.render(),
                        second.render()
                    ))
                }
            }
        }
    };

    // Keep the URL as the user wrote it (like git clone does) so the git CLI
    // applies insteadOf / pushInsteadOf and ~/.ssh/config at use time.
    if let Err(e) = repo.remote_set_url("origin", &stored) {
        eprintln!(
            "     warning: could not set origin URL to {}: {}",
            stored, e
        );
    }
    Ok(repo)
}

/// Fetch `refspecs` from `origin` with the same credential handling as a
/// clone. libgit2 has already applied `insteadOf` to the remote's URL.
pub fn fetch_origin(repo: &Repository, refspecs: &[&str]) -> Result<()> {
    let mut remote = repo.find_remote("origin")?;
    let url = remote.url().unwrap_or_default().to_string();
    let host_cfg = host_config_for(&url);
    let transport = ssh_transport_url(&url, &host_cfg);
    let provider = RefCell::new(CredentialProvider::for_host(&host_cfg));
    let mut callbacks = RemoteCallbacks::new();
    callbacks.credentials(|u, user, allowed| provider.borrow_mut().credentials(u, user, allowed));
    let mut fetch_options = FetchOptions::new();
    fetch_options.remote_callbacks(callbacks);

    // A ~/.ssh/config alias has to be dialed by its real host and port.
    let result = if transport != url {
        fetch_anonymous(repo, &transport, refspecs, &mut fetch_options)
    } else {
        remote.fetch(refspecs, Some(&mut fetch_options), None)
    };
    result.map_err(|error| {
        let failure = Failure::new(&url, error, &provider.borrow());
        anyhow::anyhow!(failure.render())
    })?;
    provider.borrow_mut().finish_ok();
    Ok(())
}

/// Branch names as `origin` refspecs. An anonymous remote has no configured
/// refspec, so without a destination the fetch would leave
/// `refs/remotes/origin/<branch>` stale and the branch would read as ahead
/// after a fast-forward. Entries that already name a destination are kept.
fn tracking_refspecs(refspecs: &[&str]) -> Vec<String> {
    refspecs
        .iter()
        .map(|r| {
            if r.contains(':') {
                return r.to_string();
            }
            let branch = r.strip_prefix("refs/heads/").unwrap_or(r);
            format!("+refs/heads/{branch}:refs/remotes/origin/{branch}")
        })
        .collect()
}

fn fetch_anonymous(
    repo: &Repository,
    url: &str,
    refspecs: &[&str],
    options: &mut FetchOptions<'_>,
) -> std::result::Result<(), git2::Error> {
    let specs = tracking_refspecs(refspecs);
    repo.remote_anonymous(url)?
        .fetch(&specs, Some(options), None)
}

fn host_config_for(url: &str) -> HostConfig {
    parse_ssh(url)
        .map(|s| ssh_config::load_for_host(&s.host))
        .unwrap_or_default()
}

fn clone_once(
    url: &str,
    path: &Path,
    bare: bool,
    depth: Option<i32>,
) -> std::result::Result<Repository, Failure> {
    let host_cfg = host_config_for(url);
    // Note: libgit2 applies insteadOf to this URL as well. Git never chains
    // rewrites, so a rule whose prefix matches an already rewritten URL is
    // the one case where the two can differ.
    let transport = ssh_transport_url(url, &host_cfg);
    let provider = RefCell::new(CredentialProvider::for_host(&host_cfg));
    let mut callbacks = RemoteCallbacks::new();
    callbacks.credentials(|u, user, allowed| provider.borrow_mut().credentials(u, user, allowed));
    cancel_aware(&mut callbacks);
    let mut fetch_options = FetchOptions::new();
    fetch_options.remote_callbacks(callbacks);
    if let Some(d) = depth {
        fetch_options.depth(d);
    }
    let mut builder = git2::build::RepoBuilder::new();
    builder.fetch_options(fetch_options);
    builder.bare(bare);
    let repo = builder
        .clone(&transport, path)
        .map_err(|error| Failure::new(url, error, &provider.borrow()))?;
    provider.borrow_mut().finish_ok();
    Ok(repo)
}

/// A failed clone or fetch and everything needed to explain it.
struct Failure {
    url: String,
    host: String,
    error: git2::Error,
    ssh: bool,
    ssh_exhausted: bool,
    exhausted: bool,
    attempts: Vec<String>,
}

impl Failure {
    fn new(url: &str, error: git2::Error, provider: &CredentialProvider) -> Self {
        let ssh = parse_ssh(url);
        let host = match &ssh {
            Some(s) => s.host.clone(),
            None => url
                .split("://")
                .nth(1)
                .and_then(|r| r.split('/').next())
                .unwrap_or(url)
                .to_string(),
        };
        Self {
            url: url.to_string(),
            host,
            ssh: ssh.is_some(),
            ssh_exhausted: provider.ssh_exhausted,
            exhausted: provider.exhausted,
            attempts: provider.attempts(),
            error,
        }
    }

    fn wants_fallback(&self) -> bool {
        is_fallback_error(&self.error, self.ssh_exhausted)
    }

    fn is_auth(&self) -> bool {
        self.exhausted
            || self.error.code() == git2::ErrorCode::Auth
            || self.attempts.iter().any(|a| a.ends_with("rejected"))
    }

    fn tried(&self) -> String {
        self.attempts
            .iter()
            .map(|a| format!("\n    - {}", a))
            .collect()
    }

    fn render(&self) -> String {
        let e = self.error.message();
        if is_cancelled() {
            return "Clone cancelled by user".to_string();
        }
        if self.ssh && self.is_auth() {
            format!(
                "SSH authentication to {host} failed for {url}\n  Tried:{tried}\n  To fix: load your key into ssh-agent (ssh-add; passphrase-protected keys must be in the agent), add an IdentityFile for {host} in ~/.ssh/config, or clone over HTTPS with --https or {env}=https.\n  Original error: {e}",
                host = self.host,
                url = self.url,
                tried = self.tried(),
                env = PROTOCOL_ENV,
            )
        } else if self.ssh && self.wants_fallback() {
            format!(
                "Could not reach {host} over SSH for {url}: {e}\n  If SSH (port 22) is blocked on this network, clone over HTTPS with --https or {env}=https, or set git config --global url.https://{host}/.insteadOf git@{host}:",
                host = self.host,
                url = self.url,
                env = PROTOCOL_ENV,
            )
        } else if !self.ssh && self.is_auth() {
            format!(
                "HTTPS authentication to {host} failed for {url}\n  Tried:{tried}\n  To fix: set up a git credential helper for {host} (for GitHub, gh auth setup-git) and check that git clone {url} works.\n  Original error: {e}",
                host = self.host,
                url = self.url,
                tried = self.tried(),
            )
        } else {
            format!("Failed to clone repository: {}", e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::git_transport::GitProtocol;
    use super::*;

    fn failure(url: &str, class: git2::ErrorClass, attempts: &[&str], exhausted: bool) -> Failure {
        let mut f = Failure::new(
            url,
            git2::Error::new(git2::ErrorCode::GenericError, class, "boom"),
            &CredentialProvider::new("git", vec![], vec![]),
        );
        f.attempts = attempts.iter().map(|s| s.to_string()).collect();
        f.ssh_exhausted = exhausted;
        f.exhausted = exhausted;
        f
    }

    #[test]
    fn ssh_auth_failure_lists_what_was_tried() {
        let f = failure(
            "git@github.com:o/r.git",
            git2::ErrorClass::Ssh,
            &[
                "ssh-agent: skipped, SSH_AUTH_SOCK is not set",
                "/k (default key) as git: rejected",
            ],
            true,
        );
        let msg = f.render();
        assert!(msg.starts_with("SSH authentication to github.com failed"));
        assert!(msg.contains("- ssh-agent: skipped"));
        assert!(msg.contains("- /k (default key) as git: rejected"));
        assert!(msg.contains("--https"));
    }

    #[test]
    fn ssh_connect_failure_suggests_https() {
        let f = failure("git@github.com:o/r.git", git2::ErrorClass::Net, &[], false);
        let msg = f.render();
        assert!(msg.starts_with("Could not reach github.com over SSH"));
        assert!(msg.contains("url.https://github.com/.insteadOf git@github.com:"));
        assert!(f.wants_fallback());
    }

    #[test]
    fn https_auth_failure_points_at_credential_helper() {
        let f = failure(
            "https://github.com/o/r.git",
            git2::ErrorClass::Http,
            &["git credential helper (user u): rejected"],
            false,
        );
        let msg = f.render();
        assert!(msg.starts_with("HTTPS authentication to github.com failed"));
        assert!(msg.contains("gh auth setup-git"));
    }

    #[test]
    fn https_with_no_helper_credentials_is_an_auth_failure() {
        let mut f = failure(
            "https://github.com/o/r.git",
            git2::ErrorClass::Callback,
            &["git credential helper: no credentials for this URL"],
            false,
        );
        f.exhausted = true;
        let msg = f.render();
        assert!(msg.starts_with("HTTPS authentication to github.com failed"));
        assert!(msg.contains("- git credential helper: no credentials for this URL"));
    }

    #[test]
    fn other_failures_keep_the_plain_message() {
        let f = failure("/tmp/nope", git2::ErrorClass::Repository, &[], false);
        assert_eq!(f.render(), "Failed to clone repository: boom");
    }

    #[test]
    fn clone_with_auth_rejects_non_positive_depth() {
        let tmp = tempfile::tempdir().unwrap();
        let path = &tmp.path().join("x");
        for d in [0, -1] {
            let err = clone_with_auth("https://example.invalid/r.git", path, false, Some(d))
                .err()
                .expect("depth must be rejected");
            assert_eq!(
                err.to_string(),
                format!(
                    "Invalid clone depth {}: depth must be a positive integer",
                    d
                )
            );
        }
    }

    #[test]
    fn tracking_refspecs_name_the_origin_ref() {
        assert_eq!(
            tracking_refspecs(&["main", "refs/heads/dev", "+refs/heads/x:refs/y"]),
            vec![
                "+refs/heads/main:refs/remotes/origin/main",
                "+refs/heads/dev:refs/remotes/origin/dev",
                "+refs/heads/x:refs/y",
            ]
        );
    }

    fn commit_on(repo: &Repository, msg: &str) -> git2::Oid {
        let sig = git2::Signature::now("t", "t@example.com").unwrap();
        let tree = repo.treebuilder(None).unwrap().write().unwrap();
        let tree = repo.find_tree(tree).unwrap();
        let parents: Vec<_> = repo
            .head()
            .ok()
            .and_then(|h| h.peel_to_commit().ok())
            .into_iter()
            .collect();
        let parents: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &parents)
            .unwrap()
    }

    #[test]
    fn anonymous_fetch_updates_the_origin_tracking_ref() {
        let tmp = tempfile::tempdir().unwrap();
        let src = Repository::init(tmp.path().join("src")).unwrap();
        commit_on(&src, "one");
        let branch = src.head().unwrap().shorthand().unwrap().to_string();
        let url = src.path().parent().unwrap().to_string_lossy().to_string();
        let clone = Repository::clone(&url, tmp.path().join("dst")).unwrap();
        let second = commit_on(&src, "two");

        let mut opts = FetchOptions::new();
        // The dialed URL differs from origin's, as it does for an ssh alias.
        fetch_anonymous(&clone, &url, &[branch.as_str()], &mut opts).unwrap();

        let tracking = clone
            .refname_to_id(&format!("refs/remotes/origin/{branch}"))
            .unwrap();
        assert_eq!(tracking, second);
        let fetch_head = clone.find_reference("FETCH_HEAD").unwrap();
        assert_eq!(fetch_head.target(), Some(second));
    }

    #[test]
    fn clone_from_local_path_keeps_origin_url() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let repo = Repository::init(&src).unwrap();
        let sig = git2::Signature::now("t", "t@example.com").unwrap();
        let tree = repo.treebuilder(None).unwrap().write().unwrap();
        let tree = repo.find_tree(tree).unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .unwrap();
        let url = src.to_string_lossy().to_string();
        let dest = tmp.path().join("dest");
        // Planned directly so the environment (METAREPO_GIT_PROTOCOL, a
        // .metarepo above the checkout, git config rewrites, ~/.ssh/config)
        // cannot change the outcome.
        let plan = plan_clone(&url, &UrlRewrites::default(), GitProtocol::Auto, &|_| {
            HostConfig::default()
        })
        .unwrap();
        let cloned = clone_with_plan(&plan, &dest, true, None).unwrap();
        assert!(cloned.is_bare());
        let origin = cloned.find_remote("origin").unwrap();
        assert_eq!(origin.url().ok(), Some(url.as_str()));
    }
}
