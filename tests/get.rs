use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::tempdir;

fn git(path: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success());
}

fn get(root: &Path, remote: &Path, input: &str) -> Output {
    // Exercise real Git URL rewriting and prevent any network fallback.
    Command::new(env!("CARGO_BIN_EXE_hq"))
        .args(["get", input])
        .env("HQ_ROOT", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_COUNT", "1")
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.{}.insteadOf", remote.display()),
        )
        .env("GIT_CONFIG_VALUE_0", "https://github.com/owner/repo")
        .output()
        .unwrap()
}

fn assert_success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn clones_once_and_preserves_local_changes() {
    let temp = tempdir().unwrap();
    let remote = temp.path().join("origin");
    fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "-q"]);
    fs::write(remote.join("file"), "original").unwrap();
    git(&remote, &["add", "file"]);
    git(&remote, &["commit", "-qm", "Initial commit"]);

    let root = temp.path().join("new/root");
    assert_success(get(&root, &remote, "owner/repo"));
    let checkout = root.join("github.com/owner/repo");
    let file = checkout.join("file");
    assert_eq!(fs::read_to_string(&file).unwrap(), "original");
    fs::write(&file, "modified").unwrap();
    fs::remove_dir_all(remote.join(".git")).unwrap();
    assert_success(get(&root, &remote, "git@github.com:owner/repo.git"));
    assert_eq!(fs::read_to_string(file).unwrap(), "modified");
}

#[test]
fn recognizes_linked_worktrees() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("root");
    git(temp.path(), &["init", "-q"]);
    git(temp.path(), &["commit", "--allow-empty", "-qm", "Initial"]);
    git(
        temp.path(),
        &["worktree", "add", "--detach", "root/github.com/owner/repo"],
    );
    assert_success(get(&root, temp.path(), "owner/repo"));
}

#[test]
fn refuses_existing_directories_even_when_empty_or_inside_another_repo() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    git(root, &["init", "-q"]);
    let existing = root.join("github.com/owner/repo");
    fs::create_dir_all(&existing).unwrap();
    assert!(!get(root, root, "owner/repo").status.success());
    assert_eq!(fs::read_dir(&existing).unwrap().count(), 0);

    fs::create_dir(existing.join(".git")).unwrap();
    fs::write(existing.join("file"), "keep").unwrap();
    assert!(!get(root, root, "owner/repo").status.success());
    assert_eq!(fs::read_to_string(existing.join("file")).unwrap(), "keep");
}

#[test]
fn refuses_to_clone_beneath_an_existing_worktree() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("root");
    let existing = root.join("github.com/owner/repo");
    fs::create_dir_all(&existing).unwrap();
    git(&existing, &["init", "-q"]);
    git(temp.path(), &["init", "--bare", "-q", "nested/project"]);

    let output = get(&root, temp.path(), "github.com/owner/repo/nested/project");
    assert!(!output.status.success());
    assert!(!existing.join("nested").exists());
}

#[test]
fn refuses_symlinks_at_every_level() {
    for link in [
        "root",
        "root/github.com",
        "root/github.com/owner",
        "root/github.com/owner/repo",
    ] {
        let temp = tempdir().unwrap();
        let outside = temp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let path = temp.path().join(link);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(&outside, path).unwrap();
        git(temp.path(), &["init", "--bare", "-q"]);
        let output = get(&temp.path().join("root"), temp.path(), "owner/repo");
        assert!(!output.status.success(), "followed {link}");
        assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
    }
}

#[test]
fn propagates_git_failure_on_stderr() {
    let temp = tempdir().unwrap();
    let output = get(temp.path(), &temp.path().join("missing"), "owner/repo");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("git clone failed"));
    assert!(!temp.path().join("github.com/owner/repo").exists());
}

#[test]
fn invalid_input_does_not_create_the_root() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("root");
    assert!(!get(&root, temp.path(), "../repo").status.success());
    assert!(!root.exists());
}
