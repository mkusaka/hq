use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Clone repositories unless they are already present.
    Get(GetArgs),
    /// Print the repository root.
    Root {
        /// Show all roots (rhq has exactly one).
        #[arg(long)]
        all: bool,
    },
    /// List repositories matching an optional substring.
    List(ListArgs),
    /// Print a shell function, rhr, that changes to a repository chosen in the picker.
    Init { shell: Shell },
    /// Copy the global ghq.root Git setting to rhq.root.
    MigrateConfig {
        /// Print what would change without writing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Args)]
pub struct GetArgs {
    /// Repositories to get. Read from standard input, one per line, if omitted.
    pub repositories: Vec<String>,
    /// Update the local repository if it is already cloned.
    #[arg(short, long)]
    pub update: bool,
    /// Clone with SSH.
    #[arg(short = 'p')]
    pub ssh: bool,
    /// Do a shallow clone.
    #[arg(long)]
    pub shallow: bool,
    /// Start a shell in the first repository afterwards.
    #[arg(short, long)]
    pub look: bool,
    /// Version control system of the repository.
    #[arg(long)]
    pub vcs: Option<Vcs>,
    /// Clone or update silently.
    #[arg(short, long)]
    pub silent: bool,
    /// Do not fetch submodules.
    #[arg(long)]
    pub no_recursive: bool,
    /// Clone only this branch.
    #[arg(short, long)]
    pub branch: Option<String>,
    /// Get up to six repositories at a time. Implies --silent.
    #[arg(short = 'P', long)]
    pub parallel: bool,
    /// Do a bare clone into <name>.git.
    #[arg(long)]
    pub bare: bool,
    /// Do a bare clone into <name>/.git. Implies --bare.
    #[arg(long)]
    pub clean_bare: bool,
    /// Do a partial clone.
    #[arg(long)]
    pub partial: Option<Partial>,
}

#[derive(Args)]
pub struct ListArgs {
    pub query: Option<String>,
    /// Match the name, owner/name or the whole path exactly.
    #[arg(short, long)]
    pub exact: bool,
    /// Version control system to match.
    #[arg(long)]
    pub vcs: Option<Vcs>,
    /// Print absolute paths.
    #[arg(short = 'p', long)]
    pub full_path: bool,
    /// Print the shortest unique subpaths.
    #[arg(long)]
    pub unique: bool,
    /// Resolve a URL query to a bare repository.
    #[arg(long)]
    pub bare: bool,
    /// Choose a repository interactively with the built-in picker.
    #[arg(short = 'r', long)]
    pub select: bool,
    /// Initial query for --select.
    #[arg(long = "query", value_name = "QUERY", requires = "select")]
    pub picker_query: Option<String>,
}

// rhq only handles Git, so this only rejects other values.
#[derive(Clone, Copy, ValueEnum)]
pub enum Vcs {
    Git,
    Github,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Partial {
    Blobless,
    Treeless,
}
