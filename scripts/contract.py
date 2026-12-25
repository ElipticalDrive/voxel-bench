#!/usr/bin/env python3
"""The contract of a kind of thing, printed: what one must keep, and what holds it to that.

  scripts/contract.py              the kinds, each with the type declaring one and its promises counted
  scripts/contract.py KIND...      each printed: what its type declares, then every promise (the
                                   rule's text, as `spec.py ID` prints it, or its own words), who
                                   keeps it and what holds it
  scripts/contract.py --unheld     the promises nothing holds, then the ids of the specification's
                                   rules no promise cites

Read as text from the tables (`crates/*/tests/contract.rs`), whose tests hold that they are true
(`check.py test contract`). It states nothing itself."""
import pathlib
import re
import sys

import spec

ROOT = spec.ROOT
TABLE = re.compile(r"^const [A-Z_]+: Kind = Kind \{\n(.*?)^\};", re.M | re.S)
STRING = r'"((?:[^"\\]|\\.)*)"'
PROMISE = re.compile(r"^        (rule|says)\(\s*" + STRING + r",\s*(\w+),\s*(\w+)", re.M | re.S)
KEEPS = {"Author": "whoever writes one", "Program": "whoever writes a program", "Core": "the core"}
HOLDS = {
    "Type": "the compiler, by `{}`", "Build": "the build, which stops saying \"{}\"",
    "Test": "the test `{}`", "Walk": "a walk over every one, in the table",
    "Review": "review alone", "Nothing": "NOTHING", "Untrue": "NOTHING: the code does not keep it",
}


def words(string):
    """A Rust string literal's text."""
    return re.sub(r"\\\n\s*", "", string).replace('\\"', '"')


def kinds():
    """Every kind of the tables: (name, type, promises), a promise (rule, words, by, holder, how)."""
    found = []
    for table in sorted(ROOT.glob("crates/*/tests/contract.rs")):
        for body in TABLE.findall(table.read_text()):
            field = {f: words(re.search(rf"^    {f}: " + STRING, body, re.M).group(1)) for f in ("name", "ty")}
            at = list(PROMISE.finditer(body))
            promises = []
            for m, end in zip(at, [m.start() for m in at[1:]] + [len(body)]):
                said, text, by, held = m.groups()
                rest = body[m.end():end]
                if held == "Refusal":
                    who, when = (re.search(p, rest).group(1) for p in (r'by: "([^"]*)"', r"when: (\w+)"))
                    how = f"the refusal of `{who}`, as it is {when.lower()}"
                else:
                    named = re.match(r"\(\s*" + STRING, rest)
                    how = HOLDS[held].format(words(named.group(1)) if named else "")
                promises.append((text if said == "rule" else "", "" if said == "rule" else words(text), by, held, how))
            # One the reading above misses would be unsaid: each stands at the start of a line.
            assert len(promises) == len(re.findall(r"\b(?:rule|says)\(\s*\"", body)), field["name"]
            found.append((field["name"], field["ty"], promises))
    return found


def rules():
    """The specification's rules: id -> its text."""
    found = {}
    for _, _, raw, bare in spec.statements(spec.SPEC.read_text()):
        if m := spec.RULE.match(bare):
            found[m.group(1)] = raw
    return found


def declared(path):
    """What the type at `path` declares, as its source says: its doc, then its members, each with
    the first sentence of its own."""
    crate, *_, last = path.split("::")
    holder = path.split("::")[-2]
    name, member = (holder, last) if holder[0].isupper() else (last, None)
    # Of several types of one name, that of the module the path names.
    files = sorted((ROOT / "crates" / crate.replace("_", "-") / "src").rglob("*.rs"))
    for file in sorted(files, key=lambda f: f.stem not in path.split("::")):
        lines = file.read_text().splitlines()
        for i, line in enumerate(lines):
            if not re.match(rf"\s*pub (struct|enum|trait|type|const|static) {name}\b", line):
                continue
            doc = lambda k: comment(lines, k)
            out = [f"{line.strip()} ({file.relative_to(ROOT)}:{i + 1})", *(f"  {d}" for d in doc(i))]
            end = next((k for k in range(i, len(lines)) if lines[k].startswith("}")), i)
            for k in range(i + 1, end):
                m = re.match(r"    (?:pub (?!fn)|fn )?(\w+)\s*[:({,]", lines[k])
                if m and (member in (None, m.group(1))) and not lines[k].startswith("    //"):
                    out.append(f"  - {lines[k].strip().rstrip(',{ ')}: {first(' '.join(doc(k)))}")
            return out
    return [path]


def comment(lines, k):
    """The doc comment above line `k`, attributes passed over."""
    out = []
    while k > 0 and re.match(r"\s*(///|#\[)", lines[k - 1]):
        k -= 1
        if "///" in lines[k]:
            out.insert(0, lines[k].split("///", 1)[1].strip())
    return out


def first(text):
    """The first sentence of `text`."""
    return re.split(r"(?<=\.)\s", text, maxsplit=1)[0]


def main():
    args, all_kinds, text = sys.argv[1:], kinds(), rules()
    if args == ["--unheld"]:
        cited = set()
        for name, _, promises in all_kinds:
            for rule, says, _, held, how in promises:
                cited.add(rule)
                if held in ("Nothing", "Untrue"):
                    print(f"{name}: {f'{rule}: ' + first(' '.join(text[rule].split())) if rule else says}: {how}")
        free = [r for r in text if r not in cited]
        for r in free:
            print(" ".join(text[r].split())[:160])
        print(f"contract: {len(free)} of {len(text)} rules cited by no promise")
        return 0
    if not args:
        for name, ty, promises in all_kinds:
            loose = sum(p[3] in ("Nothing", "Untrue") for p in promises)
            print(f"{name:20} {ty:40} promises: {len(promises)}, held by nothing: {loose}")
        return 0
    for a in args:
        found = [k for k in all_kinds if k[0] == a]
        if not found:
            print(f"no kind `{a}` (the kinds: {', '.join(k[0] for k in all_kinds)})")
            return 1
        name, ty, promises = found[0]
        print(f"# {name}\n")
        print("\n".join(declared(ty)) + "\n")
        for rule, says, by, _, how in promises:
            print(f"* {text.get(rule, rule) if rule else says}\n    kept by {KEEPS[by]}; held by {how}")
        print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
