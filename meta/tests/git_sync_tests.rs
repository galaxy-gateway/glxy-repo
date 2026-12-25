//! `meta git sync` pulls the meta repository before reading its config.
//! Local repositories only, no network.

use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.email=test@example.com",
            "-c",
            "user.name=Test",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .expect("failed to run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn commit(repo: &Path, file: &str, content: &str) {
    std::fs::write(repo.join(file), content).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", file]);
}

/// A workspace cloned from an origin that has since added the `child` project.
fn setup() -> (TempDir, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let child = root.join("child");
    let origin = root.join("origin");
    for repo in [&child, &origin] {
        std::fs::create_dir(repo).unwrap();
        git(repo, &["init", "-q", "-b", "main"]);
    }
    commit(&child, "README.md", "child");
    commit(&origin, ".meta", r#"{"projects":{}}"#);
    git(root, &["clone", "-q", "origin", "workspace"]);

    // Added upstream only: the local .meta does not list it yet.
    let meta = serde_json::json!({ "projects": { "child": child } });
    commit(&origin, ".meta", &meta.to_string());

    let workspace = root.join("workspace");
    (tmp, workspace)
}

/// Run `meta git sync` in `dir` and return its stdout.
fn sync(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_meta"))
        .args(["git", "sync"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("failed to run meta");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn sync_clones_projects_added_upstream() {
    let (_tmp, workspace) = setup();
    let out = sync(&workspace, &[]);
    assert!(workspace.join("child/README.md").is_file(), "{out}");
}

#[test]
fn sync_from_a_subdirectory_still_pulls_the_meta_repo() {
    let (_tmp, workspace) = setup();
    let sub = workspace.join("sub");
    std::fs::create_dir(&sub).unwrap();
    let out = sync(&sub, &[]);
    assert!(workspace.join("child/README.md").is_file(), "{out}");
}

#[test]
fn skip_main_leaves_the_meta_repo_alone() {
    let (_tmp, workspace) = setup();
    let out = sync(&workspace, &["--skip-main"]);
    assert!(!workspace.join("child").exists(), "{out}");
}

#[test]
fn dirty_meta_repo_is_skipped() {
    let (_tmp, workspace) = setup();
    std::fs::write(workspace.join(".meta"), r#"{"projects": {}}"#).unwrap();
    let out = sync(&workspace, &[]);
    assert!(out.contains("uncommitted changes"), "{out}");
    assert!(!workspace.join("child").exists(), "{out}");
}

#[test]
fn meta_repo_without_upstream_is_skipped() {
    let (_tmp, workspace) = setup();
    git(&workspace, &["branch", "--unset-upstream"]);
    let out = sync(&workspace, &[]);
    assert!(out.contains("no upstream"), "{out}");
    assert!(!workspace.join("child").exists(), "{out}");
}
