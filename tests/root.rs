use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

use tempfile::tempdir;

fn root(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rhq"));
    cmd.arg("root")
        .current_dir(home)
        .env_clear()
        .env("PATH", env::var_os("PATH").unwrap())
        .env("HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join(".gitconfig"))
        .env("GIT_CEILING_DIRECTORIES", home.parent().unwrap());
    cmd
}

fn assert_root(cmd: &mut Command, expected: &Path) {
    let output = cmd.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let mut line = expected.as_os_str().as_bytes().to_vec();
    line.push(b'\n');
    assert_eq!(output.stdout, line);
    assert!(!expected.exists());
}

fn assert_error(cmd: &mut Command) {
    let output = cmd.output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!output.stderr.is_empty(), "{output:?}");
}

#[test]
fn defaults_to_src_under_home_without_creating_it() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    assert_root(&mut root(home), &home.join("src"));
}

#[test]
fn preserves_non_utf8_bytes_in_the_root() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(OsStr::from_bytes(b"src-\xff"));
    assert_root(root(dir.path()).env("RHQ_ROOT", &path), &path);
}

#[test]
fn resolves_git_config_tilde_and_preserves_spaces_and_unicode() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let name = "source \u{03bb}";
    let config = format!("[ghq]\n    root = ~/{name}\n");
    fs::write(home.join(".gitconfig"), config).unwrap();
    assert_root(&mut root(home), &home.join(name));
}

#[test]
fn rhq_root_overrides_ghq_root_which_overrides_git_config() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::write(home.join(".gitconfig"), "[ghq]\nroot = ~/configured\n").unwrap();
    let mut cmd = root(home);
    cmd.env("GHQ_ROOT", home.join("legacy"));
    assert_root(&mut cmd, &home.join("legacy"));
    cmd.env("RHQ_ROOT", home.join("primary"));
    assert_root(&mut cmd, &home.join("primary"));
}

#[test]
fn relative_root_is_absolute_and_has_no_trailing_separator() {
    let dir = tempdir().unwrap();
    let cwd = dir.path().canonicalize().unwrap();
    let mut cmd = root(&cwd);
    cmd.env("RHQ_ROOT", "./relative/path/");
    assert_root(&mut cmd, &cwd.join("relative/path"));
}

#[test]
fn empty_values_do_not_fall_back_to_a_different_directory() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let mut cmd = root(home);
    cmd.env("GHQ_ROOT", home.join("fallback"));
    cmd.env("RHQ_ROOT", "");
    assert_error(&mut cmd);
    assert_error(root(home).env("GHQ_ROOT", ""));
    fs::write(home.join(".gitconfig"), "[ghq]\nroot =\n").unwrap();
    assert_error(&mut root(home));
}

#[test]
fn malformed_git_config_is_an_error_unless_overridden() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::write(home.join(".gitconfig"), "[ghq\n").unwrap();
    assert_error(&mut root(home));
    let mut cmd = root(home);
    cmd.env("RHQ_ROOT", home.join("explicit"));
    assert_root(&mut cmd, &home.join("explicit"));
}

#[test]
fn migrate_config_copies_ghq_root_once_and_rhq_root_wins() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let config = home.join(".gitconfig");
    fs::write(&config, "[ghq]\nroot = ~/old\nuser = me\n").unwrap();
    let migrate = |args: &[&str]| {
        let mut cmd = root(home);
        let program = cmd.get_program().to_owned();
        let envs: Vec<_> = cmd
            .get_envs()
            .filter_map(|(key, value)| Some((key.to_owned(), value?.to_owned())))
            .collect();
        cmd = Command::new(program);
        cmd.env_clear().envs(envs).arg("migrate-config").args(args);
        let output = cmd.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        output
    };

    let dry = migrate(&["--dry-run"]);
    assert_eq!(dry.stdout, b"rhq.root = ~/old\n");
    assert!(String::from_utf8_lossy(&dry.stderr).contains("ghq.user"));
    assert!(!fs::read_to_string(&config).unwrap().contains("[rhq]"));

    migrate(&[]);
    assert_root(&mut root(home), &home.join("old"));
    let written = fs::read_to_string(&config).unwrap();
    let changed = written.replacen("root = ~/old", "root = ~/new", 1);
    assert!(changed.contains("~/new"));
    fs::write(&config, changed).unwrap();
    assert!(migrate(&[]).stdout.is_empty());
    assert_root(&mut root(home), &home.join("old"));
}

#[test]
fn migrate_config_keeps_the_ghq_default_directory_if_it_exists() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("ghq")).unwrap();
    let mut cmd = root(home);
    // Reuse the isolated environment with another subcommand.
    let mut migrate = Command::new(cmd.get_program());
    migrate.env_clear().arg("migrate-config");
    for (key, value) in cmd.get_envs() {
        migrate.env(key, value.unwrap());
    }
    assert_eq!(migrate.output().unwrap().stdout, b"rhq.root = ~/ghq\n");
    let output = cmd.output().unwrap();
    let expected = format!("{}\n", home.join("ghq").display());
    assert_eq!(output.stdout, expected.as_bytes());
}
