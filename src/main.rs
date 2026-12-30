mod cli;
mod config;
mod get;
mod list;
mod repository;

use std::io::{self, Write};

use clap::Parser;
use cli::{Cli, Command};

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Get(args) => get::run(&config::root()?, args),
        // There is only one root, so --all prints the same thing.
        Command::Root { all: _ } => {
            let root = config::root()?;
            let mut out = io::stdout().lock();
            out.write_all(root.as_os_str().as_encoded_bytes())?;
            out.write_all(b"\n")?;
            Ok(())
        }
        Command::List(args) => list::run(&config::root()?, args),
        Command::MigrateConfig { dry_run } => config::migrate(dry_run),
    }
}
