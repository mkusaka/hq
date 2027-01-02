use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::tempdir;

fn rhq(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rhq"))
        .env("RHQ_ROOT", root)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn empty_picker_exits_one_without_touching_the_terminal() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("root");
    fs::create_dir(&root).unwrap();
    for root in [root, dir.path().join("missing")] {
        for flag in ["-r", "--select"] {
            for args in [&["list", flag][..], &["list", flag, "--query=anything"][..]] {
                let output = rhq(&root, args);
                assert_eq!(output.status.code(), Some(1), "{output:?}");
                assert!(output.stdout.is_empty(), "{output:?}");
                assert!(output.stderr.is_empty(), "{output:?}");
            }
        }
    }
}

#[test]
fn picker_query_requires_select() {
    let dir = tempdir().unwrap();
    let output = rhq(dir.path(), &["list", "--query=foo"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("--select"),
        "{output:?}"
    );
}

fn hfzf(query: &str, input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rhq"))
        .args(["__hfzf", "--read0", "--print0", &format!("--query={query}")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn embedded_filter_matches_and_ranks_candidates() {
    let input = "github.com/a/rustfmt\0github.com/z/rust\0gitlab.com/x/abc\0";
    let output = hfzf("rust", input);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "github.com/z/rust\0github.com/a/rustfmt\0"
    );

    let output = hfzf("zzz", input);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
}

#[test]
fn init_function_changes_directory_unless_cancelled() {
    let dir = tempdir().unwrap();
    let target = dir.path().canonicalize().unwrap().join("a repo");
    fs::create_dir(&target).unwrap();
    // Stands in for the picker: succeeds only with the joined query.
    let fake = dir.path().join("rhq");
    fs::write(
        &fake,
        format!(
            "#!/bin/sh\ncase \"$*\" in\nroot) echo '{}' ;;\n'list -r --query=a b') echo 'a repo' ;;\n*) exit 1 ;;\nesac\n",
            target.parent().unwrap().display()
        ),
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    for shell in ["bash", "zsh", "fish"] {
        let init = rhq(dir.path(), &["init", shell]);
        assert!(init.status.success(), "{init:?}");
        let init = String::from_utf8(init.stdout).unwrap();
        for (call, expected) in [
            ("rhr a b", target.as_path()),
            ("rhr cancel", Path::new("/")),
        ] {
            // Skip shells that are not installed.
            let Ok(output) = Command::new(shell)
                .args(["-c", &format!("{init}\n{call}\npwd")])
                .env("PATH", &path)
                // Keep the user's startup files from changing PATH.
                .env("HOME", dir.path())
                .env("ZDOTDIR", dir.path())
                .env_remove("XDG_CONFIG_HOME")
                .current_dir("/")
                .output()
            else {
                continue;
            };
            assert_eq!(
                String::from_utf8_lossy(&output.stdout).trim_end(),
                expected.to_str().unwrap(),
                "{shell}: {output:?}"
            );
        }
    }
}
