mod cli;
mod config;
mod get;
mod list;
mod repository;

use clap::Parser;
use cli::{Cli, Command};

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let root = config::root()?;
    match cli.command {
        Command::Get { repository } => get::run(&root, &repository),
        Command::Root => {
            println!("{}", root.display());
            Ok(())
        }
        Command::List { full_path, query } => list::run(&root, full_path, query.as_deref()),
    }
}
