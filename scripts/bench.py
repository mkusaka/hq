"""Compare release binaries on identical local inputs without network access."""

import os
import shutil
import subprocess
import sys
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns


def main(work, binaries):
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(
        HOME=str(work),
        GIT_CONFIG_NOSYSTEM="1",
        GIT_CONFIG_GLOBAL=str(work / "config"),
        GIT_ALLOW_PROTOCOL="file",
        GIT_CEILING_DIRECTORIES=str(work.parent),
    )
    env.pop("GHQ_ROOT", None)
    env.pop("RHQ_ROOT", None)

    def run(cmd):
        return subprocess.check_output(cmd, cwd=work, env=env, stderr=subprocess.PIPE)

    def bench(label, args, expected, runs=15, reset=None):
        commands = [[binary, *args] for binary in binaries]
        samples = [[] for _ in commands]
        for n in range(-1, runs):
            for j in range(len(commands)):
                i = (j + n) % len(commands)
                if reset:
                    reset()
                start = perf_counter_ns()
                output = run(commands[i])
                elapsed = perf_counter_ns() - start
                if output != expected:
                    raise SystemExit(f"Output mismatch: {label} {commands[i]}")
                if n >= 0:
                    samples[i].append(elapsed / 1e6)
        print(f"{label:24}", *(f"{median(s):9.3f}" for s in samples), flush=True)

    print("Median ms, including process startup and captured output")
    print("Binary order:", *binaries)
    print("Binary bytes:", *(Path(b).stat().st_size for b in binaries))
    root = work / "ghq"
    line = f"{root}\n".encode()
    bench("root (default)", ["root"], line)
    env["RHQ_ROOT"] = str(root)
    bench("root (env)", ["root"], line)
    names = []
    for size in (10, 100, 300, 1000, 5000):
        for i in range(len(names), size):
            name = f"github.com/org{i % 10}/repo{i}"
            (root / name / ".git").mkdir(parents=True)
            names.append(name)
        names.sort()
        for args in ([], ["-p"], ["repo29"]):
            paths = [n for n in names if not args or args == ["-p"] or args[0] in n]
            if args == ["-p"]:
                paths = [str(root / n) for n in paths]
            expected = "".join(p + "\n" for p in paths).encode()
            bench(f"{size} list {' '.join(args)}", ["list", *args], expected)
            if size == 300 and not args:
                del env["RHQ_ROOT"]
                bench("300 list (default)", ["list"], expected)
                env["RHQ_ROOT"] = str(root)

    origin = work / "origin"
    run(["git", "init", "-q", str(origin)])
    run(["git", "-C", str(origin), "-c", "user.name=Bench", "-c",
         "user.email=bench@example.org", "commit", "--allow-empty", "-qm", "init"])
    run(["git", "config", "--global", f"url.{origin}.insteadOf", "https://github.com/a/b"])
    dest = root / "github.com/a/b"

    def reset():
        if dest.exists():
            shutil.rmtree(dest)

    bench("get (local clone)", ["get", "a/b"], b"", reset=reset)
    bench("get (existing)", ["get", "a/b"], b"")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit("Usage: python3 scripts/bench.py BINARY [BINARY ...]")
    with TemporaryDirectory() as directory:
        main(Path(directory).resolve(), [str(Path(b).resolve()) for b in sys.argv[1:]])
