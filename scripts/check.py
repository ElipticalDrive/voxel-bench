#!/usr/bin/env python3
"""Quiet verification: prints only problems and one-line totals; full logs in target/logs/.
A test binary far over its usual time gets a SLOW line (the history: scripts/checktimes.py).

  scripts/check.py [spec|build|clippy|test [FILE...]|release|windows|all]...
  scripts/check.py one NAME

Default: spec build clippy test. `spec`: the lint of the architecture's symbolic form
(`scripts/spec.py`). `build`: the workspace and its tests in the `verify` profile
(optimised, debug assertions and overflow checks on), warnings count as failures. `clippy`:
clippy over the workspace, every warning a failure. `test`: the workspace's tests in the
`verify` profile, the binding tests among them; `test FILE...` only those test files (e.g.
`test edits spine` for `crates/*/tests/{edits,spine}.rs`), for a step's own tests; a name may
carry its directory and `.rs` (dropped), one matching no test file of the workspace is an
error before anything is built, and a run of names in which no test ran fails. `release`:
the release build. `windows`: zero-warning cross-checks for both Windows targets (installed by
`rust-toolchain.toml`). `all`: everything. `one NAME`: component NAME alone, as the whole run
checks every component (its known answers, its check against its reference, its scores
printed and guarded against its record: references.rs `the_component_mr_check_one_names`)."""
import collections
import concurrent.futures
import os
import pathlib
import re
import subprocess
import sys
import time

import checktimes

ROOT = pathlib.Path(__file__).resolve().parents[1]
if {"-h", "--help"} & set(sys.argv[1:]):
    sys.exit(print(__doc__))
logs = ROOT / "target" / "logs"
logs.mkdir(parents=True, exist_ok=True)
what = sys.argv[1:] or ["spec", "build", "clippy", "test"]
if what[0] == "one" and len(what) != 2:
    sys.exit("one: name one component")
if "all" in what:
    what = ["spec", "build", "clippy", "test", "release", "windows"]
STEPS = {"spec", "build", "clippy", "test", "release", "windows"}
# Test files named after `test`: run only those.
files = []
for i, w in enumerate(what):
    if w not in STEPS and i and (what[i - 1] == "test" or what[i - 1] in files):
        files.append(w)
what = [w for w in what if w not in files]
files = [os.path.basename(f).removesuffix(".rs") for f in files]
known = {f.stem for f in [*ROOT.glob("crates/*/tests/*.rs"), *ROOT.glob("tests/*.rs")]}
if missing := [f for f in files if f not in known]:
    sys.exit(f"no such test file: {' '.join(missing)}")


START = time.monotonic()


def took():
    """The seconds since the last totals line (the step just done), for the line."""
    global START
    now = time.monotonic()
    s, START = now - START, now
    return f"{s:.0f} s"


def cargo(args, log, env=None):
    with open(log, "w") as f:
        s = subprocess.run(["cargo", *args], cwd=ROOT, stdout=f, stderr=subprocess.STDOUT,
                           env={**os.environ, **(env or {})}).returncode
    return s, log.read_text(errors="replace")


# Test binaries run at once (up to JOBS cargo processes, the longest first): each is its own
# process with its own temporary files, and what they share (the GPU, the cores) they already
# share between the threads of one binary. Run one after the other they took 300 s, 112 s of
# them `spine` and 54 s `asynchronous`.
JOBS = max(2, min(6, (os.cpu_count() or 4) // 4))
LONGEST = ("spine", "asynchronous")


# A test opening a device anew more often than this (none of its programs or `mr_core::Keep`s
# holding it between its programs, each opening ~0.2 s when alone) is a problem: it should
# hold a keep. The core writes each opening where `MR_OPENS` says, with the opening thread's
# name (the test's) and id; counted per thread.
OPENS = 8


def opened(path, binary):
    """The lines of `test result` failures for the tests of `path`'s openings over `OPENS`."""
    lines = path.read_text().splitlines() if path.exists() else []
    # Worker processes append to one file at once: a line they interleaved is not counted.
    fields = (l.split("\t") for l in lines)
    counts = collections.Counter(tuple(f[:2]) for f in fields if len(f) == 3)
    return "".join(f"devices opened anew: {binary}: {t or '(unnamed thread)'}: {n} times (hold a mr_core::Keep)\n"
                   for (t, _), n in sorted(counts.items()) if n > OPENS)


# `builds` empties and counts the shared cache of compiled builds (`target/verify/mr-builds`)
# that every other test binary fills, so it runs alone, after them.
ALONE = "builds"


# The binaries that use every core for minutes. A run holding one of them (or the whole run)
# takes one of `SLOTS` places shared by every checkout of this user, so several checkouts
# (workers in worktrees) checking at once queue instead of each running at a fraction of the
# machine; MR_CHECK_SLOTS sets the number (0: no queue). Their threads already share the
# machine's cores as tokens (mr_core::cores), so the queue no longer bounds the threads; it lets
# one checkout's run finish first: two full runs at once took 487 and 474 s without it, 209 s and
# 441 s (210 s of it waiting) with one place.
HEAVY = {"references", "cases", "spine"}
SLOTS = int(os.environ.get("MR_CHECK_SLOTS", "1"))
_slot = None


def slot():
    """Waits for a free place among `SLOTS` (kept until this process ends) and says how long."""
    global _slot
    if SLOTS <= 0 or _slot is not None:
        return
    import fcntl
    at = pathlib.Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp") / "mr-check-slots"
    at.mkdir(exist_ok=True)
    began = time.monotonic()
    while True:
        for k in range(SLOTS):
            f = open(at / f"{k}.lock", "w")
            try:
                fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError:
                f.close()
                continue
            _slot = f
            waited = time.monotonic() - began
            if waited >= 5:
                print(f"waited {waited:.0f} s for one of {SLOTS} places among the checks running", flush=True)
            return
        time.sleep(2)


def run_tests(files):
    """Runs the test binaries (every `tests/*.rs` of the workspace, or just `files`) and, for
    all, the libraries' and documentation's tests, concurrently; returns (status, logs). Each is
    `--workspace --test NAME` as the whole run is, so every one uses the same feature set and
    the dylibs stay as built."""
    flags = ["--workspace", "--profile", "verify"]
    s, t = cargo(["test", "-q", *flags, "--no-run"], logs / "test-build.log")
    if s != 0:
        return s, t
    names = {f.stem for f in [*ROOT.glob("crates/*/tests/*.rs"), *ROOT.glob("tests/*.rs")]}
    if not files or HEAVY & set(files):
        slot()
    jobs = [(LONGEST.index(n) if n in LONGEST else len(LONGEST), ["--test", n])
            for n in sorted(names) if (not files or n in files) and n != ALONE]
    if not files:
        jobs += [(9, ["--lib", "--bins"]), (9, ["--doc"])]
    jobs.sort(key=lambda j: j[0])
    def one(job):
        name = re.sub(r"[^\w]+", "-", " ".join(job[1])).strip("-")
        opens = logs / f"opens-{name}.txt"
        opens.unlink(missing_ok=True)
        began = time.monotonic()
        s, t = cargo(["test", "-q", "--no-fail-fast", *flags, *job[1]], logs / f"test-{name}.log",
                     {"MR_OPENS": str(opens)})
        # A binary far over its usual time is said (scripts/checktimes.py keeps the history).
        if line := checktimes.note(job[1][-1].lstrip("-"), time.monotonic() - began, s == 0, t):
            t += f"\nslow: {line}\n"
        if s != 0 and not re.search(r"test result: FAILED", t):
            # The binary died (a signal, a build error; perhaps at exit, its tests passed): count it
            # as one failure. Cargo says the signal.
            sig = ", ".join(sorted(set(re.findall(r"signal: \d+(?:, SIG\w+)?", t))))
            t += f"\ntest result: FAILED. 0 passed; 1 failed; 0 ignored ({' '.join(job[1])} died{f': {sig}' if sig else ''})\n"
        if many := opened(opens, job[1][-1]):
            s, t = s or 1, t + many
        return s, t

    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        done = list(pool.map(one, jobs))
    if ALONE in names and (not files or ALONE in files):
        done.append(one((0, ["--test", ALONE])))
    text = "\n".join(d[1] for d in done)
    (logs / "test.log").write_text(text)
    # The plain dylib must be the one left in `target/verify`: the tests' build, with the
    # `planted` feature, replaced it, and the binary would not start.
    cargo(["build", "-q", "--workspace", "--profile", "verify"], logs / "test-rebuild.log")
    return max((d[0] for d in done), default=0), text


def tests(name, s, t):
    """Prints a test run's totals and failures; True if it failed."""
    p = f = i = 0
    for m in re.finditer(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", t):
        p += int(m[1]); f += int(m[2]); i += int(m[3])
    none = bool(files) and p + f == 0
    s = s or int(none)
    print(f"{name}: {'ok' if s == 0 else 'FAILED'} passed={p} failed={f} ignored={i} ({took()})")
    if none:
        print(" no test ran")
    # A failure's captured output up to the next failure or the list of failures: its first
    # lines and, where it is longer, the panic's (a blank line inside it ends nothing).
    for m in re.finditer(r"^---- (\S+) .*?\n(.*?)(?=\n\n---- |\n\nfailures:|\Z)", t, re.M | re.S):
        lines = [l for l in m[2].splitlines() if l.strip()]
        at = next((k for k, l in enumerate(lines) if "panicked at" in l), len(lines))
        shown = lines[:8] if at < 8 else lines[:3] + ["..."] + lines[at:at + 6]
        print(" FAIL", m[1]); print("  " + "\n  ".join(l[:600] for l in shown))
    for m in re.finditer(r"^devices opened anew: (.*)$", t, re.M):
        print(" OPENS", m[1])
    for m in re.finditer(r"^slow: (.*)$", t, re.M):
        print(" SLOW", m[1])
    for m in re.finditer(r"^test result: FAILED\. 0 passed; 1 failed; 0 ignored \((.*) died(?:: (.*))?\)$", t, re.M):
        print(" DIED", m[1], *([f"({m[2]})"] if m[2] else []))
    if s != 0 and p + f == 0:
        print(t[-3000:])
    return s != 0


def compiled(name, s, t):
    """Prints a build's totals and problems; True if it failed or warned."""
    warn = re.findall(r"^\S+:\d+:\d+: warning.*$", t, re.M)
    err = re.findall(r"^\S+:\d+:\d+: error.*$|^error.*$", t, re.M)
    print(f"{name}: {'ok' if s == 0 else 'FAILED'} warnings={len(warn)} errors={len(err)} ({took()})")
    for l in sorted(set(warn + err))[:40]:
        print(l)
    return s != 0 or bool(warn)


rc = 0
if what[0] == "one":
    flags = ["--workspace", "--profile", "verify"]
    s, t = cargo(["test", "-q", *flags, "--test", "references", "--", "--ignored", "--exact",
                  "the_component_mr_check_one_names", "--nocapture"], logs / "test-one.log",
                 {"MR_CHECK_ONE": what[1]})
    # What the test printed (its scores and verdicts), then the totals and any failure.
    printed = re.search(r"^running 1 test\n(.*?)^test result", t, re.M | re.S)
    print(re.sub(r"\n?[.F]$", "", printed[1].rstrip()) if printed else t[-3000:])
    rc = tests(f"one {what[1]}", s, t)
    # As after a test run: the plain dylib left in `target/verify`.
    cargo(["build", "-q", *flags], logs / "test-rebuild.log")
    sys.exit(int(rc))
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
        s, t = run_tests(files)
        rc |= tests("tests" + (f" {' '.join(files)}" if files else ""), s, t)
    elif w == "windows":
        for target in ("x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc"):
            s, t = cargo(["check", "--workspace", "--all-targets", "--message-format=short", "--target", target], logs / f"check-{target}.log")
            rc |= compiled(f"check {target}", s, t)
    else:
        print(f"unknown: {w}")
        rc = 2
sys.exit(rc)
