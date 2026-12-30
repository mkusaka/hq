#!/bin/sh
# Install local development tools without overriding an existing default toolchain.
set -eu

export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/rhq-setup.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM

install_script() {
    url=$1
    shift
    curl --proto '=https' --tlsv1.2 -fsSL "$url" -o "$tmp/install.sh"
    sh "$tmp/install.sh" "$@"
}

if ! command -v rustup >/dev/null; then
    install_script https://sh.rustup.rs -y --profile minimal --default-toolchain stable
fi

if ! rustup which --toolchain stable cargo >/dev/null 2>&1; then
    rustup toolchain install stable --profile minimal
fi
rustup component add --toolchain stable rustfmt clippy

if ! rustup which --toolchain ohm cargo >/dev/null 2>&1; then
    install_script https://labs.astral.sh/ohm/install.sh
fi
if ! command -v cargo-nextest >/dev/null; then
    cargo +stable install cargo-nextest --locked
fi

cargo +stable --version
cargo +ohm --version
cargo +ohm nextest --version
