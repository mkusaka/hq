use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::tempdir;

fn list(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rhq"))
        .env("RHQ_ROOT", root)
        .arg("list")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn empty_and_missing_roots_produce_no_output() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing");
    assert_eq!(list(dir.path(), &[]), "");
    assert_eq!(list(&missing, &[]), "");
    assert!(!missing.exists());
}

#[test]
fn lists_sorted_paths_and_filters_before_adding_the_root() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("root-prefix");
    for name in [
        "github.com/z/rust",
        "a.b/org/sub/repo",
        "github.com/a/rustfmt",
    ] {
        fs::create_dir_all(root.join(name).join(".git")).unwrap();
    }
    assert_eq!(
        list(&root, &[]),
        "a.b/org/sub/repo\ngithub.com/a/rustfmt\ngithub.com/z/rust\n"
    );
    assert_eq!(
        list(&root, &["rust"]),
        "github.com/a/rustfmt\ngithub.com/z/rust\n"
    );
    let expected = format!("{}/a.b/org/sub/repo\n", root.display());
    assert_eq!(list(&root, &["-p", "org/sub"]), expected);
    assert_eq!(list(&root, &["--full-path", "repo"]), expected);
    assert_eq!(list(&root, &["-p", "root-prefix"]), "");
}

#[test]
fn prunes_repositories_even_when_the_query_only_matches_a_submodule() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("example.org/user/main");
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::create_dir_all(repo.join("nested/module")).unwrap();
    let marker = repo.join("nested/module/.git");
    fs::write(marker, "gitdir: ../../.git/modules/module\n").unwrap();
    assert_eq!(list(dir.path(), &[]), "example.org/user/main\n");
    assert_eq!(list(dir.path(), &["module"]), "");
}

#[test]
fn detects_linked_git_worktrees() {
    let dir = tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(dir.path())
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    git(&["init", "source"]);
    git(&["-C", "source", "commit", "--allow-empty", "-m", "Initial"]);
    git(&["-C", "source", "worktree", "add", "--detach", "../linked"]);
    assert!(dir.path().join("linked/.git").is_file());
    assert_eq!(list(dir.path(), &[]), "linked\nsource\n");
}

#[cfg(unix)]
#[test]
fn skips_symlinks_to_directories_and_git_markers() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let root = dir.path().join("root");
    let outside = dir.path().join("outside");
    fs::create_dir_all(outside.join(".git")).unwrap();
    fs::create_dir_all(root.join("fake")).unwrap();
    symlink(&outside, root.join("link")).unwrap();
    symlink(outside.join(".git"), root.join("fake/.git")).unwrap();
    symlink(&root, root.join("loop")).unwrap();
    assert_eq!(list(&root, &[]), "");
}

#[test]
fn invalid_root_fails_without_printing_paths() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rhq"))
        .env("RHQ_ROOT", file.path())
        .arg("list")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn flushes_large_sorted_output_without_losing_paths() {
    let dir = tempdir().unwrap();
    let names: Vec<_> = (0..512)
        .map(|i| format!("example.org/group/project-{i:04}"))
        .collect();
    for name in names.iter().rev() {
        fs::create_dir_all(dir.path().join(name).join(".git")).unwrap();
    }
    let expected = names.join("\n") + "\n";
    assert_eq!(list(dir.path(), &[]), expected);
}

#[test]
fn keeps_searching_siblings_after_nested_groups_and_skips_root_metadata() {
    let dir = tempdir().unwrap();
    for name in [".git/hidden", "a/b/c/d/e", "a/b/c/x", "z/y"] {
        fs::create_dir_all(dir.path().join(name).join(".git")).unwrap();
    }
    assert_eq!(list(dir.path(), &[]), "a/b/c/d/e\na/b/c/x\nz/y\n");
}
