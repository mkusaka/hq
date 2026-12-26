use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};

use crate::repository::Repository;

pub fn run(root: &Path, input: &str) -> Result<()> {
    let repository = Repository::parse(input)?;
    let destination = repository.destination(root);
    let parent = destination.parent().context("missing repository parent")?;

    // Check each directory before creating anything beneath it. In particular,
    // never let a symlink in a host or group redirect a clone outside the root.
    fs::create_dir_all(root).with_context(|| format!("cannot create {}", root.display()))?;
    require_directory(root)?;
    let mut current = root.to_owned();
    for part in parent.strip_prefix(root)? {
        current.push(part);
        match fs::create_dir(&current) {
            Ok(()) => continue,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => require_directory(&current)?,
            Err(e) => {
                let message = format!("cannot create {}", current.display());
                return Err(e).context(message);
            }
        }
        // A nested clone would be invisible to list, which prunes worktrees.
        ensure!(
            !current.join(".git").try_exists()?,
            "cannot clone inside repository {}",
            current.display()
        );
    }

    match destination.symlink_metadata() {
        Ok(metadata) => {
            ensure!(
                metadata.is_dir() && is_worktree(&destination)?,
                "{} already exists and is not a Git worktree",
                destination.display()
            );
            return Ok(());
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            let message = format!("cannot inspect {}", destination.display());
            return Err(e).context(message);
        }
    }

    let status = Command::new("git")
        .args(["clone", "--"])
        .arg(repository.remote)
        .arg(&destination)
        .status()
        .context("cannot run git clone")?;
    ensure!(status.success(), "git clone failed ({status})");
    Ok(())
}

fn require_directory(path: &Path) -> Result<()> {
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "{} must be a directory, not a symlink or file",
        path.display()
    );
    Ok(())
}

fn is_worktree(path: &Path) -> Result<bool> {
    // Probe this exact marker. An upward search could find a parent repository.
    let marker = path.join(".git");
    match marker.symlink_metadata() {
        Ok(meta) if meta.is_dir() || meta.is_file() => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    Ok(gix_discover::is_git(&marker).is_ok())
}
