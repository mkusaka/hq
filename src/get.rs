use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{self, ErrorKind, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use anyhow::{Context, Result, bail, ensure};

use crate::cli::{GetArgs, Partial};
use crate::repository::Repository;

pub fn run(root: &Path, mut args: GetArgs) -> Result<()> {
    let mut inputs = std::mem::take(&mut args.repositories);
    if inputs.is_empty() {
        ensure!(!io::stdin().is_terminal(), "no repository given");
        for line in io::stdin().lines() {
            let line = line?;
            if !line.is_empty() {
                inputs.push(line);
            }
        }
    }
    args.silent |= args.parallel;

    let first = if args.parallel {
        get_parallel(root, &inputs, &args)?
    } else {
        let mut first = None;
        for input in &inputs {
            let path = get(root, input, &args).with_context(|| format!("failed to get {input}"))?;
            first.get_or_insert(path);
        }
        first
    };

    match first {
        Some(path) if args.look => look(root, &path),
        _ => Ok(()),
    }
}

/// Returns the path of the first repository.
fn get_parallel(root: &Path, inputs: &[String], args: &GetArgs) -> Result<Option<PathBuf>> {
    // Two spellings of one repository must not clone into the same directory at once.
    let mut seen = HashSet::new();
    let unique = inputs
        .iter()
        .filter(|input| match Repository::parse(input) {
            Ok(repository) => seen.insert(repository.relative().to_owned()),
            Err(_) => true,
        });
    let queue = Mutex::new(unique.enumerate());
    let first = Mutex::new(None);
    let failed = Mutex::new(0);

    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                loop {
                    let Some((index, input)) = queue.lock().unwrap().next() else {
                        break;
                    };
                    match get(root, input, args) {
                        Ok(path) if index == 0 => *first.lock().unwrap() = Some(path),
                        Ok(_) => {}
                        Err(e) => {
                            eprintln!("failed to get {input}: {e:#}");
                            *failed.lock().unwrap() += 1;
                        }
                    }
                }
            });
        }
    });

    let failed = failed.into_inner()?;
    ensure!(failed == 0, "failed to get {failed} repositories");
    Ok(first.into_inner()?)
}

fn get(root: &Path, input: &str, args: &GetArgs) -> Result<PathBuf> {
    let mut repository = Repository::parse(input)?;
    if args.ssh {
        repository.use_ssh();
    }
    let bare = args.bare || args.clean_bare;
    let destination = if bare && !args.clean_bare {
        root.join(repository.bare_relative())
    } else {
        repository.destination(root)
    };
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
        // A nested clone would be invisible to list, which prunes repositories.
        ensure!(
            !current.join(".git").try_exists()? && !is_bare(&current),
            "cannot clone inside repository {}",
            current.display()
        );
    }

    match destination.symlink_metadata() {
        Ok(metadata) => {
            let is_repository = if bare && !args.clean_bare {
                is_bare(&destination)
            } else {
                is_worktree(&destination)?
            };
            ensure!(
                metadata.is_dir() && is_repository,
                "{} already exists and is not a Git repository",
                destination.display()
            );
            if args.update {
                update(&destination, &repository.remote, args)?;
            } else {
                eprintln!("    exists {}", destination.display());
            }
            return Ok(destination);
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            let message = format!("cannot inspect {}", destination.display());
            return Err(e).context(message);
        }
    }

    let mut command = Command::new("git");
    command.arg("clone");
    if args.silent {
        command.arg("--quiet");
    }
    if args.shallow {
        command.args(["--depth", "1"]);
    }
    if let Some(branch) = &args.branch {
        command
            .arg(format!("--branch={branch}"))
            .arg("--single-branch");
    }
    if bare {
        command.arg("--bare");
    } else if !args.no_recursive {
        command.arg("--recursive");
    }
    match args.partial {
        Some(Partial::Blobless) => _ = command.arg("--filter=blob:none"),
        Some(Partial::Treeless) => _ = command.arg("--filter=tree:0"),
        None => {}
    }
    let target = if args.clean_bare {
        destination.join(".git")
    } else {
        destination.clone()
    };
    let status = command
        .arg("--")
        .arg(&repository.remote)
        .arg(target)
        .status()
        .context("cannot run git clone")?;
    ensure!(status.success(), "git clone failed ({status})");
    Ok(destination)
}

fn update(path: &Path, remote: &str, args: &GetArgs) -> Result<()> {
    let git = |command: &[&str]| -> Result<()> {
        let status = Command::new("git")
            .current_dir(path)
            .args(command)
            .status()
            .context("cannot run git")?;
        ensure!(
            status.success(),
            "git {} failed ({status})",
            command.join(" ")
        );
        Ok(())
    };
    let quiet: &[&str] = if args.silent { &["--quiet"] } else { &[] };

    if args.bare || args.clean_bare {
        return git(&[&["fetch"], quiet, &["--", remote, "*:*"]].concat());
    }
    let has_upstream = Command::new("git")
        .current_dir(path)
        .args(["rev-parse", "@{upstream}"])
        .output()
        .context("cannot run git")?
        .status
        .success();
    if !has_upstream {
        return git(&[&["fetch", "--no-recurse-submodules"], quiet].concat());
    }
    git(&[&["pull", "--ff-only", "--no-recurse-submodules"], quiet].concat())?;
    if args.no_recursive {
        return Ok(());
    }

    const UPDATE: [&str; 8] = [
        "-c",
        "fetch.recurseSubmodules=false",
        "-c",
        "submodule.recurse=false",
        "submodule",
        "update",
        "--init",
        "--quiet",
    ];
    let update = &UPDATE[..if args.silent { 8 } else { 7 }];
    git(&["submodule", "sync", "--quiet"])?;
    git(update)?;
    // Update each level before descending so sync reads the new .gitmodules.
    let nested = format!("git submodule sync --quiet && git {}", update.join(" "));
    git(&[&["submodule"], quiet, &["foreach", "--recursive", &nested]].concat())
}

fn look(root: &Path, path: &Path) -> Result<()> {
    let shell = env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let relative = path.strip_prefix(root)?;
    let status = Command::new(shell)
        .current_dir(path)
        // GHQ_LOOK keeps prompts written for ghq working.
        .env("GHQ_LOOK", relative)
        .env("RHQ_LOOK", relative)
        .status()
        .context("cannot start a shell")?;
    if !status.success() {
        bail!("shell exited with {status}");
    }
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

/// Bare clones are recognized by their .git suffix, as ghq does.
pub fn is_bare(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "git")
        && gix_discover::is_git(path).is_ok()
}
