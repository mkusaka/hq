use std::env;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, bail};

pub fn root() -> Result<PathBuf> {
    for key in ["RHQ_ROOT", "GHQ_ROOT"] {
        if let Some(value) = env::var_os(key) {
            return absolute(value);
        }
    }

    let output = Command::new("git")
        .args(["config", "--null", "--path", "--get", "ghq.root"])
        .output()
        .context("failed to run git config")?;
    match output.status.code() {
        Some(0) => {
            let mut bytes = output.stdout;
            if bytes.pop() != Some(0) {
                bail!("invalid git config output");
            }
            absolute(OsString::from_vec(bytes))
        }
        Some(1) if output.stderr.is_empty() => {
            let home = env::home_dir().context("cannot determine home directory")?;
            Ok(home.join("ghq"))
        }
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
