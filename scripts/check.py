#!/usr/bin/env python3
"""Quiet verification: prints only problems and one-line totals; full logs in target/logs/.

  scripts/check.py [spec|build|clippy|test [FILE...]|release|windows|all]...

Default: spec build clippy test. `spec`: the lint of the architecture's symbolic form
(`scripts/spec.py`). `build`: the workspace and its tests in the `verify` profile
(optimised, debug assertions and overflow checks on), warnings count as failures. `clippy`:
clippy over the workspace, every warning a failure. `test`: the workspace's tests in the
`verify` profile, the binding tests among them; `test FILE...` only those test files (e.g.
`test edits spine` for `crates/*/tests/{edits,spine}.rs`), for a step's own tests. `release`:
the release build. `windows`: zero-warning cross-checks for both Windows targets (installed by
`rust-toolchain.toml`). `all`: everything."""
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
if {"-h", "--help"} & set(sys.argv[1:]):
    sys.exit(print(__doc__))
logs = ROOT / "target" / "logs"
logs.mkdir(parents=True, exist_ok=True)
what = sys.argv[1:] or ["spec", "build", "clippy", "test"]
if "all" in what:
    what = ["spec", "build", "clippy", "test", "release", "windows"]
STEPS = {"spec", "build", "clippy", "test", "release", "windows"}
# Test files named after `test`: run only those.
files = []
for i, w in enumerate(what):
    if w not in STEPS and i and (what[i - 1] == "test" or what[i - 1] in files):
        files.append(w)
what = [w for w in what if w not in files]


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
    if w == "spec":
        r = subprocess.run([sys.executable, str(ROOT / "scripts/spec.py")], cwd=ROOT)
        rc |= r.returncode != 0
    elif w == "build":
        s, t = cargo(["build", "--workspace", "--all-targets", "--profile", "verify", "--message-format=short"], logs / "build-verify.log")
        rc |= compiled("build verify", s, t)
    elif w == "release":
        s, t = cargo(["build", "--workspace", "--release", "--message-format=short"], logs / "build-release.log")
        rc |= compiled("build release", s, t)
    elif w == "clippy":
        s, t = cargo(["clippy", "--workspace", "--all-targets", "--message-format=short", "--", "-D", "warnings"], logs / "clippy.log")
        rc |= compiled("clippy", s, t)
    elif w == "test":
        only = [a for f in files for a in ("--test", f)]
        s, t = cargo(["test", "-q", "--workspace", "--profile", "verify", *only], logs / "test.log")
        rc |= tests("tests" + (f" {' '.join(files)}" if files else ""), s, t)
    elif w == "windows":
        for target in ("x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc"):
            s, t = cargo(["check", "--workspace", "--all-targets", "--message-format=short", "--target", target], logs / f"check-{target}.log")
            rc |= compiled(f"check {target}", s, t)
    else:
        print(f"unknown: {w}")
        rc = 2
sys.exit(rc)
