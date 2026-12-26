use std::fs;
use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use walkdir::WalkDir;

pub fn run(root: &Path, full_path: bool, query: Option<&str>) -> Result<()> {
    match root.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("cannot inspect {}", root.display())),
        Ok(meta) => ensure!(meta.is_dir(), "invalid repository root: {}", root.display()),
    }

    let mut repos = Vec::new();
    let mut entries = WalkDir::new(root)
        .min_depth(1)
        .follow_root_links(false)
        .into_iter();
    while let Some(entry) = entries.next() {
        let entry = entry?;
        if !entry.file_type().is_dir() {
            continue;
        }
        if entry.file_name() == ".git" {
            entries.skip_current_dir();
            continue;
        }

        let path = entry.path();
        let marker = path.join(".git");
        match fs::symlink_metadata(&marker) {
            Ok(meta) if meta.is_dir() || meta.is_file() => (),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e).with_context(|| marker.display().to_string()),
        }

        // Prune before filtering so a query cannot expose nested repositories.
        entries.skip_current_dir();
        let relative = path.strip_prefix(root)?;
        if query.is_none_or(|q| relative.to_string_lossy().contains(q)) {
            let output = if full_path { path } else { relative };
            repos.push(output.as_os_str().to_owned());
        }
    }

    repos.sort_unstable();
    let mut out = io::stdout().lock();
    for repo in repos {
        out.write_all(repo.as_encoded_bytes())?;
        out.write_all(b"\n")?;
    }
    Ok(())
}
