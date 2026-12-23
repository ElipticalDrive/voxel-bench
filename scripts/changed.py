"""The gate a change needs, chosen from the paths it touches (`scripts/check.py changed`).

A component's own paths are its directory `crates/mr-parts/components/NAME/` (its `mod.rs`
there is its registration: build.rs finds every such directory) and its score records
`records/*/NAME.txt` (a record file holds its component's keys alone). A change whose every path
is some components' own is gated by `component NAME` for each of them alone, when each is
self-contained: its `mod.rs` exists, and no file outside its own paths says its name as a word
(a graph, test, script, other part or other component's record naming it depends on it, so a
change to it can break what `component NAME` does not run; documentation, `docs/` and markdown,
runs nothing and is not read). Anything else takes the fallback. The work is a component's own
checks: nothing is run or searched per pair of components."""
import re
import subprocess

COMPONENTS = "crates/mr-parts/components/"
OWN = re.compile(rf"^{re.escape(COMPONENTS)}([a-z][a-z0-9_]*)/|^records/[^/]+/([a-z][a-z0-9_]*)\.txt$")
FALLBACK = ["clippy", "windows", "test", "units", "binding"]
TEST_FILE = re.compile(r"^(?:crates/[^/]+/)?tests/([^/]+)\.rs$")


def owner(path):
    """The component whose own path `path` is, or None."""
    m = OWN.match(path)
    return m and (m[1] or m[2])


def choose(paths, exists, named_by):
    """(kind, names or fallback args, reason) for the changed `paths`: kind `component` with the
    components to check, `fallback` with the check.py arguments, or `none`. `exists(name)`: its
    mod.rs is there; `named_by(name)`: a file outside its own paths saying its name, or None."""
    if not paths:
        return "none", [], "nothing changed"
    names = sorted({owner(p) for p in paths if owner(p)})
    outside = [p for p in paths if not owner(p)]
    why = None
    if outside:
        why = f"{outside[0]} lies in no component" + (f" ({len(outside) - 1} more)" if len(outside) > 1 else "")
    else:
        for n in names:
            if not exists(n):
                why = f"component {n} has no mod.rs (removed or not a component)"
                break
            if by := named_by(n):
                why = f"component {n} is named outside its own paths, by {by}"
                break
    if why is None:
        return "component", names, f"every path is own to {', '.join(names)}, named nowhere else"
    touched = sorted({m[1] for p in paths if (m := TEST_FILE.match(p))})
    return "fallback", [*FALLBACK, *[t for t in touched if t not in FALLBACK]], why


def paths(root, base):
    """The paths changed from `base` (tracked, against the working tree) and the untracked ones."""
    def git(*a):
        return subprocess.run(["git", *a], cwd=root, capture_output=True, text=True, check=True).stdout
    if base is None:
        base = git("merge-base", "HEAD", "origin/main").strip()
    return sorted(set(git("diff", "--name-only", base).split())
                  | set(git("ls-files", "--others", "--exclude-standard").split()))


def named_by(root, name):
    """A file outside `name`'s own paths saying it as a word (docs and markdown aside), or None."""
    r = subprocess.run(["git", "grep", "-l", "-w", "--untracked", "-e", name, "--", ".", ":!docs",
                        ":!*.md", f":!{COMPONENTS}{name}", f":!records/*/{name}.txt"],
                       cwd=root, capture_output=True, text=True)
    return r.stdout.split("\n", 1)[0] or None


def self_check():
    """The choice over made path lists; 0 when each gives what it should."""
    d = COMPONENTS
    cases = [
        ([f"{d}alpha/mod.rs"], ("component", ["alpha"])),
        ([f"{d}alpha/mod.rs", "records/node-scores/alpha.txt", "records/fuzz-scores/alpha.txt"],
         ("component", ["alpha"])),
        ([f"{d}alpha/tests.rs", f"{d}beta/mod.rs"], ("component", ["alpha", "beta"])),
        ([f"{d}alpha/mod.rs", "crates/mr-parts/src/lib.rs"], ("fallback", FALLBACK)),
        (["crates/mr-parts/tests/spine.rs"], ("fallback", [*FALLBACK, "spine"])),
        ([f"{d}README.md"], ("fallback", FALLBACK)),
        (["records/node-scores/README.txt"], ("fallback", FALLBACK)),
        ([f"{d}named/mod.rs"], ("fallback", FALLBACK)),
        ([f"{d}gone/mod.rs"], ("fallback", FALLBACK)),
        ([], ("none", [])),
    ]
    bad = []
    for ps, want in cases:
        kind, got, _ = choose(ps, lambda n: n != "gone", lambda n: "programs/x.rs" if n == "named" else None)
        if (kind, got) != want:
            bad.append(f"{ps}: {kind} {got}, not {want[0]} {want[1]}")
    print(f"changed --self-check: {'ok' if not bad else 'FAILED'} ({len(cases)} cases)")
    for b in bad:
        print(f"  {b}")
    return 1 if bad else 0
