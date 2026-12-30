#!/bin/sh
# Compare local binaries on the same disposable, network-free Git fixture.
set -eu

export RHQ_BIN="${RHQ_BIN:-rhq}" GHQ_BIN="${GHQ_BIN:-ghq}"
command -v "$RHQ_BIN" >/dev/null || { echo "Cannot find $RHQ_BIN" >&2; exit 1; }
command -v "$GHQ_BIN" >/dev/null || { echo "Cannot find $GHQ_BIN" >&2; exit 1; }

tmp=$(mktemp -d "${TMPDIR:-/tmp}/rhq-compare.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
tmp=$(CDPATH='' cd -P "$tmp" && pwd -P)
export RHQ_ROOT="$tmp/repos" GHQ_ROOT="$tmp/repos"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

for path in github.com/org/tool github.com/org/toolkit gitlab.com/group/sub/project; do
    git init -q "$RHQ_ROOT/$path"
done

compare() {
    "$GHQ_BIN" "$@" > "$tmp/ghq"
    "$RHQ_BIN" "$@" > "$tmp/rhq"
    diff -u "$tmp/ghq" "$tmp/rhq"
    echo "Matched $*"
}

compare root
compare list
compare list -p
compare list tool
compare list -p project
compare list missing
compare list -e org/tool
compare list --unique
compare root --all

if [ "${BENCH:-0}" = 1 ]; then
    export RHQ_ROOT="$tmp/bench" GHQ_ROOT="$tmp/bench"
    python3 - <<'PY'
import os
import subprocess
from pathlib import Path
from statistics import median
from time import perf_counter

root = Path(os.environ["RHQ_ROOT"])
for i in range(300):
    (root / "github.com" / f"org{i % 10}" / f"repo{i}" / ".git").mkdir(parents=True)

commands = {name: [os.environ[name.upper() + "_BIN"], "list"] for name in ("ghq", "rhq")}
reference, actual = map(subprocess.check_output, commands.values())
if reference != actual or len(reference.splitlines()) != 300:
    raise SystemExit("Benchmark fixture mismatch")

samples = {name: [] for name in commands}
for _ in range(15):
    for name, command in commands.items():
        start = perf_counter()
        subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
        samples[name].append((perf_counter() - start) * 1000)
for name, times in samples.items():
    print(f"{name} list (300 repositories, 15 runs): median {median(times):.2f} ms")
PY
fi
