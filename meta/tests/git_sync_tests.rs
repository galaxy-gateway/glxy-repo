//! `meta git sync` pulls the meta repository before reading its config.
//! Local repositories only, no network.

use std::path::Path;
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

#[test]
fn sync_clones_projects_added_upstream() {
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
    let meta = format!(r#"{{"projects":{{"child":"{}"}}}}"#, child.display());
    commit(&origin, ".meta", &meta);

    let workspace = root.join("workspace");
    let out = Command::new(env!("CARGO_BIN_EXE_meta"))
        .args(["git", "sync"])
        .current_dir(&workspace)
        .output()
        .expect("failed to run meta");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        workspace.join("child/README.md").is_file(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
