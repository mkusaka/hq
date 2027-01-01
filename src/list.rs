use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, BufWriter, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result, ensure};

use crate::cli::ListArgs;
use crate::get::is_bare;
use crate::repository::Repository;

pub fn run(root: &Path, args: ListArgs) -> Result<ExitCode> {
    // A URL query means the path it would be cloned to.
    let query = args.query.map(|query| {
        if !query.contains("://") && !(query.contains('@') && query.contains(':')) {
            return query;
        }
        match Repository::parse(&query) {
            Ok(repository) if args.bare => repository.bare_relative().display().to_string(),
            Ok(repository) => repository.relative().display().to_string(),
            Err(_) => query,
        }
    });
    let matches = |relative: &Path| {
        query.as_deref().is_none_or(|q| {
            if args.exact {
                suffixes(relative.as_os_str()).any(|suffix| suffix == q.as_bytes())
            } else {
                relative.to_string_lossy().contains(q)
            }
        })
    };

    match root.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(if args.select {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            });
        }
        Err(e) => return Err(e).with_context(|| format!("cannot inspect {}", root.display())),
        Ok(meta) => ensure!(meta.is_dir(), "invalid repository root: {}", root.display()),
    }

    let mut repos: Vec<OsString> = Vec::new();
    let mut pending = vec![root.to_owned()];
    while let Some(mut path) = pending.pop() {
        for entry in fs::read_dir(&path).with_context(|| path.display().to_string())? {
            let entry = entry?;
            let name = entry.file_name();
            if !entry.file_type()?.is_dir() || name == ".git" {
                continue;
            }
            path.push(name);
            // Probe the marker before opening the directory, even for filtered results.
            path.push(".git");
            let is_repo = match path.symlink_metadata() {
                Ok(meta) => meta.is_dir() || meta.is_file(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => false,
                Err(e) => return Err(e).with_context(|| path.display().to_string()),
            };
            path.pop();
            if is_repo || is_bare(&path) {
                let relative = path.strip_prefix(root)?;
                if matches(relative) {
                    let output = if args.full_path && !args.unique {
                        path.as_path()
                    } else {
                        relative
                    };
                    repos.push(output.as_os_str().to_owned());
                }
            } else {
                pending.push(path.clone());
            }
            path.pop();
        }
    }

    if args.unique {
        let mut count = HashMap::new();
        for suffix in repos.iter().flat_map(|repo| suffixes(repo)) {
            *count.entry(suffix.to_owned()).or_insert(0) += 1;
        }
        repos = repos
            .iter()
            .filter_map(|repo| suffixes(repo).find(|suffix| count[*suffix] == 1))
            .map(|suffix| OsStr::from_bytes(suffix).to_owned())
            .collect();
    }
    repos.sort_unstable();
    if args.select {
        let Some(repo) = crate::picker::run(repos, args.picker_query.unwrap_or_default())? else {
            return Ok(ExitCode::from(1));
        };
        let mut out = BufWriter::new(io::stdout().lock());
        out.write_all(repo.as_encoded_bytes())?;
        out.write_all(b"\n")?;
        out.flush()?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut out = BufWriter::new(io::stdout().lock());
    for repo in repos {
        out.write_all(repo.as_encoded_bytes())?;
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

/// The trailing path components, shortest first: name, owner/name, host/owner/name.
fn suffixes(path: &OsStr) -> impl Iterator<Item = &[u8]> {
    let bytes = path.as_bytes();
    (0..bytes.len())
        .rev()
        .filter(move |&i| i == 0 || bytes[i - 1] == b'/')
        .map(move |i| &bytes[i..])
}
