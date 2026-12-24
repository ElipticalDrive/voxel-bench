#!/usr/bin/env python3
"""What one added part costs, and whether that cost grows with the parts already there.

  scripts/cost.py [BASE [HEAD]] [--workers PREFIX...] [--build] [--no-record]

Parts (directories of crates/mr-parts/{components,nodes,edges,apis,worlds} holding mod.rs) added
from BASE to HEAD (BASE: the commit of the last row of records/cost.tsv, else the last tag, else
the root; said). A table gives per added part: lines inside its directory, lines outside it naming
it (added plus removed, records and the added parts' directories left out), lines and bytes of its
records, its tests (`#[test]` inside, functions named after it in crates/*/tests). Then one line
per cost: its total, per added component (a library cost: per part), that value in the first and
the last earlier row that has it, the factor against each, and GROWS. Also counted: other lines
added outside the added parts, keys of the added components' records (the distinct first fields;
they stand for the checked cases), lines changed in records of parts not added (expected 0, the
files named otherwise), `#[test]` lines added by the diff, and with --workers the rows of
.agent/sub/ledger.tsv whose name starts with a PREFIX (minutes, tokens, usd).
--build (minutes; HEAD checked out and the tree clean): generated source (OUT_DIR), rebuild of
mr_parts after a one-line edit in the newest added component (least of 3, undone after), rustc's
peak memory, `check.py component NAME` of it in user CPU seconds, and that check's stages. A
machine .agent/bin/quiet refuses is said, the row marked, and a marked row's times and memory are
never compared. All else is read from git.
A row per HEAD is appended to records/cost.tsv (--no-record: not). A counted cost GROWS past
10 %, a time or memory past 30 %, against the first or the last earlier row (a cost per part: only
while the parts grew); any GROWS exits 1. A value not measured is `-`."""
import fcntl
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FILE = ROOT / "records" / "cost.tsv"
PARTS = "crates/mr-parts"
KINDS = ("components", "nodes", "edges", "apis", "worlds")
STATIC, NOISE = 1.10, 1.30  # a counted cost is said to grow past 10 %, a time or memory past 30 %
COLUMNS = ("date commit parts added in_per out_per rec_lines_per rec_bytes_per tests_per lib_lines "
           "rec_lines gen_bytes build_s rss_mb check_s other_out_per other_lines_per keys_per "
           "rec_other tests_added_per w_min_per w_in_per w_cached_per w_out_per usd_per quiet").split()
# (column, what a row's value is divided by, limit) of each cost held against earlier rows.
COSTS = [("in_per", None, STATIC), ("out_per", None, STATIC), ("other_out_per", None, STATIC),
         ("other_lines_per", None, STATIC), ("keys_per", None, STATIC),
         ("rec_bytes_per", None, STATIC), ("rec_lines_per", None, STATIC), ("rec_other", None, None),
         ("tests_per", None, STATIC), ("tests_added_per", None, STATIC),
         ("w_min_per", None, NOISE), ("w_in_per", None, STATIC), ("w_cached_per", None, STATIC),
         ("w_out_per", None, STATIC), ("usd_per", None, STATIC), ("lib_lines", "parts", STATIC),
         ("rec_lines", "parts", STATIC), ("gen_bytes", "parts", STATIC), ("build_s", None, NOISE),
         ("build_s", "parts", NOISE), ("rss_mb", None, NOISE), ("rss_mb", "parts", NOISE),
         ("check_s", None, NOISE)]
TIMED = ("build_s", "rss_mb", "check_s")  # not compared where a row is marked not quiet
LEDGER = ROOT / ".agent/sub/ledger.tsv"
TIMES = ROOT / "target/check-times.tsv"
def git(*a, check=True):
    return subprocess.run(["git", *a], cwd=ROOT, capture_output=True, text=True, errors="replace", check=check).stdout


def lines_in(rev, *paths):
    """Lines of the files of `paths` at `rev`."""
    return sum(int(l.rsplit(":", 1)[1]) for l in git("grep", "-c", "", rev, "--", *paths, check=False).split())


def parts_at(rev):
    found = (re.fullmatch(rf"{PARTS}/({'|'.join(KINDS)})/(\w+)/mod\.rs", p) for p in git("ls-tree", "-r", "--name-only", rev, "--", PARTS).split())
    return {(m[1], m[2]) for m in found if m}


def record_keys(rev, paths):
    """The distinct first fields of record files at `rev` (comments, indented lines and the
    fuzz record's `next` left out)."""
    keys = set()
    for p in paths:
        for l in git("show", f"{rev}:{p}").splitlines():
            if l and not l[0].isspace() and l[0] != "#" and l.split("\t")[0] != "next":
                keys.add(l.split("\t")[0])
    return len(keys)


def measure(base, head):
    """The static counts for the parts added from base to head, and the per-part lines."""
    now, before = parts_at(head), parts_at(base)
    added = sorted(now - before)
    dirs = {name: f"{PARTS}/{k}/{name}/" for k, name in added}
    inside = tuple(dirs.values())
    patch = git("diff", "-U0", base, head, "--", ".", ":!records").splitlines()
    outside, path, other, tests_added = {n: 0 for _, n in added}, "", 0, 0
    for l in patch:
        if l.startswith("+++ "):
            path = l[6:]
        elif l[:1] in "+-" and not l.startswith(("---", "+++")):
            tests_added += bool(re.match(r"\+\s*#\[test\]", l))
            if path.startswith(inside):
                continue
            named = [n for n in outside if re.search(rf"\b{n}\b", l)]
            for n in named:
                outside[n] += 1
            other += l[0] == "+" and not named
    records = git("ls-tree", "-r", "--name-only", head, "--", "records").split()
    rows = []
    for k, name in added:
        recs = [p for p in records if p.endswith(f"/{name}.txt")]
        rec_b = sum(int(git("cat-file", "-s", f"{head}:{r}")) for r in recs)
        tests = len(re.findall(r"#\[test\]", _grep(head, r"#\[test\]", dirs[name])))
        tests += len(_grep(head, rf"^\s*(async )?fn \w*{name}\w*\(", "crates/*/tests/*.rs").splitlines())
        rows.append((name, lines_in(head, dirs[name]), outside[name], lines_in(head, *recs) if recs else 0,
                     rec_b, tests, k, record_keys(head, recs)))
    # Lines changed in the record files of parts that were not added.
    changed = {}
    for l in git("diff", "--numstat", "--no-renames", base, head, "--", "records/*/*.txt").splitlines():
        plus, minus, path = l.split("\t")
        if pathlib.Path(path).stem not in dirs:
            changed[path] = int(plus) + int(minus)
    return now, added, rows, {"other": other, "tests_added": tests_added, "records": changed}


def workers(prefixes):
    """(rows summed, rows holding no tokens, {column: total}) of the ledger's rows whose name
    starts with a prefix, or None without prefixes or the file."""
    if not prefixes or not LEDGER.exists():
        return None
    head, *lines = LEDGER.read_text().splitlines()
    rows = [dict(zip(head.split("\t"), l.split("\t"))) for l in lines]
    rows = [r for r in rows if r["name"].startswith(tuple(prefixes))]
    empty = sum(all(int(r[c]) == 0 for c in ("in", "cached", "out")) for r in rows)
    sums = {f"w_{c}_per" if c != "usd" else "usd_per": sum(float(r[c]) for r in rows)
            for c in ("min", "in", "cached", "out", "usd")}
    return len(rows), empty, sums


def _grep(rev, pat, path):
    return git("grep", "-h", "-E", pat, rev, "--", path, check=False)


def run_user(cmd):  # (status, user CPU seconds, peak MB) of a command and what it ran
    p = subprocess.Popen(cmd, cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, w, use = os.wait4(p.pid, 0)
    return os.waitstatus_to_exitcode(w), use.ru_utime, use.ru_maxrss / 1024


def newest(head, names):
    """The component of `names` whose adding commit is last."""
    log = git("log", "--topo-order", "--no-renames", "--diff-filter=A", "--name-only", "--format=", head,
              "--", f"{PARTS}/components/*/mod.rs")
    return next(n for n in (p.split("/")[-2] for p in log.split()) if n in names)


def not_quiet():
    """Why the machine is not fit for timing ("" when it is, None without the tool)."""
    tool = ROOT / ".agent/bin/quiet"
    if not tool.exists():
        return None
    r = subprocess.run([str(tool), "-q"], capture_output=True, text=True)
    return "" if r.returncode == 0 else "; ".join((r.stdout + r.stderr).split("\n")).strip("; ")


def built(newest):
    """(generated bytes, least user s of 3 rebuilds after a one-line edit in component `newest`'s
    file (undone, also on failure), its peak MB, check s or None where it failed, quiet mark)."""
    lock = open(pathlib.Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp") / "mr-check-build.lock", "w")
    fcntl.flock(lock, fcntl.LOCK_EX)
    why = not_quiet()
    if why:
        print(f"NOT QUIET: {why}")
    mod = ROOT / PARTS / "components" / newest / "mod.rs"
    orig, runs = mod.read_bytes(), []
    try:
        for i in range(3):
            mod.write_bytes(orig + f"\npub fn cost_probe_{i}() -> u32 {{ {i + 7} }}\n".encode())
            s, user, mb = run_user(["cargo", "build", "-q", "-p", "mr-parts", "--profile", "verify"])
            s and sys.exit("cost: the build failed")
            runs.append((user, mb))
    finally:
        mod.write_bytes(orig)
        fcntl.flock(lock, fcntl.LOCK_UN)
    print("rebuilds (user s, MB):", " ".join(f"{u:.1f}/{m:.0f}" for u, m in runs), f"load {os.getloadavg()[0]:.0f}")
    user, mb = min(runs)
    outs = sorted((ROOT / "target/verify/build/mr-parts").glob("*/out/parts.rs"), key=lambda p: p.stat().st_mtime)
    gen = sum(f.stat().st_size for f in outs[-1].parent.rglob("*") if f.is_file()) if outs else 0
    seen = len(TIMES.read_text().splitlines()) if TIMES.exists() else 0
    s, check, _ = run_user([str(ROOT / "scripts/check.py"), "component", newest, "--no-record"])
    for l in TIMES.read_text().splitlines()[seen:] if TIMES.exists() else []:
        f = l.split("\t")
        if f[1].startswith(f"component {newest} "):
            print(f"  stage {f[1].removeprefix(f'component {newest} ')}: {f[2]} s {f[3]}")
    if s:
        print(f"cost: check.py component {newest} FAILED: its time is not recorded")
    mark = "-" if why is None else "loaded" if why else "quiet"
    return gen, user, mb, None if s else check, mark


def table():
    lines = FILE.read_text().splitlines() if FILE.exists() else []
    return [dict(zip(COLUMNS, l.split("\t"))) for l in lines if l[:1] not in ("", "#")]


def num(r, c):
    return float(r[c]) if r.get(c, "-") not in ("-", "") else None


def held(row, earlier):
    """Each cost of COSTS that `row` measured, held against the first and the last row of
    `earlier` that has it: (name, value, [first, last], [factor, factor], grows)."""
    out = []
    for col, per, limit in COSTS:
        def value(r):
            a, b = num(r, col), num(r, per) if per else 1
            return a / b if a is not None and b else None
        v = value(row)
        if v is None:
            continue
        have = [r for r in earlier if value(r) is not None
                and not (col in TIMED and r.get("quiet") == "loaded")]
        ends = [have[0], have[-1]] if have else [None, None]
        was = [value(r) if r else None for r in ends]
        compared = limit is not None and not (col in TIMED and row.get("quiet") == "loaded")
        factors = [v / a if compared and a else None for a in was]
        grows = any(f is not None and f > limit and (per is None or num(row, "parts") > num(r, "parts"))
                    for f, r in zip(factors, ends))
        out.append((col + (f"/{per[:-1]}" if per else ""), v, was, factors, grows))
    return out


def main(args):
    build, record, prefixes, revs = False, True, [], []
    taking = False
    for a in args:
        if a == "--workers":
            taking = True
        elif a == "--build":
            build, taking = True, False
        elif a == "--no-record":
            record, taking = False, False
        elif a.startswith("-"):
            sys.exit(__doc__)
        else:
            (prefixes if taking else revs).append(a)
    if len(revs) > 2:
        sys.exit(__doc__)
    head = git("rev-parse", "--short=8", revs[1] if len(revs) > 1 else "HEAD").strip()
    if build:
        if head != git("rev-parse", "--short=8", "HEAD").strip():
            sys.exit(f"cost: --build measures the working tree: check out {head} first")
        if git("status", "--porcelain").strip():
            sys.exit("cost: --build refuses a tree that is not clean")
    rows = table()
    tag = git("describe", "--tags", "--abbrev=0", head, check=False).strip()
    base, why = ((git("rev-parse", "--short=8", revs[0]).strip(), "given") if revs
                 else (rows[-1]["commit"], "the last recorded row") if rows
                 else (tag, "the last tag") if tag
                 else (git("rev-list", "--max-parents=0", head).split()[0][:8], "the root"))
    print(f"cost: {base}..{head} (BASE: {why})")
    now, added, per, diff = measure(base, head)
    print(f"{'part':<26}{'inside':>8}{'outside':>9}{'rec lines':>10}{'rec bytes':>10}{'tests':>6}")
    for p in per:
        print(f"{p[0] + ('' if p[6] == 'components' else ' (' + p[6] + ')'):<26}{p[1]:>8}{p[2]:>9}{p[3]:>10}{p[4]:>10}{p[5]:>6}")
    comps = [p for p in per if p[6] == "components"]
    others = [p for p in per if p[6] != "components"]
    n = len(comps)
    # Totals over the added components, by column.
    totals = {c: sum(p[i] for p in comps) for c, i in
              (("in_per", 1), ("out_per", 2), ("rec_lines_per", 3), ("rec_bytes_per", 4), ("tests_per", 5),
               ("keys_per", 7))}
    totals["other_lines_per"] = diff["other"]
    totals["tests_added_per"] = diff["tests_added"]
    totals["rec_other"] = sum(diff["records"].values())
    ledger = workers(prefixes)
    if ledger:
        totals.update(ledger[2])
    lib = lines_in(head, *[f"{PARTS}/{k}" for k in KINDS])
    rec = lines_in(head, "records", ":!records/cost.tsv")
    every = {m for k, m in (added or now) if k == "components"} or {m for k, m in now if k == "components"}
    gen, bs, mb, chk, mark = built(newest(head, every)) if build else (None,) * 4 + ("-",)
    f = lambda v, d=0: "-" if v is None else f"{v:.{d}f}"
    row = dict.fromkeys(COLUMNS, "-")
    row.update(date=git("show", "-s", "--format=%cs", head).strip(), commit=head, parts=str(len(now)),
               added=str(len(per)), lib_lines=str(lib), rec_lines=str(rec), gen_bytes=f(gen),
               build_s=f(bs, 1), rss_mb=f(mb), check_s=f(chk, 1), quiet=mark)
    for c, t in totals.items():
        if c == "rec_other":
            row[c] = str(t)
        elif n:
            row[c] = f(t / n, 0 if c in ("rec_bytes_per", "w_in_per", "w_cached_per", "w_out_per") else
                       2 if c == "usd_per" else 1)
    if others:
        totals["other_out_per"] = sum(p[2] for p in others)
        row["other_out_per"] = f(totals["other_out_per"] / len(others), 1)
    totals.update(lib_lines=lib, rec_lines=rec, gen_bytes=gen, build_s=bs, rss_mb=mb, check_s=chk)
    print(f"\nlibrary at {head}: {len(now)} parts; added: {n} components, {len(others)} others"
          + ("" if build else " (no --build: build columns not measured)"))
    for path, lines in diff["records"].items():
        print(f"records of a part not added changed: {path} ({lines} lines)")
    if ledger:
        print(f"workers {' '.join(prefixes)}: {ledger[0]} ledger rows summed, {ledger[1]} of them hold 0 tokens")
    else:
        print("workers: - (no --workers, or no ledger)")
    recorded = next((i for i, r in enumerate(rows) if r["commit"] == head), len(rows))
    g = lambda v: "-" if v is None else f"{v:.0f}" if abs(v) >= 1000 else f"{v:.4g}"
    print("Record keys (keys_per) stand for the checked cases.")
    print(f"{'COST':<21}{'total':>11}{'per added (lib: part)':>23}{'first recorded':>16}{'last recorded':>15}  factor first/last")
    lines = held(row, rows[:recorded])
    have = {name for name, *_ in lines}
    for col, per_part, _ in COSTS:
        name = col + (f"/{per_part[:-1]}" if per_part else "")
        total = totals.get(col)
        found = next((x for x in lines if x[0] == name), None)
        if not found:
            print(f"{name:<21}{g(total):>11}{'-':>23}")
            continue
        _, v, was, factors, grows = found
        if col == "rec_other":  # expected 0, so held against nothing
            each, was = v / n if n else None, [None, None]
        else:
            each = None if per_part is None and col in ("build_s", "rss_mb") else v
        shown = "/".join("-" if x is None else f"x{x:.2f}" for x in factors)
        print(f"{name:<21}{g(total):>11}{g(each):>23}{g(was[0]):>16}{g(was[1]):>15}  {shown}{'  GROWS' if grows else ''}")
    if not recorded:
        print("no earlier row to hold it against")
    if record and (not rows or rows[-1] != row):
        FILE.parent.mkdir(exist_ok=True)
        text = FILE.read_text().splitlines() if FILE.exists() else []
        header = "# " + "\t".join(COLUMNS)
        text = [header] + [l for l in text if not l.startswith("# date")]
        FILE.write_text("\n".join(text + ["\t".join(row[c] for c in COLUMNS)]) + "\n")
    return int(any(x[4] for x in lines))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
