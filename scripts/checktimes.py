#!/usr/bin/env python3
"""How long each test binary takes, kept run by run, so that a check growing slow is seen the
run it happens and not when somebody wonders where an hour went.

`check.py` calls `note` for every test binary it ran and prints what `slow` returns. Alone:

    scripts/checktimes.py            every binary: runs, first, usual, last (the slowest first)
    scripts/checktimes.py NAME       the runs of one binary, newest last

The history is `target/check-times.tsv` (this machine's; a line per binary per run: time, name,
seconds, status, the tests libtest reported as running for over 60 seconds). No history (a
fresh tree, CI) leaves the absolute bounds alone.
"""
import pathlib
import re
import statistics
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
HISTORY = ROOT / "target" / "check-times.tsv"

# A binary is reported when it took over NOTICE seconds and over GROWN times its usual time (the
# median of its last USUAL passing runs), or over LONG seconds whatever its history: nothing that
# long passes unseen.
NOTICE = 120
GROWN = 1.5
USUAL = 5
LONG = 600


def over_a_minute(text):
    """The tests libtest said were running for over 60 seconds, from a binary's log."""
    return sorted(set(re.findall(r"^test (\S+) has been running for over 60 seconds", text, re.M)))


def runs(path=None):
    """The history: {name: [(time, seconds, status, [tests])]}, oldest first."""
    path = path or HISTORY
    out = {}
    if path.exists():
        for line in path.read_text().splitlines():
            f = line.split("\t")
            if len(f) == 5:
                out.setdefault(f[1], []).append((f[0], float(f[2]), f[3], f[4].split(",") if f[4] else []))
    return out


def usual(history):
    """The median seconds of a binary's last passing runs, or None without any."""
    ok = [s for _, s, status, _ in history if status == "ok"][-USUAL:]
    return statistics.median(ok) if ok else None


def note(name, seconds, ok, text, path=None):
    """Records one run of a binary; returns the line to print if it was slow, else None."""
    path = path or HISTORY
    before = usual(runs(path).get(name, []))
    long = over_a_minute(text)
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "a") as f:
        f.write(f"{time.strftime('%Y-%m-%d %H:%M')}\t{name}\t{seconds:.0f}\t{'ok' if ok else 'failed'}\t{','.join(long)}\n")
    return slow(name, seconds, before, long)


def slow(name, seconds, before, long):
    grown = before is not None and seconds > NOTICE and seconds > GROWN * before
    if not grown and seconds <= LONG:
        return None
    was = f"usual {before:.0f} s" if before is not None else "no earlier run"
    tests = f"; over 60 s: {' '.join(long)}" if long else ""
    return f"{name}: {seconds:.0f} s ({was}){tests}"


def table(history):
    rows = []
    for name, h in history.items():
        u = usual(h[:-1]) if len(h) > 1 else None
        rows.append((h[-1][1], name, len(h), h[0][1], u, h[-1][3]))
    lines = [f"{'binary':<28}{'runs':>5}{'first':>8}{'usual':>8}{'last':>8}  over 60 s in the last run"]
    for last, name, n, first, u, long in sorted(rows, reverse=True):
        lines.append(f"{name:<28}{n:>5}{first:>8.0f}{(f'{u:.0f}' if u is not None else '-'):>8}{last:>8.0f}  {' '.join(long)}")
    return "\n".join(lines)


if __name__ == "__main__":
    h = runs()
    if len(sys.argv) > 1:
        for when, s, status, long in h.get(sys.argv[1], []):
            print(f"{when}  {s:>6.0f} s  {status}  {' '.join(long)}")
    else:
        print(table(h) if h else f"no history yet ({HISTORY.relative_to(ROOT)}): run scripts/check.py test")
