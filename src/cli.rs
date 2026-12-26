use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Print the repository root.
    Root,
    /// List repositories matching an optional substring.
    List {
        /// Print absolute paths.
        #[arg(short = 'p', long)]
        full_path: bool,
        query: Option<String>,
    },
}
