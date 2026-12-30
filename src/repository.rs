use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use url::Url;

#[derive(Debug)]
pub struct Repository {
    pub remote: String,
    relative: PathBuf,
}

fn valid_segment(segment: &str) -> bool {
    !matches!(segment, "" | "." | "..")
        && !segment.eq_ignore_ascii_case(".git")
        && !segment.contains([':', '@'])
}

impl Repository {
    pub fn parse(input: &str) -> Result<Self> {
        ensure!(
            !input.contains(['\\', '%', '?', '#'])
                && !input.chars().any(|c| c.is_control() || c.is_whitespace()),
            "invalid character in repository"
        );

        let remote = input.strip_suffix('/').unwrap_or(input);
        let expanded = if remote.contains("://") {
            remote.to_owned()
        } else if let Some((authority, path)) = remote.split_once(':') {
            ensure!(
                authority.contains('@') && !authority.contains('/'),
                "expected user@host:path"
            );
            format!("ssh://{authority}/{path}")
        } else if remote.matches('/').count() == 1 {
            format!("https://github.com/{remote}")
        } else {
            format!("https://{remote}")
        };

        // Check the original segments before URL parsing can fold away '..'.
        let (_, rest) = expanded.split_once("://").context("missing scheme")?;
        let (authority, path) = rest.split_once('/').context("missing repository path")?;
        let path = path.strip_suffix(".git").unwrap_or(path);
        ensure!(
            !authority.is_empty() && path.contains('/') && path.split('/').all(valid_segment),
            "expected a host and a valid owner/repository path"
        );

        let url = Url::parse(&expanded).context("invalid repository URL")?;
        ensure!(
            matches!(url.scheme(), "https" | "ssh")
                && url.password().is_none()
                && (url.scheme() == "ssh" || !authority.contains('@')),
            "expected HTTPS or SSH without embedded credentials"
        );
        let host = url.host_str().context("missing repository host")?;
        ensure!(
            !host.starts_with(['-', '.']) && !url.username().starts_with('-'),
            "invalid repository host or user"
        );
        let relative = Path::new(&host.to_ascii_lowercase()).join(path);
        // Git dispatches on a lowercase scheme. Keep the original authority
        // and path, including SSH aliases, ports and case-sensitive names.
        let remote = if remote.contains("://") {
            format!("{}://{rest}", url.scheme())
        } else if remote.contains(':') {
            remote.to_owned()
        } else {
            expanded
        };
        Ok(Self { remote, relative })
    }

    pub fn destination(&self, root: &Path) -> PathBuf {
        root.join(&self.relative)
    }

    pub fn relative(&self) -> &Path {
        &self.relative
    }

    /// The path below the root of a classic bare clone.
    pub fn bare_relative(&self) -> PathBuf {
        let mut path = self.relative.clone().into_os_string();
        path.push(".git");
        path.into()
    }

    /// Rewrites an HTTPS remote to SSH; SSH remotes are left alone.
    pub fn use_ssh(&mut self) {
        if let Some(rest) = self.remote.strip_prefix("https://") {
            self.remote = format!("ssh://git@{rest}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_spellings_share_a_destination_and_preserve_transport() {
        let root = Path::new("/repos");
        let https = "https://github.com/foo/bar";
        let scp = "git@github.com:foo/bar.git";
        let ssh = "ssh://git@github.com/foo/bar.git";
        let git = "https://github.com/foo/bar.git";
        for (input, remote) in [
            ("foo/bar", https),
            ("foo/bar/", https),
            ("github.com/foo/bar", https),
            (https, https),
            (git, git),
            (scp, scp),
            (ssh, ssh),
        ] {
            let repo = Repository::parse(input).unwrap();
            assert_eq!(repo.remote, remote);
            assert_eq!(repo.destination(root), root.join("github.com/foo/bar"));
        }
    }

    #[test]
    fn nested_groups_keep_case_and_only_strip_the_final_suffix() {
        let repo = Repository::parse("gitlab.com/Team/sub.git/Project.git").unwrap();
        assert_eq!(repo.remote, "https://gitlab.com/Team/sub.git/Project.git");
        assert_eq!(
            repo.destination(Path::new("repos")),
            Path::new("repos/gitlab.com/Team/sub.git/Project")
        );
    }

    #[test]
    fn ssh_port_is_kept_in_the_remote_only() {
        let input = "ssh://git@EXAMPLE.org:2222/team/repo.git";
        let repo = Repository::parse(input).unwrap();
        assert_eq!(repo.remote, input);
        assert_eq!(repo.relative, Path::new("example.org/team/repo"));
    }

    #[test]
    fn normalizes_only_the_scheme_for_git() {
        let ssh = Repository::parse("SSH://Git@Alias:2222/Team/Repo.git").unwrap();
        assert_eq!(ssh.remote, "ssh://Git@Alias:2222/Team/Repo.git");
        let https = Repository::parse("HtTpS://Example.org/Team/Repo").unwrap();
        assert_eq!(https.remote, "https://Example.org/Team/Repo");
        let scp = Repository::parse("Git@Alias:Team/Repo.git").unwrap();
        assert_eq!(scp.remote, "Git@Alias:Team/Repo.git");
    }

    #[test]
    fn rejects_invalid_or_ambiguous_inputs() {
        for input in [
            "",
            "repo",
            "/tmp/repo",
            "./foo/bar",
            "../foo/bar",
            "foo/..",
            "foo/...git",
            "foo/.git",
            "foo/bar//",
            "foo/bar\n",
            "foo/bar?query",
            "foo/bar#fragment",
            "file:///tmp/repo",
            "https:///foo/bar",
            "https://example.org/repo",
            "https://user:password@example.org/foo/bar",
            "https://example.org/foo/../bar/repo",
            "https://example.org/foo/%2e%2e/repo",
            "git@host:/foo/bar",
            "git@host:foo/../../repo",
            "git@-host:foo/bar",
            "-user@host:foo/bar",
            "ssh://-user@host/foo/bar",
            "ssh://-host/foo/bar",
            "--upload-pack=command",
            "host/foo/.git/config",
            "host/foo/.Git/config",
            "host/foo//bar",
            "host/foo\\bar/repo",
        ] {
            assert!(Repository::parse(input).is_err(), "{input:?}");
        }
    }
}
