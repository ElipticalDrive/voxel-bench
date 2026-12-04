#!/usr/bin/env python3
"""A new component's directory made from an existing one's, to be rewritten in place.

  scripts/new_component.py NAME --like PATTERN [--dry-run]

Copies `crates/mr-parts/components/PATTERN/` to `crates/mr-parts/components/NAME/`, renames
PATTERN's name in it (the word `PATTERN` and its CamelCase form, as the binding rule reads
names), and marks with a `// NEW(NAME):` comment every place holding PATTERN's own algorithm or
statement, left in place so the copy builds and passes PATTERN's checks until rewritten: the
module doc, every function body and text code (`const ...: &str`), the component's doc and its
facts (cases, regions, knobs). Then prints what must be written and the checks it will meet
(`scripts/check.py component NAME`). Nothing outside the new directory is written; records
are made by the check (stage e). `--dry-run`: prints the plan, writes nothing."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
PARTS = ROOT / "crates/mr-parts"
KINDS = ("components", "nodes", "edges", "apis", "worlds")

args = sys.argv[1:]
if {"-h", "--help"} & set(args) or len(args) not in (3, 4) or args[1] != "--like" or args[3:] not in ([], ["--dry-run"]):
    sys.exit(__doc__)
name, pattern, dry = args[0], args[2], "--dry-run" in args
if not re.fullmatch(r"[a-z][a-z0-9_]*", name):
    sys.exit(f"`{name}`: a name is lower snake case (it becomes a module)")
src = PARTS / "components" / pattern
if not (src / "mod.rs").is_file():
    sys.exit(f"`{pattern}`: no component directory {src.relative_to(ROOT)}")
# A name another part has, or a word code elsewhere says as a name, breaks the binding rule.
if taken := [k for k in KINDS if (PARTS / k / name).exists()]:
    sys.exit(f"`{name}`: already a part ({', '.join(taken)})")
dst = PARTS / "components" / name


def camel(n):
    return "".join(w.capitalize() for w in n.split("_"))


def renamed(text):
    text = re.sub(rf"(?<![\w]){re.escape(pattern)}(?![\w])", name, text)
    return re.sub(rf"(?<![\w]){re.escape(camel(pattern))}(?=[A-Z_]|\b)", camel(name), text)


MARK = f"// NEW({name}):"


def marked(text):
    """`text` with a mark before each place holding the pattern's own algorithm or statement."""
    out, marks = [], []
    lines = text.splitlines(keepends=True)
    in_test = False
    for i, line in enumerate(lines):
        t = line.strip()
        ind = line[: len(line) - len(line.lstrip())]
        if t.startswith("#[cfg(test)]"):
            in_test = True
        what = None
        if i == 0 and t.startswith("//!"):
            what = "the module doc: say what this technique is"
        elif re.match(r"(pub(\(crate\))? )?const \w+: &str = ", t):
            what = "code an API reads (WGSL text, or the path of the scalar function): rewrite"
        elif re.match(r"(pub(\(crate\))? )?fn component\(\)", t):
            what = "the component's ports, knobs, functions and facts: state this technique's (cases, regions, knobs, apis)"
        elif re.match(r"(pub(\(crate\))? )?(const )?fn \w+", t) and not in_test:
            what = "the pattern's code: rewrite, or keep where it is the same"
        elif t.startswith("cases:") or t.startswith("regions:"):
            what = "a fact of the pattern: true of this technique?"
        elif re.match(r"\.\.Component::new\(", t) and i + 1 < len(lines):
            what = "the component's doc (next line): say what it does, `lossy` where it is"
        elif t.startswith("fn it_") or (in_test and re.match(r"fn \w+\(\)", t)):
            what = "a unit test of the pattern: keep its form, compare with the reference (mr_testing::same_bits)"
        if what:
            out.append(f"{ind}{MARK} {what}\n")
            marks.append(what)
        out.append(line)
    return "".join(out), marks


files = sorted(p for p in src.rglob("*") if p.is_file())
plan = []
for f in files:
    rel = f.relative_to(src)
    text = f.read_text()
    new = renamed(text)
    if f.suffix == ".rs":
        new, marks = marked(new)
        plan.append((rel, marks, text.count("\n")))
    if not dry:
        (dst / rel).parent.mkdir(parents=True, exist_ok=True)
        (dst / rel).write_text(new)

print(f"{'would make' if dry else 'made'} {dst.relative_to(ROOT)}/ from {pattern} ({len(files)} files)")
for rel, marks, n in plan:
    print(f" {rel}: {n} lines, {len(marks)} places marked `{MARK}`")
print(f"""
To write (grep -n 'NEW({name})' {dst.relative_to(ROOT)}/), then drop each mark:
 1. the module doc and the component's doc (say `lossy` in it if it is so by design: stage (e)
    then does not call a score below 100 % a finding);
 2. the facts: cases (stepping, contact, crossing: Rules), regions, knobs, apis it has code for;
 3. its scalar code, and its WGSL where {pattern} has WGSL;
 4. its unit test first: its scalar function against its type's reference, bit for bit, over
    a few thousand made inputs with ties (`mr_testing::same_bits`), in seconds.
Checks it will meet, cheapest first, each said with its seconds:
   scripts/check.py component {name}
 (a) its unit tests; (b) the naming rule for its directory, the library's refusals, its state
 reads; (c) its WGSL: directive lines, builtin names at module scope, the grammar; (d) `one`:
 known answers, its check against the reference, the guard; (e) its records written, a new key
 below 100 % said loudly unless its doc says `lossy`. Then commit; the batch's gate is the
 whole `scripts/check.py clippy test`.""")
