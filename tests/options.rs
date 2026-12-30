use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::{TempDir, tempdir};

const URL: &str = "https://github.com/owner/repo";

fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit(repo: &Path, name: &str) {
    fs::write(repo.join(name), name).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", name]);
}

/// A remote with two commits, a side branch and a submodule.
fn fixture() -> TempDir {
    let temp = tempdir().unwrap();
    for name in ["sub", "origin"] {
        fs::create_dir(temp.path().join(name)).unwrap();
        git(&temp.path().join(name), &["init", "-q", "-b", "main"]);
    }
    commit(&temp.path().join("sub"), "module");
    let origin = temp.path().join("origin");
    commit(&origin, "first");
    git(&origin, &["branch", "side"]);
    let sub = temp.path().join("sub");
    git(
        &origin,
        &["submodule", "add", "-q", sub.to_str().unwrap(), "dep"],
    );
    commit(&origin, "second");
    temp
}

/// Runs rhq with the HTTPS and SSH spellings of URL rewritten to the local remote.
fn rhq(temp: &Path, args: &[&str], stdin: &str) -> Output {
    let remote = format!("url.file://{}.insteadOf", temp.join("origin").display());
    let mut child = Command::new(env!("CARGO_BIN_EXE_rhq"))
        .args(args)
        .env("RHQ_ROOT", temp.join("root"))
        .env("SHELL", "/bin/pwd")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_COUNT", "2")
        .env("GIT_CONFIG_KEY_0", &remote)
        .env("GIT_CONFIG_VALUE_0", URL)
        .env("GIT_CONFIG_KEY_1", &remote)
        .env("GIT_CONFIG_VALUE_1", "ssh://git@github.com/owner/repo")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn ok(temp: &Path, args: &[&str]) -> String {
    let output = rhq(temp, args, "");
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn clones_submodules_by_default_and_update_pulls() {
    let temp = fixture();
    let checkout = temp.path().join("root/github.com/owner/repo");
    ok(temp.path(), &["get", "owner/repo"]);
    assert!(checkout.join("dep/module").exists());

    commit(&temp.path().join("origin"), "third");
    ok(temp.path(), &["get", "owner/repo"]);
    assert!(!checkout.join("third").exists());
    ok(temp.path(), &["get", "-u", "--silent", "owner/repo"]);
    assert!(checkout.join("third").exists());
    ok(temp.path(), &["get", "--update", "owner/repo"]);
}

#[test]
fn passes_clone_options_to_git() {
    let temp = fixture();
    let checkout = temp.path().join("root/github.com/owner/repo");
    let args = [
        "get",
        "-p",
        "-s",
        "--shallow",
        "--no-recursive",
        "-b",
        "side",
        "--vcs",
        "git",
        "--partial",
        "blobless",
        "owner/repo",
    ];
    ok(temp.path(), &args);
    assert!(!checkout.join("dep/module").exists());
    assert_eq!(
        git(&checkout, &["branch", "-a", "--format=%(refname:short)"])
            .lines()
            .next(),
        Some("side")
    );
    assert_eq!(
        git(&checkout, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(
        git(&checkout, &["config", "remote.origin.url"]),
        "ssh://git@github.com/owner/repo"
    );
    assert_eq!(
        git(&checkout, &["config", "remote.origin.partialclonefilter"]),
        "blob:none"
    );
}

#[test]
fn bare_clones_are_listed_and_updated() {
    for (flag, gitdir) in [("--bare", "repo.git"), ("--clean-bare", "repo/.git")] {
        let temp = fixture();
        let gitdir = temp.path().join("root/github.com/owner").join(gitdir);
        ok(temp.path(), &["get", flag, "owner/repo"]);
        assert_eq!(git(&gitdir, &["rev-parse", "--is-bare-repository"]), "true");

        commit(&temp.path().join("origin"), "third");
        ok(temp.path(), &["get", flag, "-u", "owner/repo"]);
        assert_eq!(git(&gitdir, &["log", "-1", "--format=%s", "main"]), "third");

        let name = if flag == "--bare" { "repo.git" } else { "repo" };
        assert_eq!(
            ok(temp.path(), &["list"]),
            format!("github.com/owner/{name}\n")
        );
        let bare = if flag == "--bare" {
            "--bare"
        } else {
            "--exact"
        };
        assert_eq!(
            ok(temp.path(), &["list", bare, URL]),
            format!("github.com/owner/{name}\n")
        );
    }
}

#[test]
fn gets_many_from_arguments_or_stdin() {
    for parallel in [false, true] {
        let temp = fixture();
        let checkout = temp.path().join("root/github.com/owner/repo");
        let args: &[&str] = if parallel { &["get", "-P"] } else { &["get"] };
        let output = rhq(temp.path(), args, "owner/repo\ngithub.com/owner/repo\n");
        assert!(output.status.success(), "{output:?}");
        assert!(checkout.join("second").exists());

        let output = rhq(temp.path(), &[args, &["bad", "owner/repo"]].concat(), "");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("bad"));
    }
}

#[test]
fn look_starts_the_shell_in_the_first_repository() {
    let temp = fixture();
    let stdout = ok(temp.path(), &["get", "--look", "-s", "owner/repo"]);
    let expected = temp.path().join("root/github.com/owner/repo");
    assert_eq!(
        Path::new(stdout.trim()).canonicalize().unwrap(),
        expected.canonicalize().unwrap()
    );
}

#[test]
fn list_exact_unique_and_root_all() {
    let temp = tempdir().unwrap();
    for name in [
        "github.com/a/tool",
        "github.com/b/tool",
        "github.com/a/toolkit",
    ] {
        fs::create_dir_all(temp.path().join("root").join(name).join(".git")).unwrap();
    }
    assert_eq!(
        ok(temp.path(), &["list", "-e", "tool"]),
        "github.com/a/tool\ngithub.com/b/tool\n"
    );
    assert_eq!(
        ok(temp.path(), &["list", "--exact", "a/tool"]),
        "github.com/a/tool\n"
    );
    assert_eq!(
        ok(temp.path(), &["list", "--unique", "-p"]),
        "a/tool\nb/tool\ntoolkit\n"
    );
    assert_eq!(
        ok(temp.path(), &["root", "--all"]),
        ok(temp.path(), &["root"])
    );
    assert!(
        !rhq(temp.path(), &["list", "--vcs", "svn"], "")
            .status
            .success()
    );
}
