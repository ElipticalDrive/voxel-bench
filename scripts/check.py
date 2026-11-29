#!/usr/bin/env python3
"""Quiet verification: prints only problems and one-line totals; full logs in target/logs/.

  scripts/check.py [build|clippy|test|windows|all]...

Default: build clippy test. `build`: dev and release builds of the workspace, warnings count as
failures. `clippy`: clippy over the workspace, every warning a failure. `test`: the workspace's
tests, the binding tests among them. `windows`: zero-warning cross-checks for both Windows
targets (installed by `rust-toolchain.toml`). `all`: everything."""
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
if {"-h", "--help"} & set(sys.argv[1:]):
    sys.exit(print(__doc__))
logs = ROOT / "target" / "logs"
logs.mkdir(parents=True, exist_ok=True)
what = sys.argv[1:] or ["build", "clippy", "test"]
if "all" in what:
    what = ["build", "clippy", "test", "windows"]


def cargo(args, log):
    with open(log, "w") as f:
        s = subprocess.run(["cargo", *args], cwd=ROOT, stdout=f, stderr=subprocess.STDOUT).returncode
    return s, log.read_text(errors="replace")


def tests(name, s, t):
    """Prints a test run's totals and failures; True if it failed."""
    p = f = i = 0
    for m in re.finditer(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", t):
        p += int(m[1]); f += int(m[2]); i += int(m[3])
    print(f"{name}: {'ok' if s == 0 else 'FAILED'} passed={p} failed={f} ignored={i}")
    for m in re.finditer(r"^---- (\S+) .*?\n(.*?)(?=\n\n)", t, re.M | re.S):
        print(" FAIL", m[1]); print("  " + "\n  ".join(m[2].splitlines()[:8]))
    if s != 0 and p + f == 0:
        print(t[-3000:])
    return s != 0


def compiled(name, s, t):
    """Prints a build's totals and problems; True if it failed or warned."""
    warn = re.findall(r"^\S+:\d+:\d+: warning.*$", t, re.M)
    err = re.findall(r"^\S+:\d+:\d+: error.*$|^error.*$", t, re.M)
    print(f"{name}: {'ok' if s == 0 else 'FAILED'} warnings={len(warn)} errors={len(err)}")
    for l in sorted(set(warn + err))[:40]:
        print(l)
    return s != 0 or bool(warn)


rc = 0
for w in what:
    if w == "build":
        for prof, extra in (("dev", ["--all-targets"]), ("release", [])):
            s, t = cargo(["build", "--workspace", *extra, "--message-format=short", *(["--release"] if prof == "release" else [])], logs / f"build-{prof}.log")
            rc |= compiled(f"build {prof}", s, t)
    elif w == "clippy":
        s, t = cargo(["clippy", "--workspace", "--all-targets", "--message-format=short", "--", "-D", "warnings"], logs / "clippy.log")
        rc |= compiled("clippy", s, t)
    elif w == "test":
        s, t = cargo(["test", "-q", "--workspace"], logs / "test.log")
        rc |= tests("tests", s, t)
    elif w == "windows":
        for target in ("x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc"):
            s, t = cargo(["check", "--workspace", "--all-targets", "--message-format=short", "--target", target], logs / f"check-{target}.log")
            rc |= compiled(f"check {target}", s, t)
    else:
        print(f"unknown: {w}")
        rc = 2
sys.exit(rc)
