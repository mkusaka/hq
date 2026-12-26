#!/bin/sh
# Compare local binaries on the same disposable, network-free Git fixture.
set -eu

export HQ_BIN="${HQ_BIN:-hq}" GHQ_BIN="${GHQ_BIN:-ghq}"
command -v "$HQ_BIN" >/dev/null || { echo "Cannot find $HQ_BIN" >&2; exit 1; }
command -v "$GHQ_BIN" >/dev/null || { echo "Cannot find $GHQ_BIN" >&2; exit 1; }

tmp=$(mktemp -d "${TMPDIR:-/tmp}/hq-compare.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
tmp=$(CDPATH= cd -P "$tmp" && pwd -P)
export HQ_ROOT="$tmp/repos" GHQ_ROOT="$tmp/repos"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

for path in github.com/org/tool github.com/org/toolkit gitlab.com/group/sub/project; do
    git init -q "$HQ_ROOT/$path"
done

compare() {
    "$GHQ_BIN" "$@" > "$tmp/ghq"
    "$HQ_BIN" "$@" > "$tmp/hq"
    diff -u "$tmp/ghq" "$tmp/hq"
    echo "Matched $*"
}

compare root
compare list
compare list -p
compare list tool
compare list -p project
compare list missing

if [ "${BENCH:-0}" = 1 ]; then
    hyperfine --warmup 3 '"$GHQ_BIN" list' '"$HQ_BIN" list'
fi
