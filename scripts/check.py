#!/usr/bin/env python3
"""Quiet verification: prints only problems and one-line totals; full logs in target/logs/.
A test module far over its usual time gets a SLOW line (the history: scripts/checktimes.py).
A test process using no CPU time for MR_CHECK_HANG s (180) and not waiting for a core token is
named, its stack shown and stopped (`hang --self-check` plants five).
A score worse than its record fails nothing: every run judging scores says each, whole, under a
heading of its own, though the tests passed.
Before each step (and each stage of `component`) whose usual time passes 30 s, one line says its
expected time (the median of its last passing runs); before one not run yet, that no estimate
exists yet.

  scripts/check.py [spec|build|clippy|test [FILE...]|release|windows|all]...
  (a FILE named `units`: every library's and binary's own unit tests and the documentation
  examples of the libraries that are only dylibs, which no tests/ file runs)
  scripts/check.py one NAME...
  scripts/check.py component NAME [--no-record]
  scripts/check.py changed [BASE] [--no-record] [--else ARG...] | changed --self-check
  scripts/check.py records [--self-check]
  scripts/check.py counts [DIR...]
  scripts/check.py hang --self-check

Default: spec build clippy test. `spec`: the lint of the architecture's symbolic form
(`scripts/spec.py`). `build`: the workspace and its tests in the `verify` profile
(optimised, debug assertions and overflow checks on), warnings count as failures. `clippy`:
clippy over the workspace, every warning a failure. Clippy brings the cross-check of one Windows
target with it (code gated by platform is otherwise seen by CI alone), begun beside clippy where
memory allows. `test`: the workspace's tests in the
`verify` profile, the binding tests among them, each test file (a module of its crate's one test
target) in processes of its own; `test FILE...` only those test files (e.g.
`test edits spine` for `crates/*/tests/{edits,spine}.rs`), for a step's own tests; a name may
carry its directory and `.rs` (dropped), one matching no test file of the workspace is an
error before anything is built, and a run of names in which no test ran fails. `release`:
the release build. `windows`: zero-warning cross-checks for both Windows targets (installed by
`rust-toolchain.toml`) when named (or by `all`). `all`: everything. `one NAME...`: the
components named alone, side by side, as the whole run checks every component (its known answers, its check against its reference, its scores
printed and guarded against its record: references.rs `the_components_mr_check_one_names`; a
probe, having no reference of its type, through the first technique whose output it probes,
said so).
`component NAME`: everything a new component meets, cheapest first, stopping at the first
failure (the message leads with the component and the stage), the seconds of each stage
said: (0) clippy over the workspace, failing on a lint in the component's directory (its unit
tests included; a lint elsewhere is said, not failed); (a) its own unit tests
(`components::NAME::` of the library's tests); (b) the binding
and metadata rules asked of its directory alone (tests/component.rs: the naming rule, the
library's refusals, undeclared state reads); (c) its WGSL linted (directive lines, builtin
names at module scope, WGSL's grammar); (d) `one NAME`; (f) it stands in the place of its
type's context in the shipped structures or, where that cannot show it, of the smallest other that
can, at every placement its code offers (swaps.rs for the one name); (g) sampled structures grown
from it (sampled.rs for the one name, a few). The scores (d) made are its record, written by (d)
once all of it passed (`--no-record`: not; a worse one too, the record's diff showing it), each key below 100 %
of a component whose declaration states no loss (`Component::loss`; the test says
`unstated loss:`) printed loudly, last. Nothing is built after the tests' own build: that is what
`target/verify` holds then.
`records`: the scan of the score records against what the checks give now, by the binary built
with the feature `planted` as the tests build the library, every component checked: each component whose record lacks keys its checks
give now (`no record yet`), and each failure of the guard (failed, gone, comparing less than
recorded), per component; it fails on any (record anew: `component NAME`; a gone key or one
comparing less: `multirenderer scores record NAME`). Worse scores are said and fail nothing.
`--self-check`: its reading of the
binary's lines, on made lines, alone.
`changed`: the gate chosen from the paths changed since BASE (default: the merge base with
origin/main; `git diff --name-only BASE` and the untracked files), one line saying which and
why: `component NAME` for each component when every path is a component's own and each is
named nowhere outside its own paths (the rule: scripts/changed.py), else the fallback, the
arguments after `--else` (default: `clippy test units binding`, the test files the change
touches, and `references` where it touches code every score hangs on), and beside it `component
NAME` for each component touched or added, whatever else changed; when every path is
components' own but some are named elsewhere, the fallback also runs the test files naming
them. A component so gated that has no record fails, told the command that makes it. Those a changed component judges (their recorded scores are
against it) and that are not gated themselves are scored against their records in one run of
the test of `one`, nothing recorded: one comparing less than recorded fails, as does one not scored, by
name; not run where `references` is among the fallback's tests, which scores every one. `--self-check`: the choice over made path lists, alone.
`MR_CHECK_PROGRESS=1` (CI sets it): each cargo run is said as it starts and as it ends, with its
seconds, its peak resident memory and the memory then available, so a run killed from outside
names where it was. `MR_CHECK_SHARD=N` (CI sets it): each test module run as processes of at
most N tests each. `MR_CHECK_PART=I/N` (CI sets it): every N-th of the test processes, from the
I-th, so N machines hold the whole run between them. `counts [DIR...]` (CI's last job, over the
shares' uploaded logs; locally over target/logs): the counts divided tests report
(`mr_core::check::whole_count`; every name found in any share's file) summed over the N shares'
files `counts-I-of-N.txt` found under the directories; it fails naming a count that sums to zero, a share without its file
or without a count another share has (a killed or red share), and a directory with no counts at all."""
import collections
import concurrent.futures
import contextlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import threading
import time

import checktimes

# Each line as it is printed: through a pipe (CI's log) the totals otherwise wait in the buffer
# until the end, and a killed run shows none of them.
sys.stdout.reconfigure(line_buffering=True)

ROOT = pathlib.Path(__file__).resolve().parents[1]
if {"-h", "--help"} & set(sys.argv[1:]):
    sys.exit(print(__doc__))
logs = ROOT / "target" / "logs"
logs.mkdir(parents=True, exist_ok=True)
what = sys.argv[1:] or ["spec", "build", "clippy", "test"]
changed_args = []
if what[0] == "changed":
    what, changed_args = ["changed"], what[1:]
if what[0] == "one" and len(what) < 2:
    sys.exit("one: name a component")
if what[0] == "records" and what[1:] not in ([], ["--self-check"]):
    sys.exit("records: no argument but perhaps --self-check")
if what[0] == "component" and len(what) not in (2, 3) or what[0] == "component" and what[2:] not in ([], ["--no-record"]):
    sys.exit("component: name one component (and perhaps --no-record)")
if "all" in what:
    what = ["spec", "build", "clippy", "test", "release", "windows"]
STEPS = {"spec", "build", "clippy", "test", "release", "windows"}
# Clippy brings a Windows cross-check with it: code gated by platform is otherwise seen by CI
# alone. Brought so, it checks one target (the code gated by `windows` is the same for both, and
# the second costs as much again: 15 s of CPU after a one-line change in a component); `windows`
# named, or `all`, checks both.
TARGETS = ("x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc")
if "windows" not in what:
    TARGETS = TARGETS[:1]
if "clippy" in what and "windows" not in what:
    what.insert(what.index("clippy") + 1, "windows")
# Test files named after `test`: run only those.
files = []
for i, w in enumerate(what):
    if w not in STEPS and i and (what[i - 1] == "test" or what[i - 1] in files):
        files.append(w)
what = [w for w in what if w not in files]
files = [os.path.basename(f).removesuffix(".rs") for f in files]


def test_targets():
    """Each test file's module and the test targets holding one of its name (two crates may
    each have a `boundary.rs`), as {module: [target]}: a crate whose manifest says `autotests = false` has its `[[test]]` targets, every other file of its
    `tests/` a module of its one target (its root's guard test holds that each is listed), the
    root itself standing for the tests at its top; elsewhere each file is a target of its own."""
    import tomllib
    out = collections.defaultdict(list)
    for manifest in [ROOT / "Cargo.toml", *sorted(ROOT.glob("crates/*/Cargo.toml"))]:
        package = tomllib.loads(manifest.read_text())
        files = sorted((manifest.parent / "tests").glob("*.rs"))
        if package["package"].get("autotests", True):
            for f in files:
                out[f.stem].append(f.stem)
            continue
        roots = {pathlib.Path(t.get("path", f"tests/{t['name']}.rs")).stem: t["name"] for t in package.get("test", [])}
        if len(roots) != 1:
            sys.exit(f"{manifest}: autotests off, but not one [[test]] target: {sorted(roots)}")
        (target,) = roots.values()
        for f in files:
            out[f.stem].append(target)
    return dict(out)


TARGETS_OF = test_targets()


def exact(module, *names):
    """The arguments of cargo test running the tests `names` of `module` alone."""
    (target,) = TARGETS_OF[module]
    return ["--test", target, "--", "--exact", *(n if module == target else f"{module}::{n}" for n in names)]


known = set(TARGETS_OF) | {"units"}
if missing := [f for f in files if f not in known]:
    sys.exit(f"no such test file: {' '.join(missing)}")


START = time.monotonic()


def summed(dirs):
    """The problems of the counts under `dirs` (files `counts-I-of-N.txt`, lines `name<TAB>n`),
    one line each, and the sums by name: shares missing, counts missing from a share, counts
    summing to zero."""
    files = {}
    for d in dirs:
        for f in pathlib.Path(d).rglob("counts-*-of-*.txt"):
            m = re.fullmatch(r"counts-(\d+)-of-(\d+)\.txt", f.name)
            files.setdefault(int(m[2]), {}).setdefault(int(m[1]), []).append(f)
    if not files:
        return ["no counts-I-of-N.txt file at all: no share reported (the shares were killed or ran no test)"], {}
    if len(files) > 1:
        return [f"shares of different divisions: {sorted(files)}"], {}
    (n, held), = files.items()
    problems = [f"share {i}/{n}: no counts file (killed, or red before reporting)" for i in range(n) if i not in held]
    reported = {}
    for i, fs in sorted(held.items()):
        got = {}
        for f in fs:
            for line in f.read_text().splitlines():
                name, _, v = line.rpartition("\t")
                got[name] = got.get(name, 0) + int(v)
        reported[i] = got
    # Every name found in any share's file is a count: each share must have written it (a share
    # that ran no item of it writes 0), and it must sum to more than zero.
    sums = {c: sum(got.get(c, 0) for got in reported.values()) for got in reported.values() for c in got}
    if not sums:
        problems.append("no count in any share's file")
    for i, got in reported.items():
        problems += [f"share {i}/{n}: reported no count '{c}'" for c in sums if c not in got]
    problems += [f"count '{c}' is zero over all {n} shares" for c, v in sums.items() if v == 0 and not any(c in p for p in problems)]
    return problems, sums


if what[0] == "counts":
    problems, sums = summed(what[1:] or [logs])
    print("counts: " + "; ".join(f"{c} = {v}" for c, v in sums.items()) if sums else "counts: none")
    for p in problems:
        print(f"!!! {p}")
    sys.exit(1 if problems else 0)


def took():
    """The seconds since the last totals line (the step just done), for the line."""
    global START
    now = time.monotonic()
    s, START = now - START, now
    return f"{s:.0f} s"


# The NVIDIA driver's shader cache for the runs, of their own and larger than the shared one
# (~/.cache/nvidia, 1 GB, kept full by everything else, so the tests' ~1800 pipelines of one
# binary were compiled anew each run): references.rs values_made_for_a_case_meet_it spent 717
# CPU-s, 421 s of them building pipelines, then 377 CPU-s, 14 s building, its cache warm. Kept
# across worktrees; the driver drops the oldest beyond the size. Set by hand, they are kept.
SHADERS = pathlib.Path(os.environ.get("XDG_CACHE_HOME") or pathlib.Path.home() / ".cache")
SHADERS = SHADERS / "mr-shaders"


PROGRESS = os.environ.get("MR_CHECK_PROGRESS") == "1"
BEGAN = time.monotonic()


def memory():
    """The memory available and the total, as `available/total MB` ('' where /proc says none)."""
    try:
        info = dict(line.split(":", 1) for line in open("/proc/meminfo"))
    except OSError:
        return ""
    mb = lambda k: int(info[k].split()[0]) // 1024 if k in info else 0
    return f"{mb('MemAvailable')}/{mb('MemTotal')} MB"


def progress(text):
    """Says `text` with the run's minutes and the memory available, under `MR_CHECK_PROGRESS`."""
    if PROGRESS:
        print(f"[{(time.monotonic() - BEGAN) / 60:5.1f} min, {memory()} free] {text}", flush=True)


@contextlib.contextmanager
def queued():
    """While it waits for a place this checkout holds no part of the machine: a file named by this
    process stands in `MR_QUEUED` (a directory; unset: nothing), so that whoever limits this
    run's time need not count the wait."""
    at = os.environ.get("MR_QUEUED")
    mark = pathlib.Path(at) / str(os.getpid()) if at and pathlib.Path(at).is_dir() else None
    if mark:
        mark.touch()
    try:
        yield
    finally:
        if mark:
            mark.unlink(missing_ok=True)


# Memory that must be available for a build to start beside another (GB): rustc on mr_parts takes
# 1.6 (2026-12-23), a build's rustcs together a few times that, and the one running may not have
# taken its own yet. A checkout of before a hit field was one type takes 10.
BESIDE_GB = 12


def available_gb():
    try:
        kb = re.search(r"MemAvailable:\s+(\d+)", pathlib.Path("/proc/meminfo").read_text())
        return int(kb[1]) / (1 << 20)
    except (OSError, TypeError):
        return 0.0


def builder(args):
    """Holds one of the machine's three places for an optimised build, among all checkouts, while
    `args` is one (until the file returned is closed): the first always, the others only with
    `BESIDE_GB` of memory available, so that the kernel never kills one."""
    if args[0] != "build" and "--no-run" not in args:
        return contextlib.nullcontext()
    import fcntl
    at = pathlib.Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp")
    began = time.monotonic()
    with queued():
        while True:
            for name in ("mr-check-build.lock", "mr-check-build-2.lock", "mr-check-build-3.lock"):
                if name != "mr-check-build.lock" and available_gb() < BESIDE_GB:
                    continue
                f = open(at / name, "w")
                try:
                    fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except OSError:
                    f.close()
                    continue
                if (waited := time.monotonic() - began) >= 5:
                    print(f"waited {waited:.0f} s for another checkout's build", flush=True)
                return f
            time.sleep(1)


# A test binary (with its children) using next to no CPU time (under 0.5 s: threads that only
# poll) for HANG seconds, while none of
# its processes waits for a core token of another checkout (it holds the file `waiting` of the
# core tokens open then) and none is a cargo waiting for another's lock on a target directory
# (two tests that build hosts, after a change of the library), the waits that may last long, is hung: its running tests named,
# its threads' stacks shown as far as our own crates, and it is stopped (cargo counts it failed).
# 180 s: a test using the GPU waits seconds on it, and its driver threads spin meanwhile.
HANG = float(os.environ.get("MR_CHECK_HANG", "180"))


def hang_watch(pid, limit, stop, log=None, poll=5.0):
    """Watches the processes below `pid` until `stop` is set; returns the report if it ended a
    hang (the processes killed), else None."""
    def below():
        kids = collections.defaultdict(list)
        for d in os.listdir("/proc"):
            try:
                st = open(f"/proc/{d}/stat").read()
                kids[int(st[st.rindex(")") + 2:].split()[1])].append((int(d), st))
            except (OSError, ValueError):
                pass
        out, todo = [], [pid]
        while todo:
            for k, st in kids[todo.pop()]:
                out.append((k, sum(map(int, st[st.rindex(")") + 2:].split()[11:15]))))
                todo.append(k)
        return out
    def locked(k):
        try:
            return any(os.readlink(f"/proc/{k}/fd/{d}").endswith("mr-cores/waiting")
                       for d in os.listdir(f"/proc/{k}/fd"))
        except OSError:
            return False
    def queued(k):
        """A cargo blocked on a file lock: the kernel lists who waits for one behind `->`."""
        try:
            return (open(f"/proc/{k}/comm").read().strip() == "cargo"
                    and any(l.split()[1] == "->" and l.split()[5] == str(k) for l in open("/proc/locks")))
        except OSError:
            return False
    ticks = os.sysconf("SC_CLK_TCK") / 2
    last, since = None, time.monotonic()
    while not stop.wait(poll):
        ps = below()
        cpu = dict(ps)
        if (last is None or cpu.keys() != last.keys() or sum(cpu.values()) - sum(last.values()) > ticks
                or any(locked(k) or queued(k) for k in cpu)):
            last, since = cpu, time.monotonic()
        elif ps and time.monotonic() - since >= limit:
            text = log.read_text(errors="replace") if log else ""
            names = re.findall(r"test (\S+) has been running for over", text)
            out = [f"HANG: no CPU time used for {limit:.0f} s and no wait for a core token or cargo's lock; "
                   f"tests still running: {', '.join(names) or 'unknown (none over 60 s said)'}"]
            for k, _ in ps:
                r = (subprocess.run(["eu-stack", "-p", str(k)], capture_output=True, text=True)
                     if shutil.which("eu-stack") else None)
                out += [f"  {k}: {l.strip()}" for l in (r.stdout.splitlines() if r else [])
                        if re.search(r"\bmr_\w+", l)] if r else ["  (no eu-stack: no stacks)"]
            for k, _ in ps:
                with contextlib.suppress(OSError):
                    os.kill(k, 9)
            return "\n".join(out)


def hang_self_check():
    """A planted process blocked on a pipe is stopped, and one blocked on a file lock; one
    spinning, one marking that it waits for a core token, a cargo blocked on a file lock are not."""
    import fcntl
    import tempfile
    here = pathlib.Path(tempfile.mkdtemp()) / "mr-cores"
    here.mkdir()
    code = {"pipe": "import os; os.read(os.pipe()[0], 1)",
            "spin": "while True: pass",
            "token": f"import time; f = open({str(here / 'waiting')!r}, 'w'); time.sleep(60)"}
    held = open(here / "lock", "w")
    fcntl.flock(held, fcntl.LOCK_EX)
    code["lock"] = code["cargo"] = f"import fcntl; fcntl.flock(open({str(here / 'lock')!r}), fcntl.LOCK_EX)"
    (here / "cargo").symlink_to(sys.executable)  # a process is named by the file it was started from
    got = {}
    for k, c in code.items():
        program = here / "cargo" if k == "cargo" else sys.executable
        p = subprocess.Popen(["sh", "-c", f"{program} -c \"$0\"; true", c],
                             start_new_session=True)
        stop = threading.Event()
        t = threading.Timer(4, stop.set)
        t.start()
        got[k] = hang_watch(p.pid, 2, stop, poll=0.5)
        t.cancel()
        with contextlib.suppress(OSError):
            os.killpg(p.pid, 9)
        p.wait()
    ok = got["pipe"] is not None and got["spin"] is None and got["token"] is None
    ok = ok and got["lock"] is not None and got["cargo"] is None
    print(f"hang --self-check: {'ok' if ok else 'FAILED'}")
    if got["pipe"]:
        print(got["pipe"])
    return int(not ok)


if sys.argv[1:] == ["hang", "--self-check"]:
    sys.exit(hang_self_check())


def cargo(args, log, env=None):
    with builder(args):
        return cargo_now(args, log, env)


def cargo_now(args, log, env):
    SHADERS.mkdir(parents=True, exist_ok=True)
    cache = {"__GL_SHADER_DISK_CACHE_PATH": str(SHADERS),
             "__GL_SHADER_DISK_CACHE_SIZE": str(4 << 30),
             # What nodes of a test's program keep on disk is not among the user's.
             "MR_DATA_DIR": str(ROOT / "target" / "kept-data"),
             # glibc keeps one arena per thread and does not give freed memory back; tests
             # spawning hundreds of short-lived threads held 11.5 GB where 4.6 GB was in use.
             # With four, 32 test threads waited for the allocator's lock (2 to 5 times the time).
             "MALLOC_ARENA_MAX": str(min(8, os.cpu_count() or 8))}
    progress(f"start {log.name}")
    began = time.monotonic()
    with open(log, "w") as f:
        p = subprocess.Popen(["cargo", *args], cwd=ROOT, stdout=f, stderr=subprocess.STDOUT,
                             env={**cache, **os.environ, **(env or {})})
        # wait4's peak is the largest of cargo and the processes it waited for (the test binary).
        stop = threading.Event()
        watch = args[0] == "test" and "--no-run" not in args
        hung = []
        if watch:
            t = threading.Thread(target=lambda: hung.append(hang_watch(p.pid, HANG, stop, log)))
            t.start()
        _, w, use = os.wait4(p.pid, 0)
        stop.set()
        if watch:
            t.join()
        p.returncode = s = os.waitstatus_to_exitcode(w)
    if hung and hung[0]:
        print(f"{log.name}: {hung[0]}", flush=True)
        with open(log, "a") as f:
            f.write(f"\n{hung[0]}\n")
    progress(f"end {log.name}: status {s}, {time.monotonic() - began:.0f} s, "
             f"peak {use.ru_maxrss / (1 << 20):.1f} GB")
    text = log.read_text(errors="replace")
    if s != 0 and "(signal: 9, SIGKILL" in text:
        print(f"{log.name}: the compiler was killed (SIGKILL), most likely for lack of memory "
              f"({memory()} free now): nothing is shown about the code, run it again", flush=True)
    return s, text


# Test modules run at once (up to JOBS cargo processes, the longest first; a crate's tests are one
# target, each file of its `tests/` a module, run as processes of its own names): each is its own
# process with its own temporary files, and what they share (the GPU, the cores) they already
# share between the threads of one binary. Run one after the other they took 300 s, 112 s of
# them `spine` and 54 s `asynchronous`.
# Runs of several checkouts at once share the cores as tokens (mr_core::cores) and wait for
# nothing else: two at once (cases, spine, binding, component, swaps) took 61 and 66 s, where one
# place for the runs holding heavy modules made it 42 and 88 s, and a place held only while such
# a module ran 81 and 85 s.
JOBS = max(2, min(6, (os.cpu_count() or 4) // 4))
LONGEST = ("references", "swaps", "fuzz", "sampled", "spine", "cases")


# Where no real GPU holds the devices' memory (CI's lavapipe), a test binary's resident memory
# grows with the tests it has run: references grew ~0.5 GB a minute to 14.6 GB of the runner's
# 16 GB and the runner was ended (on NVIDIA it stays at 0.7 GB). MR_CHECK_SHARD=N runs every
# binary as processes of at most N tests each, so none holds what all its tests left.
SHARD = int(os.environ.get("MR_CHECK_SHARD", "0"))


# Tests that divide themselves over CI's shares (`mr_core::check::my_share`: each runs its
# slice of its items, by MR_CHECK_PART): every share runs each of them, in a process of its own,
# and the dealing of the other test processes leaves them out. Declare a test that divides
# itself here.
DIVIDED = {
    "references::every_technique_scores_against_its_reference",
    "references::values_made_for_a_case_meet_it",
}


def listed(flags, targets):
    """The test names of each module of `targets` (one `--list` per target), as {module: names}:
    a target's names grouped by their first path segment, a name at its root's top under the
    target's name."""
    out = collections.defaultdict(list)
    for target in targets:
        r = subprocess.run(["cargo", "test", "-q", *flags, "--test", target, "--", "--list"],
                           cwd=ROOT, capture_output=True, text=True)
        if r.returncode:
            sys.exit(f"the tests of {target} could not be listed:\n{r.stderr[-3000:]}")
        for l in r.stdout.splitlines():
            if l.endswith(": test"):
                name = l[:-len(": test")]
                head = name.split("::", 1)[0]
                into = out[head if "::" in name and target in TARGETS_OF.get(head, []) else target]
                # Two targets' tests of one name are one name to `--exact`, run in both.
                if name not in into:
                    into.append(name)
    return out


def shards(name, tests):
    """The test-name lists of the processes of module `name` ([None]: one process, all of its
    target; a module of a target of many runs its own names): processes of at most `SHARD`
    tests where it is set, each test of `DIVIDED` one of its own."""
    whole = [m for m, targets in TARGETS_OF.items() if name in targets] == [name]
    if SHARD <= 0 or len(tests) <= SHARD:
        return [None] if whole else [tests]
    divided = [[t] for t in tests if t in DIVIDED]
    tests = [t for t in tests if t not in DIVIDED]
    k = -(-len(tests) // SHARD)
    return [tests[i::k] for i in range(k)] + divided


# One machine of CI cannot run every test inside its time (on lavapipe `references` alone took
# over 75 minutes of a 90 minute job, its longest tests 40 minutes each). MR_CHECK_PART=I/N runs
# every N-th of the test processes, from the I-th: N machines, each with a share, hold the whole.
PART = tuple(map(int, os.environ.get("MR_CHECK_PART", "0/1").split("/")))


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


# Modules that run alone, after the others (and in CI's shares on the first only), each for a
# reason: `builds` empties and counts the shared cache of compiled builds
# (`target/verify/mr-builds`) that every other test binary fills; the editor's `timing` holds
# the tests whose assertion is a bound on wall time, which a neighbour busy beside them
# lengthens, so its tests also run one at a time (ALONE's value: the arguments after `--`).
ALONE = {"builds": [], "timing": ["--test-threads=1"]}


# GPU memory (GB) that must be free for a test process to start: one takes up to 0.7 (2026-12-24),
# and those just started may not have taken theirs. Three checkouts' tests and four workers' filled
# 8 GB, and a device that cannot be opened reads as a fault of the code.
GPU_FREE_GB = 2


def gpu_free_gb():
    """The GPU memory free, by the driver's tool; None where there is none (no NVIDIA GPU)."""
    try:
        out = subprocess.run(["nvidia-smi", "--query-gpu=memory.free", "--format=csv,noheader,nounits"],
                             capture_output=True, text=True, timeout=20).stdout
        return min(int(l) for l in out.split()) / 1024
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return None


def gpu_room(name, longest=600):
    """Returns once the GPU has room for one more test process, among all checkouts, or after
    `longest` seconds (what fills it may be no test of ours). They are let through one at a time,
    each given a moment to take its memory where little is left."""
    if (free := gpu_free_gb()) is None:
        return
    import fcntl
    began = time.monotonic()
    with open(pathlib.Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp") / "mr-check-gpu.lock", "w") as f:
        fcntl.flock(f, fcntl.LOCK_EX)
        while (free := gpu_free_gb()) is not None and free < GPU_FREE_GB and time.monotonic() - began < longest:
            time.sleep(2)
        if free is not None and free < 2 * GPU_FREE_GB:
            time.sleep(3)
    if (waited := time.monotonic() - began) >= 120:
        print(f"{name} waited {waited:.0f} s for room on the GPU", flush=True)


def dylib_examples(flags):
    """Runs the documentation examples of every library that is only a dylib, which `cargo test
    --doc` passes over saying nothing: `rustdoc --test` against the tests' build, each
    dependency by the file cargo says it built. Returns [(status, log)], one per library."""
    s, t = cargo(["test", *flags, "--no-run", "--message-format=json"], logs / "test-artifacts.log")
    if s != 0:
        return [(s, t)]
    built, places, out_dirs = {}, set(), {}
    for l in t.splitlines():
        if l.startswith('{"reason":"build-script-executed"'):
            a = json.loads(l)
            out_dirs[a["package_id"]] = a["out_dir"]
        if l.startswith('{"reason":"compiler-artifact"'):
            a = json.loads(l)
            places |= {str(pathlib.Path(f).parent) for f in a["filenames"]}
            if not a["profile"]["test"] and "custom-build" not in a["target"]["kind"] and "bin" not in a["target"]["kind"]:
                built[a["package_id"]] = (a["target"]["name"].replace("-", "_"), a["filenames"][0])
    say = lambda *a: subprocess.run(a, cwd=ROOT, capture_output=True, text=True, check=True).stdout
    meta = json.loads(say("cargo", "metadata", "--format-version", "1"))
    needs = {n["id"]: [d["pkg"] for d in n["deps"]] for n in meta["resolve"]["nodes"]}
    libs = ROOT / "target" / "verify"
    var = {"win32": "PATH", "darwin": "DYLD_FALLBACK_LIBRARY_PATH"}.get(sys.platform, "LD_LIBRARY_PATH")
    held = [str(libs), str(libs / "deps"), say("rustc", "--print", "target-libdir").strip(), os.environ.get(var, "")]
    env = {**os.environ, var: os.pathsep.join(filter(None, held))}
    def run(p, target):
        name = target["name"].replace("-", "_")
        externs = [a for d in {p["id"], *needs[p["id"]]} if d in built for a in ("--extern", "=".join(built[d]))]
        command = ["rustdoc", "--test", target["src_path"], "--edition", target["edition"], "--crate-name", name,
                   "-C", "prefer-dynamic", *(f"-Ldependency={d}" for d in sorted(places)), *externs]
        log = logs / f"test-examples-{name}.log"
        # What cargo tells the library's own code as it compiles.
        told = {"CARGO_MANIFEST_DIR": str(pathlib.Path(p["manifest_path"]).parent), "OUT_DIR": out_dirs.get(p["id"], "")}
        with open(log, "w") as f:
            try:
                s = subprocess.run(command, cwd=ROOT, env={**env, **told}, stdout=f, stderr=subprocess.STDOUT, timeout=HANG).returncode
            except subprocess.TimeoutExpired:
                s = 1
        t = log.read_text(errors="replace")
        if s != 0 and "test result: FAILED" not in t:
            t += f"\ntest result: FAILED. 0 passed; 1 failed; 0 ignored (the examples of {name} died)\n"
        return s, t
    found = [(p, target) for p in meta["packages"] if p["id"] in meta["workspace_members"]
             for target in p["targets"] if target["crate_types"] == ["dylib"]]
    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        return list(pool.map(lambda f: run(*f), found))


def run_tests(files):
    """Runs the tests' modules (every `tests/*.rs` of the workspace, or just `files`), each in
    processes of its own, and, for all, the libraries' and documentation's tests, concurrently;
    returns (status, logs). Each is `--workspace --test TARGET` as the whole run is, so every one
    uses the same feature set and the dylibs stay as built."""
    flags = ["--workspace", "--profile", "verify"]
    s, t = cargo(["test", "-q", *flags, "--no-run"], logs / "test-build.log")
    if s != 0:
        return s, t
    wanted = [m for m in sorted(TARGETS_OF) if not files or m in files]
    tests = listed(flags, sorted({t for m in wanted for t in TARGETS_OF[m]}))
    # A file named that holds no test (a target's root, a file its root does not list) is said:
    # beside others that run it would pass unseen.
    if empty := [m for m in wanted if files and not tests[m]]:
        return 1, f"test result: FAILED. 0 passed; {len(empty)} failed; 0 ignored (no test of its own in: {' '.join(empty)})\n"
    for old in logs.glob("counts-*-of-*.txt"):
        old.unlink()
    # The longest first, by this machine's history (a module started late that takes as long as
    # the rest together sets the run's time); without a history, `LONGEST`.
    past = checktimes.runs()
    def weight(n):
        usual = checktimes.usual(past.get(n, []))
        return -usual if usual is not None else LONGEST.index(n) if n in LONGEST else len(LONGEST)
    def args(n, part, more=()):
        tail = [*(["--exact", *part] if part else []), *more]
        return [*(a for t in TARGETS_OF[n] for a in ("--test", t)), *(["--", *tail] if tail else [])]
    # (weight, module, cargo's arguments after `test`)
    jobs = [(weight(n), n, args(n, part)) for n in wanted if n not in ALONE and tests[n]
            for part in shards(n, tests[n])]
    # `units` among the files: every library's and binary's own unit tests (what a change to a
    # library's insides, such as mr-core's compiler, is first checked by).
    if not files or "units" in files:
        jobs += [(weight("bins"), "bins", ["--lib", "--bins"])]
    if not files:
        jobs += [(weight("doc"), "doc", ["--doc"])]
    jobs.sort(key=lambda j: j[0])
    count = collections.Counter(j[1] for j in jobs)
    # What divides itself runs in every share; the rest is dealt.
    divided = [j for j in jobs if "--exact" in j[2] and set(j[2][j[2].index("--exact") + 1:]) <= DIVIDED]
    every = [j for j in jobs if j not in divided]
    jobs = every[PART[0]::PART[1]] + divided
    def one(job):
        _, module, more = job
        name = module + (f"-part{(every + divided).index(job)}" if count[module] > 1 else "")
        opens = logs / f"opens-{name}.txt"
        opens.unlink(missing_ok=True)
        gpu_room(name)
        began = time.monotonic()
        s, t = cargo(["test", "-q", "--no-fail-fast", *flags, *more], logs / f"test-{name}.log",
                     {"MR_OPENS": str(opens), "MR_CHECK_COUNTS": str(logs)})
        # A module far over its usual time is said (scripts/checktimes.py keeps the history).
        # (A part's time is no module's usual time.)
        took_s = time.monotonic() - began
        if count[module] == 1 and (line := checktimes.note(module, took_s, s == 0, t)):
            t += f"\nslow: {line}\n"
        if s != 0 and not re.search(r"test result: FAILED", t):
            # The process died (a signal, a build error; perhaps at exit, its tests passed): count
            # it as one failure. Cargo says the signal.
            sig = ", ".join(sorted(set(re.findall(r"signal: \d+(?:, SIG\w+)?", t))))
            t += f"\ntest result: FAILED. 0 passed; 1 failed; 0 ignored ({name} died{f': {sig}' if sig else ''})\n"
        if many := opened(opens, module):
            s, t = s or 1, t + many
        return s, t

    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        done = list(pool.map(one, jobs))
    for alone, more in ALONE.items():
        if alone in wanted and tests[alone] and PART[0] == 0:
            done.append(one((0, alone, args(alone, tests[alone], more))))
    if (not files or "units" in files) and PART[0] == 0:
        done += dylib_examples(flags)
    text = "\n".join(d[1] for d in done)
    (logs / "test.log").write_text(text)
    # The plain dylib must be the one left in `target/verify`: the tests' build, with the
    # `planted` feature, replaced it, and the binary would not start. Not in a worktree: nobody
    # starts its binary, and the build waits its turn among the checkouts for nothing it judges.
    if (ROOT / ".git").is_dir():
        cargo(["build", "-q", "--workspace", "--profile", "verify"], logs / "test-rebuild.log")
    return max((d[0] for d in done), default=0), text


def lead(t):
    """The component and key a failure's text names first, as `COMPONENT: KEY;` ('' if none):
    a score's key (`NAME vs REFERENCE (placement)`, as references, the guard and fuzz say it),
    a swap's node (`FILE: node `ID` as `NAME``, the component second) or a sampled structure's
    seed (`seed N: ...`, the key alone)."""
    found = []
    if m := re.search(r"\b(\w+) vs \w+ \([^)\n]*\)", t):
        found.append((m.start(), f"{m[1]}: {m[0]};"))
    if m := re.search(r'([^\s"]+: node `[^`]+`) as `(\w+)`', t):
        found.append((m.start(), f"{m[2]}: {m[1]};"))
    if m := re.search(r"\b(seed \d+):", t):
        found.append((m.start(), f"{m[1]};"))
    return min(found)[1] if found else ""


# What leads a worse score's line, said by the guard past the test harness's capture (mr-core
# guard.rs `WORSE`), and that of a corner case answered otherwise than stated (`OTHERWISE`).
WORSE = "worse than recorded: "
OTHERWISE = "otherwise than stated: "
TOLD = (WORSE, OTHERWISE)


def told_in(t, lead):
    """The scores said in `t` on lines led by `lead`, each once, whole."""
    return list(dict.fromkeys(l.removeprefix(lead) for l in t.splitlines() if l.startswith(lead)))


def say_worse(t):
    """Prints the worse scores said in `t`, and those of a corner case answered otherwise than
    stated, each kind under its own heading, if any: they fail nothing."""
    for lead in TOLD:
        if found := told_in(t, lead):
            print(f"{lead.removesuffix(': ').upper()}, failing nothing: {len(found)}")
            print("  " + "\n  ".join(found))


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
    for m in re.finditer(r"\((no test of its own in: .*)\)$", t, re.M):
        print(f" {m[1]}")
    say_worse(t)
    # A failure's captured output up to the next failure or the list of failures: its first
    # lines and, where it is longer, the panic's (a blank line inside it ends nothing).
    for m in re.finditer(r"^---- (\S+) .*?\n(.*?)(?=\n\n---- |\n\nfailures:|\Z)", t, re.M | re.S):
        lines = [l for l in m[2].splitlines() if l.strip()]
        at = next((k for k, l in enumerate(lines) if "panicked at" in l), len(lines))
        shown = lines[:8] if at < 8 else lines[:3] + ["..."] + lines[at:at + 6]
        # What is cut is counted: a list of four keys is otherwise read as the whole list.
        left = len(lines) - (8 if at < 8 else at + 6)
        if left > 0:
            shown.append(f"... {left} more lines of this failure in the log (target/logs/)")
        print(" FAIL", *filter(None, [lead(m[2])]), m[1]); print("  " + "\n  ".join(l[:600] for l in shown))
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


def one(names, alone=True, record=False, judged=False):
    """`one NAME...` (see the doc): prints what the test printed and the totals; whether it
    failed, and what the test printed. `alone`: the plain library built again after (what the
    binary needs); else, a stage of `component`, of its lines only scores below 100 % and
    verdicts other than equal or new at 100 % printed (`judged`: of the scores the verdicts
    alone). `record`: the scores made their record."""
    log = logs / ("test-judged.log" if judged else "test-one.log")
    flags = ["--workspace", "--profile", "verify"]
    s, t = cargo(["test", "-q", *flags, *exact("references", "the_components_mr_check_one_names"),
                  "--ignored", "--nocapture"], log,
                 {"MR_CHECK_ONE": " ".join(names), **({"MR_CHECK_RECORD": "1"} if record else {})})
    # What the test printed (its scores and verdicts), then the totals and any failure.
    printed = re.search(r"^running 1 test\n(.*?)^test result", t, re.M | re.S)
    text = re.sub(r"\n?[.F]$", "", printed[1].rstrip()) if printed else t[-3000:]
    # Its worse scores are said under their heading, by `tests`.
    text = "\n".join(l for l in text.splitlines() if not l.startswith(TOLD))
    said = text
    if not alone and printed:
        # Its unstated losses are said last, by `component`.
        lines = [l for l in text.splitlines() if not l.startswith(("unstated loss: ", "scored: "))
                 and not (l.startswith("guard: ") and SCANNED["worse"] in l)]
        plain = re.compile(r": 100\.0000 % |^guard: .*: (equal to the record|no record yet; now [^;]*?(\d+)/\2)(; not fully tested: [^;]*)?$"
                           r"|^cores: |^test \S+ has been running for over"
                           + (r"|^\w+ vs \w+ \(|^\w+: \d+ known answers passed$" if judged else ""))
        shown = [l[:300] for l in lines if not plain.search(l)]
        text = "\n".join(shown + [f"({len(lines) - len(shown)} lines at 100 %, equal or new at 100 %: {log})"])
    print(text)
    failed = tests(f"scores of the {len(names)} judged" if judged else f"one {' '.join(names)}", s, t)
    # As after a test run: the plain dylib left in `target/verify`.
    if alone:
        cargo(["build", "-q", *flags], logs / "test-rebuild.log")
    return failed, said


def judged_scored(names):
    """The scores of `names`, which changed components judge, against their records (`changed`),
    in one run, none recorded; the exit status: failed where one fails the guard, or one is not scored."""
    failed, said = one(names, alone=False, judged=True)
    scored = {l.removeprefix("scored: ") for l in said.splitlines() if l.startswith("scored: ")}
    missing = [n for n in names if n not in scored]
    # A run that failed before scoring any has said why.
    if missing and (scored or not failed):
        print(f" FAIL {len(missing)} of the {len(names)} judged not scored: {' '.join(missing)}")
    return int(failed or bool(missing))


def recorded(path):
    """A record file's lines as {(key, output): (equal, total)}."""
    out = {}
    for l in path.read_text().splitlines() if path.exists() else []:
        f = l.split("\t")
        if len(f) >= 3 and not l.startswith("#") and (m := re.match(r"(\d+)/(\d+)$", f[2])):
            out[(f[0], f[1])] = (int(m[1]), int(m[2]))
    return out


def panicked(t):
    """The panic of a test run with `--nocapture` (no `----` block holds it): its first lines."""
    if m := re.search(r"^thread '.*?' \(\d+\) panicked at .*?(?=^note: run with|^\S+ --- FAILED|\Z)", t, re.M | re.S):
        lines = [l for l in m[0].splitlines() if l.strip()]
        if said := lead(m[0]):
            print(" FAIL", said)
        print("  " + "\n  ".join(l[:400] for l in lines[:12]) + ("\n  ..." if len(lines) > 12 else ""))


def planted():
    """The binary built again with the `planted` feature, as the tests build the library: its
    records then hold the keys the tests compare (hits state a planted part `mark` there, so
    each technique giving hits has variants a plain build has not). True if it failed."""
    s, t = cargo(["build", "-q", "--workspace", "--profile", "verify", "--features", "mr-parts/planted"],
                 logs / "test-rebuild.log")
    return s != 0 and compiled("rebuild", s, t)


# What the scan of the records counts, by the guard's words for a key (mr-core guard.rs).
SCANNED = {"no record": ": no record yet; ", "worse": ": worse (", "failed": ": failed: ",
           "gone": ": gone: ", "comparing less": ": compares less than recorded ("}


def scanned(text):
    """The binary's judged lines (`multirenderer scores`) as {component: {word: [key]}}, only the
    words of SCANNED: a key's component is its first word (before ` vs `)."""
    out = collections.defaultdict(lambda: collections.defaultdict(list))
    for l in text.splitlines():
        for word, said in SCANNED.items():
            if " vs " in l and said in l and not l.startswith(TOLD):
                key = l.split(said, 1)[0]
                out[key.split(" vs ", 1)[0]][word].append(key)
                break
    return out


def compared(text):
    """How many keys the binary's lines (`multirenderer scores`) judge: each `COMPONENT vs REF
    (PLACEMENT): VERDICT` line, so that no component differing is not read as nothing scanned."""
    return sum(1 for l in text.splitlines() if " vs " in l and "): " in l and not l.startswith(TOLD))


def scan_self_check():
    """The scan's reading on made lines: each word found under its component, nothing else."""
    made = "\n".join([
        "a vs a_ref (scalar): no record yet; now colour 3/4",
        "b vs b_ref (wgsl): equal to the record",
        "b vs b_ref (scalar): worse (fewer equal); recorded colour 4/4; now colour 3/4",
        "c vs c_ref (scalar): gone: c ran and no longer gives this key: record anew; recorded colour 1/1",
        "e vs e_ref (scalar): compares less than recorded (colour: no longer compared); recorded colour 1/1; now -",
        WORSE + "b vs b_ref (scalar): worse (fewer equal); recorded colour 4/4; now colour 3/4",
        OTHERWISE + "b vs b_ref (scalar): equal to the record; answers case x otherwise than stated (y): colour 1 wrong",
        "d vs d_ref (scalar): equal to the record; not fully tested: case x (it states no answer)",
        "recorded in records/node-scores",
    ])
    got = {c: dict(w) for c, w in scanned(made).items()}
    want = {"a": {"no record": ["a vs a_ref (scalar)"]},
            "b": {"worse": ["b vs b_ref (scalar)"]}, "c": {"gone": ["c vs c_ref (scalar)"]},
            "e": {"comparing less": ["e vs e_ref (scalar)"]}}
    counted = compared(made)
    worse = told_in(made, WORSE)
    ok = got == want and counted == 6 and worse == ["b vs b_ref (scalar): worse (fewer equal); recorded colour 4/4; now colour 3/4"]
    print(f"records --self-check: {'ok' if ok else 'FAILED'}")
    if not ok:
        print(f" read {got}, {counted} keys compared, worse {worse}\n wanted {want}, 6, the one of b")
    return int(not ok)


def records_scan():
    """`records` (see the doc); the exit status."""
    if planted():
        return 1
    r = subprocess.run([str(ROOT / "target/verify/multirenderer"), "scores"], cwd=ROOT, capture_output=True, text=True)
    (logs / "records-scan.log").write_text(r.stdout + r.stderr)
    found = scanned(r.stdout)
    for c in sorted(found):
        print(f"{c}: " + ", ".join(f"{len(k)} {w}" for w, k in found[c].items()))
    totals = collections.Counter({w: sum(len(f.get(w, [])) for f in found.values()) for w in SCANNED})
    failing = any(w != "worse" for f in found.values() for w in f)
    say_worse(r.stdout)
    print(f"records: {'FAILED' if failing or r.returncode != 0 else 'ok'} keys-compared={compared(r.stdout)} differing-components={len(found)} "
          + " ".join(f"{w.replace(' ', '-')}={n}" for w, n in totals.items()) + f" ({took()}; {logs / 'records-scan.log'})")
    if r.returncode != 0 and not failing:
        print("\n".join((r.stdout + r.stderr).splitlines()[-20:]))
    return int(failing or r.returncode != 0)


def component(name, record, gate=False):
    """`component NAME` (see the doc); the exit status. `gate` (from `changed`): one without a
    record gets none from this run and fails it."""
    flags = ["--workspace", "--profile", "verify"]
    if not (ROOT / "crates/mr-parts/components" / name / "mod.rs").is_file():
        sys.exit(f"component {name}: no crates/mr-parts/components/{name}/mod.rs")
    stages = []
    began = [time.monotonic()]
    at = [""]

    def begin(label):
        """Before a stage: its expected time said where it passes the threshold (checktimes)."""
        at[0] = label
        began[0] = checktimes.ahead(f"component {name} {label}")

    def stage(failed):
        label = at[0]
        now = time.monotonic()
        stages.append(f"{label} {now - began[0]:.0f} s")
        checktimes.behind(f"component {name} {label}", began[0], not failed)
        if failed:
            print(f"component {name}: FAILED at {label} (stages: {', '.join(stages)})")
            sys.exit(1)

    begin("(0) clippy")
    # (0) Clippy, with the whole run's arguments (one cache for both): a lint in its directory
    # fails; one elsewhere is said (a crate failing before mr-parts would hide its lints).
    s, t = cargo(["clippy", "--workspace", "--all-targets", "--message-format=short", "--", "-D", "warnings"],
                 logs / "clippy-component.log")
    own = f"crates/mr-parts/components/{name}/"
    lints = sorted(set(re.findall(r"^\S+:\d+:\d+: (?:warning|error).*$", t, re.M)))
    # Cargo gives the path from the workspace's root, or whole (in a worktree): either way.
    mine = [l for l in lints if l.startswith(own) or f"/{own}" in l.split(":", 1)[0]]
    for l in mine[:40]:
        print(l)
    if s != 0 and not mine:
        print(f"(0) {name}: clippy fails outside its directory ({len(lints)} lines, {logs / 'clippy-component.log'}):"
              " not its finding, but a crate failing before mr-parts hides its lints")
        for l in lints[:5]:
            print(" " + l)
    stage(bool(mine))
    begin("build")
    s, t = cargo(["test", "-q", *flags, "--no-run"], logs / "test-build.log")
    stage(compiled("build", s, t))
    begin("(a) unit tests")
    # (a) Its own unit tests, by their module path in the library's tests.
    s, t = cargo(["test", "-q", *flags, "--lib", "--", f"components::{name}::"], logs / "test-component-unit.log")
    ran = sum(int(m[1]) + int(m[2]) for m in re.finditer(r"test result: \w+\. (\d+) passed; (\d+) failed", t))
    stage(tests(f"(a) {name}: its unit tests", s, t))
    if not ran:
        print(f" {name}: no unit test of its own; none is required, (d) judges it")
    begin("(b) rules")
    env = {"MR_CHECK_COMPONENT": name}
    s, t = cargo(["test", "-q", *flags, *exact("component", "its_directory_keeps_the_naming_rule",
                  "the_library_takes_it"), "--ignored", "--nocapture"], logs / "test-component-rules.log", env)
    stage(tests(f"(b) {name}: binding and metadata rules", s, t))
    begin("(c) wgsl")
    s, t = cargo(["test", "-q", *flags, *exact("component", "its_wgsl_is_well_formed"), "--ignored"],
                 logs / "test-component-wgsl.log", env)
    stage(tests(f"(c) {name}: its WGSL", s, t))
    begin("(d) one")
    path = ROOT / "records/node-scores" / f"{name}.txt"
    before = recorded(path)
    record = record and not (gate and not before)
    failed, said = one([name], alone=False, record=record)
    stage(failed)
    if record:
        after = recorded(path)
        print(f"(d) {name}: {len(after.keys() - before.keys())} keys recorded anew, {len(after)} in {path.relative_to(ROOT)}")
    begin("(f) shipped structures")
    s, t = cargo(["test", "-q", *flags, *exact("swaps", "one_component_stands_in_its_place"), "--ignored",
                  "--nocapture"], logs / "test-component-swaps.log", env)
    if m := re.search(r"^one component: .*$", t, re.M):
        print(f"(f) {name}: {m[0].removeprefix('one component: ')}")
    if s:
        panicked(t)
    stage(tests(f"(f) {name}: in the shipped structures of its type", s, t))
    begin("(g) sampled structures")
    s, t = cargo(["test", "-q", *flags, *exact("sampled", "sampled_structures_drawing_one_component"), "--ignored",
                  "--nocapture"], logs / "test-component-sampled.log", env)
    if m := re.search(r"^one component: .*$", t, re.M):
        print(f"(g) {name}: {m[0].removeprefix('one component: ')}")
    if s:
        panicked(t)
    stage(tests(f"(g) {name}: in sampled structures", s, t))
    print(f"component {name}: ok (stages: {', '.join(stages)}{'' if record else '; scores not recorded'})")
    if unstated := [l.removeprefix("unstated loss: ") for l in said.splitlines() if l.startswith("unstated loss: ")]:
        print(f"!!! {name}: {len(unstated)} NEW KEYS BELOW 100 % and its declaration states no loss (`loss`):")
        print("!!! " + "\n!!! ".join(unstated))
    if gate and not before and changed.unrecorded(name, said):
        print(f" FAIL component {name} has no record ({path.relative_to(ROOT)}): make it with"
              f" `scripts/check.py component {name}` and commit it")
        return 1
    return 0


def waited(name, run):
    """Runs the wait `name` (`run()` gives its exit status), its expected time said before it
    where that passes the threshold, its time kept after (scripts/checktimes.py)."""
    began = checktimes.ahead(f"check {name}")
    r = run()
    checktimes.behind(f"check {name}", began, not r)
    return r


rc = 0
if what[0] == "one":
    sys.exit(waited(" ".join(what), lambda: int(one(what[1:])[0])))
if what[0] == "component":
    sys.exit(component(what[1], "--no-record" not in what))
if what[0] == "records":
    sys.exit(scan_self_check() if what[1:] else waited("records", records_scan))
def holds_tests(path):
    """Whether the test file `path` is there and is no target's root that only lists others."""
    file = ROOT / path
    root = any(targets == [file.stem] for m, targets in TARGETS_OF.items() if m != file.stem)
    return file.is_file() and not (root and "#[test]" not in file.read_text())


if what[0] == "changed":
    import changed
    a = changed_args
    if a == ["--self-check"]:
        sys.exit(changed.self_check())
    fallback = a[a.index("--else") + 1:] if "--else" in a else None
    a = a[:a.index("--else")] if "--else" in a else a
    record = "--no-record" not in a
    a = [x for x in a if x != "--no-record"]
    if len(a) > 1 or a and a[0].startswith("-") or fallback == []:
        sys.exit("changed: [BASE] [--no-record] [--else ARG...], or --self-check")
    kind, chosen, names, judged, why = changed.choose(
        changed.paths(ROOT, a[0] if a else None),
        lambda n: (ROOT / changed.COMPONENTS / n / "mod.rs").is_file(),
        lambda n: changed.named_by(ROOT, n), lambda n: changed.judged_by(ROOT, n),
        *([fallback] if fallback else []), there=holds_tests)
    if kind == "none":
        sys.exit(print(f"changed: nothing to gate ({why})"))
    gates = [" ".join(chosen), f"component {' '.join(names)}" if names else "",
             f"the scores of {' '.join(judged)}, judged by what changed" if judged else ""]
    print(f"changed: {' and '.join(filter(None, gates))} ({why})")
    if names and max(component(n, record, gate=True) for n in names):
        sys.exit(1)
    if judged and waited(f"scores of {len(judged)} judged", lambda: judged_scored(judged)):
        sys.exit(1)
    if kind == "component":
        sys.exit(0)
    os.execv(sys.executable, [sys.executable, __file__, *chosen])


def windows_checks():
    """The Windows cross-checks of `TARGETS`: [(target, status, text)]."""
    return [(target, *cargo(["check", "--workspace", "--all-targets", "--message-format=short", "--target", target],
                            logs / f"check-{target}.log")) for target in TARGETS]


# The Windows checks begun while clippy runs, where `BESIDE_GB` of memory is available then
# (they and clippy write apart, each its own target's directory): the step `windows` takes
# their results.
beside = {}


def step(w):
    """One step of the run; its exit status (0 passed)."""
    rc = 0
    if w == "clippy" and "windows" in what and available_gb() >= BESIDE_GB:
        beside["windows"] = concurrent.futures.ThreadPoolExecutor(1).submit(windows_checks)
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
        for target, s, t in beside.pop("windows").result() if "windows" in beside else windows_checks():
            rc |= compiled(f"check {target}", s, t)
    else:
        print(f"unknown: {w}")
        rc = 2
    return rc


def tree():
    """The committed tree the checkout stands on, '' where a file differs from it."""
    git = lambda *a: subprocess.run(["git", *a], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    return "" if git("status", "--porcelain") else git("rev-parse", "HEAD^{tree}")


stood = tree()
for w in what:
    # A test run of named files is its own wait, by the names in the order given.
    rc |= waited(" ".join([w, *files]) if w == "test" else w, lambda: step(w)) if w in STEPS else step(w)
# What passed, by the tree it passed on (unchanged from start to end): who asks for the same
# check of the same tree again need not run it (a line: tree, steps, test files).
if not rc and stood and stood == tree() and PART[1] == 1:
    with open(logs / "passed.tsv", "a") as f:
        f.write(f"{stood}\t{' '.join(what)}\t{' '.join(files)}\n")
sys.exit(rc)
