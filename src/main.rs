mod cli;
mod config;
mod get;
mod list;
mod picker;
mod repository;

use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Command, Shell};

const POSIX_INIT: &str = r#"rhr() {
  local repo
  repo="$(command rhq list -r --query="$*")" && cd -- "$(command rhq root)/$repo"
}
"#;
const FISH_INIT: &str = r#"function rhr
    set -l repo (command rhq list -r --query="$argv")
    and cd (command rhq root)/"$repo"
end
"#;

fn main() -> Result<ExitCode> {
    if let Some(code) = hfzf_subcommand() {
        std::process::exit(code);
    }
    let code = match Cli::parse().command {
        Command::Get(args) => {
            get::run(&config::root()?, args)?;
            ExitCode::SUCCESS
        }
        // There is only one root, so --all prints the same thing.
        Command::Root { all: _ } => {
            let root = config::root()?;
            let mut out = io::stdout().lock();
            out.write_all(root.as_os_str().as_encoded_bytes())?;
            out.write_all(b"\n")?;
            ExitCode::SUCCESS
        }
        Command::List(args) => list::run(&config::root()?, args)?,
        Command::Init { shell } => {
            let script = match shell {
                Shell::Zsh | Shell::Bash => POSIX_INIT,
                Shell::Fish => FISH_INIT,
            };
            io::stdout().lock().write_all(script.as_bytes())?;
            ExitCode::SUCCESS
        }
        Command::MigrateConfig { dry_run } => {
            config::migrate(dry_run)?;
            ExitCode::SUCCESS
        }
    };
    Ok(code)
}

/// Hidden entry point that runs heme's hfzf filter inside the rhq binary.
fn hfzf_subcommand() -> Option<i32> {
    let mut args = std::env::args_os();
    args.next()?;
    if args.next()?.as_os_str().as_bytes() != b"__hfzf" {
        return None;
    }
    let raw: Vec<Vec<u8>> = args
        .map(|arg| arg.as_os_str().as_bytes().to_vec())
        .collect();
    Some(i32::from(heme_fzf::exec_raw_words(&raw)))
}
