"""The gate a change needs, chosen from the paths it touches (`scripts/check.py changed`).

A component's own paths are its directory `crates/mr-parts/components/NAME/` (its `mod.rs`
there is its registration: build.rs finds every such directory) and its score records
`records/*/NAME.txt` (a record file holds its component's keys alone). A change whose every path
is some components' own is gated by `component NAME` for each of them, when each is
self-contained: its `mod.rs` exists, and no file outside its own paths says its name as a word
(a program, test, script or other part naming it depends on it, so a change to it can break what
`component NAME` does not run; documentation, `docs/` and markdown, runs nothing and is not
read). Anything else takes the fallback, with `references` (every score) where a path lies under
`SCORED`, code every score hangs on. Beside the fallback too, `component N` runs for each
component touched or added (a path of its directory changed, its mod.rs there; where every path
is components' own, a record alone counts), so it checks no less than the shortcut would; and
where every path is components' own but some are named elsewhere, the test files that name
them (found by the same search) are run.
A component so gated that has no record (`unrecorded`) fails the gate: nothing would be there to
compare with next time.
The components a changed one judges, whose recorded scores (`records/node-scores/N.txt`) hold a
key ` vs NAME (`, hang on it by those scores alone: whatever the gate, each not gated itself is
scored against its record, all in one run, unless `references` is run, which scores every one
(as it is where a judged one has no directory among the components: a generator of an edge
type). The work is a component's own checks, the scores of what it judges and the tests naming
it."""
import re
import subprocess

COMPONENTS = "crates/mr-parts/components/"
OWN = re.compile(rf"^{re.escape(COMPONENTS)}([a-z][a-z0-9_]*)/|^records/[^/]+/([a-z][a-z0-9_]*)\.txt$")
FALLBACK = ["clippy", "test", "units", "binding"]
# The scheduler, compiler and checker, what tests share, and what components' code is made of.
SCORED = ("crates/mr-core/", "crates/mr-testing/",
          *(f"crates/mr-parts/{d}/" for d in ("src", "edges", "nodes", "apis", "build")))
TEST_FILE = re.compile(r"^(?:crates/[^/]+/)?tests/([^/]+)\.rs$")


def owner(path):
    """The component whose own path `path` is, or None."""
    m = OWN.match(path)
    return m and (m[1] or m[2])


def choose(paths, exists, named_by, judged_by, fallback=FALLBACK, there=lambda path: True):
    """(kind, check.py arguments, components to gate, components to score, reason) for the changed
    `paths`: kind `component` (no arguments), `fallback` (its arguments `fallback` and the test
    files the change asks for), or `none`. To score: those a changed one judges, neither gated
    nor scored by the arguments. `exists(name)`: its mod.rs is there; `named_by(name)`: the files
    outside its own paths saying its name (empty if none); `judged_by(name)`: the components whose
    recorded scores are against it; `there(path)`: the file is there (a test file removed is not
    asked for)."""
    if not paths:
        return "none", [], [], [], "nothing changed"
    names = sorted({owner(p) for p in paths if owner(p)})
    outside = [p for p in paths if not owner(p)]
    # What a changed component judges: a record alone changed changes no judge.
    judged = {j for n in names if any(p.startswith(f"{COMPONENTS}{n}/") for p in paths) for j in judged_by(n)}
    # One in no directory of components (a generator of an edge type) has no `component NAME`.
    apart = sorted(j for j in judged if not exists(j))
    why, naming = None, set()
    if outside:
        why = f"{outside[0]} lies in no component" + (f" ({len(outside) - 1} more)" if len(outside) > 1 else "")
    else:
        for n in names:
            if not exists(n):
                why = f"component {n} has no mod.rs (removed or not a component)"
                break
            if by := named_by(n):
                naming |= {m[1] for f in by if (m := TEST_FILE.match(f))}
                why = why or f"component {n} is named outside its own paths, by {by[0]}"
        if apart and why is None:
            why = f"{', '.join(names)} judging {', '.join(apart)}, no component's directory"
        if why is None:
            return "component", [], names, sorted(judged - set(names)), f"every path is own to {', '.join(names)}, named nowhere else"
    # A record alone beside other paths touches no component (re-recording is no change to one).
    gated = [n for n in names if exists(n)
             and (not outside or any(p.startswith(f"{COMPONENTS}{n}/") for p in paths))]
    touched = sorted({m[1] for p in paths if (m := TEST_FILE.match(p)) and there(p)} | naming
                     | ({"references"} if apart or any(p.startswith(SCORED) for p in paths) else set()))
    more = [t for t in touched if t not in FALLBACK and t not in fallback] if "test" in fallback else []
    args = [*fallback, *more]
    every = "test" in args and "references" in args
    return "fallback", args, gated, [] if every else sorted(judged - set(gated)), why


def paths(root, base):
    """The paths changed from `base` (tracked, against the working tree) and the untracked ones."""
    def git(*a):
        return subprocess.run(["git", *a], cwd=root, capture_output=True, text=True, check=True).stdout
    if base is None:
        base = git("merge-base", "HEAD", "origin/main").strip()
    return sorted(set(git("diff", "--name-only", base).split())
                  | set(git("ls-files", "--others", "--exclude-standard").split()))


def named_by(root, name):
    """The files outside `name`'s own paths saying it as a word (docs and markdown aside, and the
    records of other components: `judged_by` reads those)."""
    r = subprocess.run(["git", "grep", "-l", "-w", "--untracked", "-e", name, "--", ".", ":!docs",
                        ":!*.md", f":!{COMPONENTS}{name}", ":!records/*/*.txt"],
                       cwd=root, capture_output=True, text=True)
    return r.stdout.split()


def judged_by(root, name):
    """The components whose recorded scores are against `name`, itself aside."""
    r = subprocess.run(["git", "grep", "-l", "-F", "--untracked", "-e", f" vs {name} (", "--", "records/node-scores/*.txt"],
                       cwd=root, capture_output=True, text=True)
    return sorted({owner(f) for f in r.stdout.split()} - {name, None})


def unrecorded(name, said):
    """Whether the lines `said` of `name`'s run hold a score of it against another with no record
    yet (a reference against itself and a probe, scored through a technique, are recorded none;
    asked only where `name` has no record at all)."""
    return bool(re.search(rf"^guard: {name} vs (?!{name} )\S+ .*: no record yet;", said, re.M))


def self_check():
    """The choice over made path lists; 0 when each gives what it should."""
    d = COMPONENTS
    references = [*FALLBACK, "references"]
    # (paths, (kind, arguments, gated, scored)), and the fallback where another is given.
    cases = [
        ([f"{d}alpha/mod.rs"], ("component", [], ["alpha"], [])),
        ([f"{d}alpha/mod.rs", "records/node-scores/alpha.txt", "records/fuzz-scores/alpha.txt"],
         ("component", [], ["alpha"], [])),
        ([f"{d}alpha/tests.rs", f"{d}beta/mod.rs"], ("component", [], ["alpha", "beta"], [])),
        ([f"{d}alpha/mod.rs", "crates/mr-parts/src/lib.rs"], ("fallback", references, ["alpha"], [])),
        # A type arriving with its reference and a technique of it: both are gated by themselves.
        ([f"{d}alpha/mod.rs", f"{d}beta/mod.rs", "crates/mr-parts/nodes/new.rs"],
         ("fallback", references, ["alpha", "beta"], [])),
        (["records/node-scores/alpha.txt", "crates/mr-core/src/check.rs"], ("fallback", references, [], [])),
        # A judge: what it judges is scored with it, not when its record alone changed; one both
        # touched and judged is gated whole.
        ([f"{d}judge/mod.rs"], ("component", [], ["judge"], ["alpha", "named"])),
        (["records/node-scores/judge.txt"], ("component", [], ["judge"], [])),
        ([f"{d}judge/mod.rs", f"{d}alpha/mod.rs"], ("component", [], ["alpha", "judge"], ["named"])),
        # Beside a fallback: scored too, but where it scores every one.
        ([f"{d}judge/mod.rs", f"{d}named/mod.rs"], ("fallback", [*FALLBACK, "spine"], ["judge", "named"], ["alpha"])),
        ([f"{d}judge/mod.rs", f"{d}named/mod.rs"],
         ("fallback", ["clippy", "test", "references", "spine"], ["judge", "named"], []), ["clippy", "test", "references"]),
        ([f"{d}judge/mod.rs", f"{d}alpha/mod.rs", "crates/mr-parts/programs/x.rs"], ("fallback", FALLBACK, ["alpha", "judge"], ["named"])),
        ([f"{d}judge/mod.rs", "crates/mr-core/src/check.rs"], ("fallback", references, ["judge"], [])),
        ([f"{d}apart/mod.rs"], ("fallback", references, ["apart"], [])),
        ([f"{d}apart/mod.rs"], ("fallback", ["clippy"], ["apart"], ["alpha", "gone"]), ["clippy"]),
        # What every score hangs on.
        (["crates/mr-core/src/check.rs"], ("fallback", references, [], [])),
        (["crates/mr-testing/src/lib.rs"], ("fallback", references, [], [])),
        (["crates/mr-parts/edges/camera/mod.rs"], ("fallback", references, [], [])),
        (["crates/mr-parts/nodes/shade/mod.rs"], ("fallback", references, [], [])),
        (["crates/mr-parts/apis/wgsl/mod.rs"], ("fallback", references, [], [])),
        (["crates/mr-parts/programs/spine.rs"], ("fallback", FALLBACK, [], [])),
        (["crates/mr-editor/src/doc.rs"], ("fallback", FALLBACK, [], [])),
        (["crates/mr-parts/tests/spine.rs"], ("fallback", [*FALLBACK, "spine"], [], [])),
        # A test file removed: none to run.
        (["crates/mr-parts/tests/removed.rs", "crates/mr-parts/tests/spine.rs"], ("fallback", [*FALLBACK, "spine"], [], [])),
        ([f"{d}README.md"], ("fallback", FALLBACK, [], [])),
        (["records/node-scores/README.txt"], ("fallback", FALLBACK, [], [])),
        ([f"{d}named/mod.rs"], ("fallback", [*FALLBACK, "spine"], ["named"], [])),
        ([f"{d}named/mod.rs", f"{d}alpha/mod.rs"], ("fallback", [*FALLBACK, "spine"], ["alpha", "named"], [])),
        ([f"{d}named/mod.rs", "crates/mr-parts/src/lib.rs"], ("fallback", references, ["named"], [])),
        ([f"{d}gone/mod.rs"], ("fallback", FALLBACK, [], [])),
        ([], ("none", [], [], [])),
    ]
    bad = []
    for ps, want, *other in cases:
        got = choose(ps, lambda n: n != "gone",
                     lambda n: ["crates/mr-parts/tests/spine.rs", "programs/x.rs"] if n == "named" else [],
                     lambda n: {"judge": ["alpha", "named"], "apart": ["alpha", "gone"]}.get(n, []), *other,
                     there=lambda p: "removed" not in p)
        if got[:4] != want:
            bad.append(f"{ps}: {got[:4]}, not {want}")
    lines = [("guard: alpha vs ref (cpu): no record yet; now 1/1", True),
             ("guard: alpha vs alpha (cpu): no record yet; now 1/1", False),
             ("guard: beta vs ref (cpu): no record yet; now 1/1", False),
             ("guard: alpha vs ref (cpu): within its stated loss (rounding); now 1/1", False)]
    bad += [f"unrecorded {line!r}: not {want}" for line, want in lines if unrecorded("alpha", line) != want]
    print(f"changed --self-check: {'ok' if not bad else 'FAILED'} ({len(cases) + len(lines)} cases)")
    for b in bad:
        print(f"  {b}")
    return 1 if bad else 0
