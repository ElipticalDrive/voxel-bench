#!/usr/bin/env python3
"""What a program builds is a `BuiltStructure`, not a `Graph`: the rename over crates/ src/ tests/.

  scripts/rename_built.py           the names in code, code in comments and format strings
  scripts/rename_built.py --words   also the words of comments and messages, outside the editor

Run again it changes nothing. For a branch begun before the rename: run it on the branch, then
rebase. The editor's own `graph` (its canvas's: `Document::graph`, its fields and locals) stays."""
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = "crates/mr-core/src/"
EDITOR = "crates/mr-editor/"
# Renamed by hand: what they call a graph is a program's identity and a renderer's name.
BY_HAND = {CORE + "speed.rs", CORE + "requested.rs"}
# Methods named `graph` that are not a program's: made anew by a check or a test.
OWN_METHOD = {CORE + "check.rs", "crates/mr-parts/edges/voxel_volume/linked.rs"}
# Where the methods giving what a program built are defined.
BUILDERS = {CORE + "structure.rs", "crates/mr-parts/src/lib.rs", "crates/mr-parts/src/chain.rs"}
EXACT = {
    "Graph": "BuiltStructure", "GRAPH": "RENDERER", "GRAPHS": "RENDERERS", "start_graph": "start_built",
    "graph_with": "built_with", "graph_in": "built_in", "graph_out": "built_out", "graphless": "without",
}
# The editor's uses of the names of mr_core, mr_parts and mr_testing.
IN_EDITOR = [
    (r"\bGraph\b", "BuiltStructure"), (r"(?<![.\w])graph::(?=[{\w])", "structure::"),
    (r"\bstart_graph\b", "start_built"), (r"\bp\.graph_with\(", "p.built_with("),
    (r"\bp\.graph\(\)", "p.built()"), (r"\b(reported|here|traced|made)\.graph\b(?!\()", r"\1.structure"),
    (r"\bReported \{ graph:", "Reported { structure:"),
]
IN_EDITOR_TESTS = [
    (r"(?<![.\w])(?<!fn )graph\(", "structure("), (r"\bmr_testing::graph\b", "mr_testing::structure"),
    (r"(\buse mr_testing::\{[^}]*?)\bgraph\b", r"\1structure"),
]
TOKEN = re.compile(
    r"""(?P<comment>//[^\n]*|/\*.*?\*/)|(?P<string>b?r(?P<h>\#*)".*?"(?P=h)|b?"(?:[^"\\]|\\.)*")|b?'(?:[^'\\\n]|\\[^\n][^'\n]*)'|[^/"'br]+|.""",
    re.S,
)


def code(path, text):
    """`text`, Rust, renamed."""
    if path.startswith(EDITOR):
        for a, b in IN_EDITOR + (IN_EDITOR_TESTS if "/tests/" in path else []):
            text = re.sub(a, b, text)
        return text
    if path in BY_HAND:
        return text
    if path not in OWN_METHOD:
        text = re.sub(r"\.graph\(", ".built(", text)
    if path in BUILDERS:
        text = re.sub(r"\bfn graph\(&self", "fn built(&self", text)

    def word(m):
        if m[0] in EXACT:
            return EXACT[m[0]]
        parts = {"graph": "structure", "graphs": "structures"}
        return "_".join(parts.get(p, p) for p in m[0].split("_"))

    return re.sub(r"\b\w*[gG][rR][aA][pP][hH]\w*\b", word, text)


def comment(path, text, fenced, words):
    """A comment: the code in it renamed, its words too where asked."""
    if fenced:
        return code(path, text)
    text = re.sub(r"`[^`]+`", lambda m: code(path, m[0]), text)
    text = re.sub(r"\bGraph(?=::)|(?<=crate::)Graph\b", "BuiltStructure", text)
    text = re.sub(r"(?<=crate::)graph\b|\bgraph(?=::)", "structure", text)
    return prose(text) if words else text


def prose(text):
    text = re.sub(r"(?<!acyclic )\bgraph(s?)\b", r"structure\1", text)
    return re.sub(r"\bGraph(s?)\b", r"Structure\1", text)


def string(path, text, words):
    if path in BY_HAND:
        return text
    if not path.startswith(EDITOR):
        text = re.sub(r"\{graph(s?)(?=[:}.])", r"{structure\1", text)
        text = text.replace("{graphless}", "{without}")
        text = re.sub(r"(?<=::)graph(?=;)", "structure", text)
        text = re.sub(r"\bGRAPH\b", "RENDERER", text) if path != "src/main.rs" else text
        # The sizes of kept speed records, compared; a file of the retired form.
        if words and "the graph's own size" not in text and ".graph" not in text:
            text = prose(text)
    return text


def items(text):
    """The items of a use list, split at its own level."""
    out, depth, start = [], 0, 0
    for i, c in enumerate(text):
        depth += (c == "{") - (c == "}")
        if c == "," and depth == 0:
            out.append(text[start:i])
            start = i + 1
    return out + [text[start:]]


def named(item):
    """The names `structure::...` brings in."""
    inside = item.strip()[len("structure::"):]
    return [n.strip() for n in (items(inside[1:-1]) if inside.startswith("{") else [inside]) if n.strip()]


def merged(tree):
    """A use tree in which one list names `structure::` once."""
    if "{" not in tree or "//" in tree:
        return tree
    head, rest = tree.split("{", 1)
    inside, tail = rest.rsplit("}", 1)
    all_items = items(inside)
    of = [i for i, t in enumerate(all_items) if t.strip().startswith("structure::")]
    if len(of) > 1:
        names = sorted({n for i in of for n in named(all_items[i])}, key=lambda n: (n[0].islower(), n))
        lead = re.match(r"\s*", all_items[of[0]])[0]
        all_items[of[0]] = f"{lead}structure::{{{', '.join(names)}}}"
        all_items = [t for i, t in enumerate(all_items) if i not in of[1:]]
    return head + "{" + ",".join(all_items) + "}" + tail


def uses(text):
    text = re.sub(r"(?m)^( *(?:pub )?use )([^;]*\bstructure::[^;]*);", lambda m: m[1] + merged(m[2]) + ";", text)
    twice = re.compile(r"(?m)^( *use (?:mr_core|crate)::)(structure::(?:\w+|\{[^{}]*\}));\n\1(structure::(?:\w+|\{[^{}]*\}));")
    while (new := twice.sub(lambda m: m[1] + merged("{" + m[2] + ", " + m[3] + "}")[1:-1] + ";", text)) != text:
        text = new
    return text


LINE = re.compile(r"( *//[/!]? )(.*)")


def wrapped(old, new):
    """`new`, each comment line now past 100 columns broken, what is over put before the next
    line of its paragraph."""
    olds, lines, out = old.split("\n"), new.split("\n"), []
    if len(olds) != len(lines):
        return new
    over = ""
    for i, line in enumerate(lines):
        m = LINE.fullmatch(line)
        if over:
            line = f"{m[1]}{over} {m[2]}"
            m, over = LINE.fullmatch(line), ""
        elif not m or len(olds[i]) > 100:
            out.append(line)
            continue
        if len(line) > 100 and " " in m[2]:
            lead, rest = m[1], m[2]
            room = rest.rfind(" ", 0, 101 - len(lead))
            if room > 0:
                line, over = lead + rest[:room], rest[room + 1:]
                follows = LINE.fullmatch(lines[i + 1]) if i + 1 < len(lines) else None
                if not follows or follows[1] != lead or re.match(r"[-*#|`> ]|\d+\. ", follows[2]):
                    out.append(line)
                    line, over = lead + over, ""
        out.append(line)
    return "\n".join(out)


def renamed(path, text, words):
    out, fenced = [], False
    # Code in one piece between comments and strings, for what looks around a word.
    plain = ""
    for m in TOKEN.finditer(text):
        if m["comment"] is None and m["string"] is None:
            plain += m[0]
            continue
        out.append(code(path, plain))
        plain = ""
        if m["comment"] is None:
            out.append(string(path, m[0], words))
            continue
        fence = re.match(r"//[/!]\s*```", m[0])
        own = words and not path.startswith(EDITOR) and path not in BY_HAND
        out.append(comment(path, m[0], fenced and not fence, own))
        fenced ^= bool(fence)
    out.append(code(path, plain))
    return uses("".join(out))


def moved():
    old, new = ROOT / CORE / "graph.rs", ROOT / CORE / "structure/built.rs"
    if not old.exists():
        return
    subprocess.run(["git", "mv", old, new], cwd=ROOT, check=True)
    lib = ROOT / CORE / "lib.rs"
    text = lib.read_text().replace("pub mod graph;\n", "").replace("pub use graph::Graph;\n", "")
    lib.write_text(text.replace("pub use structure::Structure;", "pub use structure::{BuiltStructure, Structure};"))


def main():
    moved()
    words, changed = "--words" in sys.argv, 0
    listed = subprocess.run(["git", "ls-files", "crates", "src", "tests"], cwd=ROOT, capture_output=True, text=True, check=True)
    for path in listed.stdout.split():
        file = ROOT / path
        if not path.endswith(".rs") or not file.exists() or "/records/" in path:
            continue
        text = file.read_text()
        new = wrapped(text, renamed(path, text, words))
        if new != text:
            file.write_text(new)
            changed += 1
    print(f"{changed} files changed")


if __name__ == "__main__":
    main()
