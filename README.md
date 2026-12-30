# rhq

[![CI](https://github.com/mkusaka/rhq/actions/workflows/ci.yml/badge.svg)](https://github.com/mkusaka/rhq/actions/workflows/ci.yml)

Clone and find Git repositories in a single [ghq](https://github.com/x-motemen/ghq)-compatible directory tree. Requires Git on Linux or macOS. No index or background service.

## Install

Once the formula is published in [mkusaka/homebrew-tap](https://github.com/mkusaka/homebrew-tap):

```sh
brew tap mkusaka/tap
brew trust --formula mkusaka/tap/rhq  # Homebrew 6 or newer
brew install mkusaka/tap/rhq
```

From this checkout with stable Rust and Cargo:

```sh
cargo +stable install --locked --path .
```

## Use

```sh
rhq get rust-lang/rust
rhq get gitlab.com/team/subgroup/project
rhq get https://github.com/cli/cli.git
rhq get git@github.com:owner/repo.git
rhq get ssh://git@example.org:2222/team/tool.git

rhq root
rhq list
rhq list rust
rhq list -p
rhq list --full-path team/tool
```

- `get` expands `owner/repo` to GitHub over HTTPS. The destination is `<root>/<host>/<owner>/<repo>`, preserving subgroups and dropping the port and final `.git` suffix. Git handles new clones, authentication and URL rewriting. HTTPS and SSH share the same destination.
- [gitoxide](https://github.com/GitoxideLabs/gitoxide) checks the local Git metadata without launching Git. A worktree at that destination is left untouched, even if its remote differs. No pull, remote verification or automatic submodule initialization occurs. Other existing destinations and clones nested inside another managed repository are rejected.
- `list` prints sorted paths, one per line. The optional query is a case-sensitive substring of the relative path, including the host. Use `-p` for absolute paths. Discovery stops at a `.git` directory or file, including linked worktrees. It skips symlinks and nested submodules.
- `root` prints the absolute root without creating it. Set a single directory using `RHQ_ROOT`, `GHQ_ROOT`, or `git config ghq.root`, in that order. The fallback is `~/ghq`. Use an absolute path or a shell-expanded value such as `export RHQ_ROOT="$HOME/src"`. The root itself must be a real directory when present.

For an existing single-root ghq setup, compare `ghq list -p` with `rhq list -p` before switching. If ghq manages multiple roots, select one explicitly with `RHQ_ROOT`. Bare repositories and other version control systems are outside the scope of rhq.

To change directories with fzf:

```sh
repo=$(rhq list -p | fzf) && cd -- "$repo"
```

## Development

Run `make setup` on x86-64 Linux or Apple Silicon macOS. It installs rustup if missing, stable Rust with rustfmt and Clippy, [Ohm](https://github.com/astral-experiments/ohm), and cargo-nextest. If rustup is new, reopen the shell or source `"$HOME/.cargo/env"`.

```sh
make build
make check
make fmt
make lint
make test
make verify
```

Local targets use `cargo +ohm`. Use official stable Rust for release builds. CI runs formatting, all-target checks, Clippy with warnings denied, nextest and a release build on Linux and macOS. Integration tests use temporary repositories and restrict clone transport to local files.

With ghq on PATH, `make compare` checks both tools against the same temporary repositories. To include timings, run `BENCH=1 make compare` with Python 3 installed. Linux CI compares release binaries and reports median list times. Timings are informational.

## Releasing

See [RELEASING.md](RELEASING.md) for publishing a GitHub release and updating the Homebrew tap.

## Performance measurements

For an end-to-end comparison, pass one or more release binaries to the benchmark.
Use the same compiler and build settings for each revision.

```sh
cargo +stable build --release --locked
python3 scripts/bench.py /path/to/previous/rhq target/release/rhq
```

The script checks output on every run, warms each command once, rotates binary order
and reports the median of 15 runs in milliseconds. Measurements include process
startup and reading stdout. It generates temporary trees with 10 to 5,000 Git
markers. The default-root cases include the Git configuration lookup. The other
cases set `RHQ_ROOT` explicitly. Clone measurements use a local Git repository
with one empty commit and no network access.

A manual CI run also prints this table on Linux and macOS. Absolute times vary by
machine. For repeated use, setting `RHQ_ROOT` skips the Git configuration subprocess.
Only set it if you intend to use the same root across working directories.
