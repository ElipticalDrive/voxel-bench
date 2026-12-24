#!/usr/bin/env python3
"""A new component's directory made from an existing one's, to be rewritten in place.

  scripts/new_component.py NAME --like PATTERN [--dry-run]

Copies `crates/mr-parts/components/PATTERN/` to `crates/mr-parts/components/NAME/`, renames
PATTERN's name in it (the word `PATTERN` and its CamelCase form, as the binding rule reads
names), and marks with a comment every place holding PATTERN's own algorithm or statement,
left in place so the copy builds and passes PATTERN's checks until rewritten, each mark saying
its kind: `// NEW(NAME) code:` a code place (every function body, text code `const ...: &str`),
`// NEW(NAME) doc:` a statement in words (the module doc, the component's doc), `// NEW(NAME)
fact:` a fact of the component (`component()`, cases, regions), `// NEW(NAME) test:` a unit
test. Of a reference, what makes it one stays behind: its known answers and the fact `reference`
(the copy is a technique). Then prints what must be written; the parts each port of the node type gives or reads in
the type's other techniques (a technique giving fewer than the others cannot stand in their
place in a graph whose readers read them), by the test `the_parts_of_its_type` of
tests/component.rs (a build of that test where it is not built yet); how the unit test's helper
is imported; and the checks it will meet (`scripts/check.py component NAME`). Nothing outside
the new directory is written; records are made by the check (stage e). `--dry-run`: prints the
plan, writes nothing."""
import os
import pathlib
import re
import subprocess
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


def technique(text):
    """A reference's `text` as a technique's: without its known answers."""
    text = re.sub(r"^mod known;\n+|^ *known: mr_core::known_maker\(.*\),\n", "", text, flags=re.M)
    return text.replace('("is", "reference")', '("is", "technique")')


def renamed(text):
    text = re.sub(rf"(?<![\w]){re.escape(pattern)}(?![\w])", name, text)
    return re.sub(rf"(?<![\w]){re.escape(camel(pattern))}(?=[A-Z_]|\b)", camel(name), text)


MARK = f"// NEW({name})"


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
            what = "doc", "the module doc below: say what this technique is"
        elif re.match(r"(pub(\(crate\))? )?const \w+: &str = ", t):
            what = "code", "code an API reads (WGSL text, or the path of the scalar function): rewrite"
        elif re.match(r"(pub(\(crate\))? )?fn component\(\)", t):
            what = "fact", "the component's ports, knobs, functions and facts: state this technique's (cases, regions, knobs, apis, loss)"
        elif re.match(r"(pub(\(crate\))? )?(const )?fn \w+", t) and not in_test:
            what = "code", "the pattern's code: rewrite, or keep where it is the same"
        elif t.startswith("cases:") or t.startswith("regions:"):
            what = "fact", "a fact of the pattern: true of this technique?"
        elif re.match(r"\.\.Component::new\(", t) and i + 1 < len(lines):
            what = "doc", "the component's doc (next line): say what it does (lossy by design or rounding otherwise than its reference: `loss`)"
        elif t.startswith("fn it_") or (in_test and re.match(r"fn \w+\(\)", t)):
            what = "test", "a unit test of the pattern: keep its form, compare with the reference (crate::same_bits)"
        if what:
            out.append(f"{ind}{MARK} {what[0]}: {what[1]}\n")
            marks.append(what[0])
        out.append(line)
    return "".join(out), marks



def ports():
    """The parts each port of PATTERN's node type gives or reads in the type's techniques, as
    tests/component.rs `the_parts_of_its_type` prints them; or why not."""
    env = {**os.environ, "MR_CHECK_COMPONENT": pattern}
    r = subprocess.run(["cargo", "test", "-q", "--workspace", "--profile", "verify", "--test", "parts_tests", "--",
                        "--ignored", "--exact", "--nocapture", "component::the_parts_of_its_type"],
                       cwd=ROOT, env=env, capture_output=True, text=True)
    lines = [l for l in r.stdout.splitlines() if l.startswith("parts: ")]
    if r.returncode != 0 or not lines:
        return f"(not found: `cargo test --test parts_tests component::the_parts_of_its_type` failed; {(r.stdout + r.stderr)[-300:]})"
    return "\n".join(" " + l.removeprefix("parts: ") for l in lines)



parts = ports()
reference = '("is", "reference")' in (src / "mod.rs").read_text()
files = sorted(p for p in src.rglob("*") if p.is_file() and not (reference and p.name == "known.rs"))
plan = []
for f in files:
    rel = f.relative_to(src)
    text = f.read_text()
    new = renamed(technique(text) if reference else text)
    if f.suffix == ".rs":
        new, marks = marked(new)
        plan.append((rel, marks, text.count("\n")))
    if not dry:
        (dst / rel).parent.mkdir(parents=True, exist_ok=True)
        (dst / rel).write_text(new)

print(f"{'would make' if dry else 'made'} {dst.relative_to(ROOT)}/ from {pattern} ({len(files)} files)")
KINDS_OF_MARK = ("code", "doc", "fact", "test")
for rel, marks, n in plan:
    counted = ", ".join(f"{marks.count(k)} {k}" for k in KINDS_OF_MARK if k in marks)
    print(f" {rel}: {n} lines, {len(marks)} places marked `{MARK} KIND:` ({counted or 'none'})")


print(f"""
The parts of its node type's ports, per technique of the type (`gives`, `carries` an input's
parts; `reads` on inputs): a technique giving fewer parts than the others cannot stand in
their place where a reader reads them (a hit without orientation where shading reads it):
{parts}

The unit test's helper: `use crate::same_bits::{{Made, same_bits}};` (in the test module).

To write, then drop each mark; the code places by
   grep -n 'NEW({name}) code' {dst.relative_to(ROOT)}/
 (the statements in words, facts and unit tests by `doc`, `fact`, `test` for `code`):
 1. the module doc and the component's doc (say `lossy` in it if it is so by design: stage (e)
    then does not call a score below 100 % a finding);
 2. the facts: cases (stepping, contact, crossing: Rules), regions, knobs, apis it has code for;
 3. its scalar code, and its WGSL where {pattern} has WGSL;
 4. its unit test first: its scalar function against its type's reference, bit for bit, over
    a few thousand made inputs with ties (`crate::same_bits`), in seconds.
Checks it will meet, cheapest first, each said with its seconds:
   scripts/check.py component {name}
 (0) clippy, failing on a lint in its directory; (a) its unit tests; (b) the naming rule for its directory, the library's refusals, its state
 reads; (c) its WGSL: directive lines, builtin names at module scope, the grammar; (d) `one`:
 known answers, its check against the reference, the guard; (f) it in the place of each node
 of its type in the shipped graphs, at every placement; (g) the sampled graphs drawing it among
 the first seeds (a few); (e) its records written, a new key
 below 100 % said loudly unless its doc says `lossy`. Then commit; the batch's gate is the
 whole `scripts/check.py clippy test`.""")
