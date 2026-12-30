use std::env;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

pub fn root() -> Result<PathBuf> {
    for key in ["RHQ_ROOT", "GHQ_ROOT"] {
        if let Some(value) = env::var_os(key) {
            return absolute(value);
        }
    }

    // One subprocess for both keys.
    let pattern = r"^(rhq|ghq)\.root$";
    let output = git_config(&["--null", "--path", "--get-regexp", pattern])?.unwrap_or_default();
    let mut found = [None, None];
    for entry in output
        .split(|&byte| byte == 0)
        .filter(|entry| !entry.is_empty())
    {
        // A key without "=" has no newline; it reads as an empty value.
        let mut parts = entry.splitn(2, |&byte| byte == b'\n');
        let index = usize::from(parts.next() != Some(b"rhq.root"));
        // The last value of a key wins.
        found[index] = Some(parts.next().unwrap_or_default().to_vec());
    }
    if let Some(value) = found.into_iter().flatten().next() {
        return absolute(OsString::from_vec(value));
    }
    let home = env::home_dir().context("cannot determine home directory")?;
    Ok(home.join("src"))
}

pub fn migrate(dry_run: bool) -> Result<()> {
    if env::var_os("GHQ_ROOT").is_some() {
        eprintln!("GHQ_ROOT is set: rename it to RHQ_ROOT in your shell configuration");
    }
    let global = |args: &[&str]| git_config(&[&["--global", "--includes"], args].concat());

    if let Some(keys) = global(&["--name-only", "--get-regexp", r"^ghq\."])? {
        for key in String::from_utf8_lossy(&keys).lines() {
            if key != "ghq.root" {
                eprintln!("not migrated (unsupported by rhq): {key}");
            }
        }
    }
    let value = match global(&["--null", "--get", "ghq.root"])? {
        Some(mut value) => {
            ensure!(value.pop() == Some(0), "invalid git config output");
            value
        }
        // Without ghq.root, ghq used ~/ghq, which is not rhq's default.
        None if env::home_dir().is_some_and(|home| home.join("ghq").is_dir()) => b"~/ghq".to_vec(),
        None => {
            eprintln!("nothing to migrate: ghq.root is not set in the global Git config");
            return Ok(());
        }
    };
    if global(&["--get", "rhq.root"])?.is_some() {
        eprintln!("rhq.root is already set; leaving it unchanged");
        return Ok(());
    }

    let value = OsString::from_vec(value);
    println!("rhq.root = {}", value.to_string_lossy());
    if !dry_run {
        let status = Command::new("git")
            .args(["config", "--global", "rhq.root"])
            .arg(&value)
            .status()
            .context("failed to run git config")?;
        ensure!(status.success(), "git config failed ({status})");
    }
    Ok(())
}

/// Returns None if the key is not set.
fn git_config(args: &[&str]) -> Result<Option<Vec<u8>>> {
    let output = Command::new("git")
        .arg("config")
        .args(args)
        .output()
        .context("failed to run git config")?;
    match output.status.code() {
        Some(0) => Ok(Some(output.stdout)),
        Some(1) if output.stderr.is_empty() => Ok(None),
        _ => bail!(
            "git config failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ),
    }
}

fn absolute(value: OsString) -> Result<PathBuf> {
    if value.is_empty() {
        bail!("repository root cannot be empty");
    }
    std::path::absolute(value)
        .map(|path| path.components().collect())
        .context("cannot resolve repository root")
}
