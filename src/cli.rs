use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Clone a repository unless it is already present.
    Get { repository: String },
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
