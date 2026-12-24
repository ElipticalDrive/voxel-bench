"""The gate a change needs, chosen from the paths it touches (`scripts/check.py changed`).

A component's own paths are its directory `crates/mr-parts/components/NAME/` (its `mod.rs`
there is its registration: build.rs finds every such directory) and its score records
`records/*/NAME.txt` (a record file holds its component's keys alone). A change whose every path
is some components' own is gated by `component NAME` for each of them, when each is
self-contained: its `mod.rs` exists, and no file outside its own paths says its name as a word
(a graph, test, script or other part naming it depends on it, so a change to it can break what
`component NAME` does not run; documentation, `docs/` and markdown, runs nothing and is not
read). The components a changed one judges, whose recorded scores (`records/node-scores/N.txt`)
hold a key ` vs NAME (`, are checked with it: their scores hang on it (one with no directory of
its own there, a generator of an edge type, by `references` in the fallback). Anything else
takes the fallback, with `references` (every score) where a path lies under `SCORED`, code every
score hangs on. Where every path is components' own but some are named elsewhere, the fallback
also runs `component N` for each touched component and each it judges, and the test files that
name the touched (found by the same search), so it checks no less than the shortcut would. The
work is a component's own checks, those of what it judges and the tests naming it."""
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


def choose(paths, exists, named_by, judged_by):
    """(kind, check.py arguments, components to check, reason) for the changed `paths`: kind
    `component` (no arguments), `fallback` (with the components too when the change is only
    components' own, some of them named elsewhere), or `none`. `exists(name)`: its mod.rs is
    there; `named_by(name)`: the files outside its own paths saying its name (empty if none);
    `judged_by(name)`: the components whose recorded scores are against it."""
    if not paths:
        return "none", [], [], "nothing changed"
    names = sorted({owner(p) for p in paths if owner(p)})
    outside = [p for p in paths if not owner(p)]
    # What a changed component judges: a record alone changed changes no judge.
    judged = {j for n in names if any(p.startswith(f"{COMPONENTS}{n}/") for p in paths) for j in judged_by(n)}
    # One in no directory of components (a generator of an edge type) has no `component NAME`.
    apart = sorted(j for j in judged if not exists(j))
    judged -= set(apart)
    checked = sorted({*names, *judged})
    others = sorted(judged - set(names))
    why, also, naming = None, [], set()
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
            return "component", [], checked, (f"every path is own to {', '.join(names)}, named nowhere else"
                                              + (f"; judging {', '.join(others)}" if others else ""))
        also = checked if all(map(exists, names)) else []
    touched = sorted({m[1] for p in paths if (m := TEST_FILE.match(p))} | naming
                     | ({"references"} if apart or any(p.startswith(SCORED) for p in paths) else set()))
    return "fallback", [*FALLBACK, *[t for t in touched if t not in FALLBACK]], also, why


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


def self_check():
    """The choice over made path lists; 0 when each gives what it should."""
    d = COMPONENTS
    cases = [
        ([f"{d}alpha/mod.rs"], ("component", [], ["alpha"])),
        ([f"{d}alpha/mod.rs", "records/node-scores/alpha.txt", "records/fuzz-scores/alpha.txt"],
         ("component", [], ["alpha"])),
        ([f"{d}alpha/tests.rs", f"{d}beta/mod.rs"], ("component", [], ["alpha", "beta"])),
        ([f"{d}alpha/mod.rs", "crates/mr-parts/src/lib.rs"], ("fallback", [*FALLBACK, "references"], [])),
        # A judge: what its scores judge is checked with it, not when its record alone changed.
        ([f"{d}judge/mod.rs"], ("component", [], ["alpha", "judge", "named"])),
        (["records/node-scores/judge.txt"], ("component", [], ["judge"])),
        ([f"{d}judge/mod.rs", f"{d}named/mod.rs"], ("fallback", [*FALLBACK, "spine"], ["alpha", "judge", "named"])),
        ([f"{d}apart/mod.rs"], ("fallback", [*FALLBACK, "references"], ["alpha", "apart"])),
        # What every score hangs on.
        (["crates/mr-core/src/check.rs"], ("fallback", [*FALLBACK, "references"], [])),
        (["crates/mr-testing/src/lib.rs"], ("fallback", [*FALLBACK, "references"], [])),
        (["crates/mr-parts/edges/camera/mod.rs"], ("fallback", [*FALLBACK, "references"], [])),
        (["crates/mr-parts/nodes/shade/mod.rs"], ("fallback", [*FALLBACK, "references"], [])),
        (["crates/mr-parts/apis/wgsl/mod.rs"], ("fallback", [*FALLBACK, "references"], [])),
        (["crates/mr-parts/programs/spine.rs"], ("fallback", FALLBACK, [])),
        (["crates/mr-editor/src/doc.rs"], ("fallback", FALLBACK, [])),
        (["crates/mr-parts/tests/spine.rs"], ("fallback", [*FALLBACK, "spine"], [])),
        ([f"{d}README.md"], ("fallback", FALLBACK, [])),
        (["records/node-scores/README.txt"], ("fallback", FALLBACK, [])),
        ([f"{d}named/mod.rs"], ("fallback", [*FALLBACK, "spine"], ["named"])),
        ([f"{d}named/mod.rs", f"{d}alpha/mod.rs"], ("fallback", [*FALLBACK, "spine"], ["alpha", "named"])),
        ([f"{d}named/mod.rs", "crates/mr-parts/src/lib.rs"], ("fallback", [*FALLBACK, "references"], [])),
        ([f"{d}gone/mod.rs"], ("fallback", FALLBACK, [])),
        ([], ("none", [], [])),
    ]
    bad = []
    for ps, want in cases:
        got = choose(ps, lambda n: n != "gone",
                     lambda n: ["crates/mr-parts/tests/spine.rs", "programs/x.rs"] if n == "named" else [],
                     lambda n: {"judge": ["alpha", "named"], "apart": ["alpha", "gone"]}.get(n, []))
        if got[:3] != want:
            bad.append(f"{ps}: {got[:3]}, not {want}")
    print(f"changed --self-check: {'ok' if not bad else 'FAILED'} ({len(cases)} cases)")
    for b in bad:
        print(f"  {b}")
    return 1 if bad else 0
