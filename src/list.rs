use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};

pub fn run(root: &Path, full_path: bool, query: Option<&str>) -> Result<()> {
    match root.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("cannot inspect {}", root.display())),
        Ok(meta) => ensure!(meta.is_dir(), "invalid repository root: {}", root.display()),
    }

    let mut repos = Vec::new();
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
            if is_repo {
                let relative = path.strip_prefix(root)?;
                if query.is_none_or(|q| relative.to_string_lossy().contains(q)) {
                    let output = if full_path {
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

    repos.sort_unstable();
    let mut out = BufWriter::new(io::stdout().lock());
    for repo in repos {
        out.write_all(repo.as_encoded_bytes())?;
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(())
}
