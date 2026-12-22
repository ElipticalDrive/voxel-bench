#!/usr/bin/env python3
"""Lint of the symbolic form of the target architecture (docs/target-architecture.spec).

  scripts/spec.py            check; prints problems and one line of totals; exit 1 on a problem
  scripts/spec.py ID...      print those rules (e.g. `spec.py G12 Q7`)
  scripts/spec.py symbols    print every declared symbol with the number of times it is used

Checked: every section is a heading of the document (the files of
docs/architecture/, in the order its README.md lists them), in its order, none missing; no file of
the folder is left out of that list; rule ids are unique; every `[ID]` names a rule; every rule has an author (o, p)
and a mode; every word used outside quotes and comments is a keyword, a variable (one or two
characters) or a declared symbol; every declared symbol but an enum and its values is used."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
SPEC = ROOT / "docs/target-architecture.spec"
DOC = ROOT / "docs/architecture"
LISTED = re.compile(r"^- \[[^\]]+\]\(([\w-]+\.md)\)", re.M)
MODES = "is must never may default accept open"
KEYWORDS = set(("all some no one in and or not if then else iff unless when where only true false "
                "sort enum fn rel const " + MODES).split())
RULE = re.compile(r"^([A-Z]{1,2}\d+[a-z]?)\s+(\S+)\s+(\S+)\s")
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
REF = re.compile(r"\[([A-Z]{1,2}\d+[a-z]?)\]")


def bare(line):
    """The line without quoted text and without its comment."""
    out, quoted, i = [], False, 0
    while i < len(line):
        c = line[i]
        if c == '"':
            quoted = not quoted
        elif not quoted and line.startswith("--", i):
            break
        elif not quoted:
            out.append(c)
        i += 1
    return "".join(out)


def statements(text):
    """(line number, section, raw text, bare text) per statement; indented lines continue one."""
    found, section = [], None
    for number, line in enumerate(text.splitlines(), 1):
        if line.startswith("## "):
            section = line[3:].strip()
            found.append([number, section, line, ""])
        elif line.startswith("#") or not line.strip():
            continue
        elif line[0].isspace() and found:
            found[-1][2] += "\n" + line
            found[-1][3] += " " + bare(line)
        elif section is not None:
            found.append([number, section, line, bare(line)])
    return found


def declared(b):
    """The symbols a declaration statement introduces."""
    kind, _, rest = b.partition(" ")
    if kind == "sort":
        return [part.split("<")[0].strip() for part in rest.split(",")]
    if kind == "enum":
        name, _, values = rest.partition("=")
        return [name.strip()] + [m.group(0) for v in values.split("|") if (m := WORD.search(v))]
    if kind in ("fn", "const"):
        return [n.strip() for n in rest.split(":")[0].split(",")]
    if kind == "rel":
        return re.findall(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(", rest)
    return []


def main():
    text = SPEC.read_text()
    found = statements(text)
    files = LISTED.findall((DOC / "README.md").read_text())
    headings = [h[3:].strip() for f in files for h in (DOC / f).read_text().splitlines()
                if h.startswith("## ")]
    problems, symbols, rules, uses, values = [], {}, {}, {}, set()
    for f in sorted(p.name for p in DOC.glob("*.md")):
        if f != "README.md" and f not in files:
            problems.append(f"docs/architecture/{f} is not listed in its README.md")
    sections = [s[1] for s in found if s[2].startswith("## ")]
    own = [s for s in sections if s != "Notation"]
    for s in own:
        if s not in headings:
            problems.append(f"section `{s}` is not a heading of the document")
    if [h for h in headings if h in own] != own:
        problems.append("sections are not in the document's order")
    for h in headings:
        if h not in own and h != "Open questions":
            problems.append(f"the document's section `{h}` is missing")
    for number, section, raw, b in found:
        if raw.startswith("## "):
            continue
        first = b.split(" ", 1)[0]
        if first in ("sort", "enum", "fn", "rel", "const"):
            if first == "enum":
                values.update(declared(b))
            for name in declared(b):
                if name in symbols:
                    problems.append(f"line {number}: `{name}` declared twice (first on line {symbols[name]})")
                symbols.setdefault(name, number)
        elif m := RULE.match(b):
            rule, who, mode = m.groups()
            if rule in rules:
                problems.append(f"line {number}: rule {rule} defined twice")
            rules[rule] = (number, section, raw, who)
            if not re.fullmatch(r"p|o(:\d\d-\d\d)?", who):
                problems.append(f"line {number}: {rule}: author `{who}` is not o, o:MM-DD or p")
            if mode not in MODES.split():
                problems.append(f"line {number}: {rule}: mode `{mode}` is not one of: {MODES}")
        else:
            problems.append(f"line {number}: neither a declaration nor a rule: {raw.splitlines()[0][:60]}")
    for number, section, raw, b in found:
        if raw.startswith("## "):
            continue
        for ref in REF.findall(b):
            if ref not in rules:
                problems.append(f"line {number}: [{ref}] names no rule")
        body = REF.sub(" ", b)
        if m := RULE.match(body):
            body = body[m.end():]
        for word in WORD.findall(body):
            if len(word) <= 2 or word in KEYWORDS:
                continue
            if word not in symbols:
                problems.append(f"line {number}: `{word}` is not declared")
            uses[word] = uses.get(word, 0) + 1
    for name, number in symbols.items():
        if uses.get(name, 0) < 2 and name not in values:  # its own declaration counts once
            problems.append(f"line {number}: `{name}` is declared and never used")

    args = sys.argv[1:]
    if args == ["symbols"]:
        for name in sorted(symbols, key=str.lower):
            print(f"{name:28} line {symbols[name]:4}  used {uses.get(name, 1) - 1}")
        return 0
    if args:
        for a in args:
            if a in rules:
                print(f"[{rules[a][1]}]\n{rules[a][2]}\n")
            else:
                print(f"no rule {a}\n")
        return 0
    for p in dict.fromkeys(problems):
        print(p)
    owner = sum(1 for r in rules.values() if r[3] != "p")
    informal = sum(1 for r in rules.values() if '"' in r[2])
    print(f"spec: {len(rules)} rules ({owner} owner, {len(rules) - owner} proposals; {informal} hold "
          f"quoted prose), {len(symbols)} symbols, {len(own)} sections, {len(dict.fromkeys(problems))} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
