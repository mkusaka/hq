mod cli;
mod config;
mod get;
mod list;
mod repository;

use std::io::{self, Write};

use clap::Parser;
use cli::{Cli, Command};

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let root = config::root()?;
    match cli.command {
        Command::Get { repository } => get::run(&root, &repository),
        Command::Root => {
            let mut out = io::stdout().lock();
            out.write_all(root.as_os_str().as_encoded_bytes())?;
            out.write_all(b"\n")?;
            Ok(())
        }
        Command::List { full_path, query } => list::run(&root, full_path, query.as_deref()),
    }
}
