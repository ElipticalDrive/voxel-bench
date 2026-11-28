#!/usr/bin/env python3
"""noise.py SWEEP SWEEP [SWEEP...] [-o FILE] [--top N]

Run-to-run noise per pass: the same plan swept several times on one build (directories written
by sweep.py, e.g. target/sweep/g27-noise-{1,2,3}), read by records.py, each pass's speed (GPU ms
where every sweep measured it, else fps) compared across the sweeps. Prints:

- the spread per pass (max / min - 1 over the sweeps) as percentiles, by speed metric and by
  how fast the pass is (very fast GPU passes are noisier: timer granularity, clocks ramping);
- the noisiest passes, with the machine's conditions that differ between their fastest and
  slowest sweep (GPU clock, performance state, power, mains, CPU clock);
- jumps near 2x (ratio between 1.8 and 2.2): the signature of the cluster G22 once saw;
- the median ratio of each sweep to the first (a shift of the whole machine).

-o writes {pass key: spread} as JSON (keys as `guard.py` builds them), for thresholds per pass.
Exit 2 when fewer than two sweeps share a pass.
"""
import argparse, json, os, statistics as st, sys

sys.path.insert(0, os.path.dirname(__file__))
from records import load_all

CONDITIONS = (('gpu_sm_mhz', 'GPU MHz'), ('gpu_pstate', 'P'), ('gpu_power_w', 'W'), ('on_ac', 'mains'), ('cpu_mhz', 'CPU MHz'))


def pct(v, p):
    v = sorted(v)
    return v[min(len(v) - 1, int(round(p / 100 * (len(v) - 1))))]


def speed(recs):
    """(metric, time-like value per sweep: higher is slower) or None."""
    if all(r['metrics'].get('gpu_ms') for r in recs):
        return 'gpu_ms', [r['metrics']['gpu_ms'] for r in recs]
    if all(r['metrics'].get('fps') for r in recs):
        return 'fps', [1000 / r['metrics']['fps'] for r in recs]
    return None


def differ(a, b):
    ma, mb = a['metrics'], b['metrics']
    d = [f'{label} {ma[f]:g} -> {mb[f]:g}' for f, label in CONDITIONS
         if ma.get(f) is not None and mb.get(f) is not None and abs(mb[f] - ma[f]) > 0.1 * max(abs(ma[f]), 1)]
    return f'  [{"; ".join(d)}]' if d else ''


def bucket(metric, fastest):
    if metric == 'fps':
        return 'cpu (fps)'
    for lim, name in ((0.5, 'gpu < 0.5 ms'), (2, 'gpu 0.5-2 ms'), (8, 'gpu 2-8 ms')):
        if fastest < lim:
            return name
    return 'gpu >= 8 ms'


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[1], formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('sweeps', nargs='+')
    ap.add_argument('-o', help='write {pass key: spread} as JSON')
    ap.add_argument('--top', type=int, default=15)
    a = ap.parse_args()
    loaded = []
    for d in a.sweeps:
        recs, _, _ = load_all(d)
        loaded.append({k: v[-1] for k, v in recs.items() if not v[-1].get('error')})
    common = set.intersection(*(set(s) for s in loaded))
    if len(loaded) < 2 or not common:
        print('fewer than two sweeps share a pass')
        return 2
    print(f'{len(loaded)} sweeps, {len(common)} passes in all of them')
    rows, unmeasured = [], 0
    for k in common:
        recs = [s[k] for s in loaded]
        sp = speed(recs)
        if not sp:
            unmeasured += 1
            continue
        metric, v = sp
        lo, hi = v.index(min(v)), v.index(max(v))
        rows.append((max(v) / min(v) - 1, k, metric, v, recs[lo], recs[hi], lo, hi))
    if unmeasured:
        print(f'{unmeasured} passes without speed in every sweep (left out)')
    print('\nspread per pass (max/min - 1 over the sweeps)        n     p50     p90     p95     p99     max')
    groups = {}
    for r in rows:
        groups.setdefault('all', []).append(r[0])
        groups.setdefault(bucket(r[2], min(r[3])), []).append(r[0])
    for name in ['all', 'gpu < 0.5 ms', 'gpu 0.5-2 ms', 'gpu 2-8 ms', 'gpu >= 8 ms', 'cpu (fps)']:
        v = groups.get(name)
        if v:
            print(f'  {name:48s} {len(v):5d} ' + ' '.join(f'{100 * pct(v, p):6.1f}%' for p in (50, 90, 95, 99, 100)))
    print(f'\nnoisiest {a.top} (spread, metric per sweep, fastest -> slowest sweep conditions)')
    for s, k, metric, v, rlo, rhi, lo, hi in sorted(rows, key=lambda r: -r[0])[:a.top]:
        vals = ' '.join(f'{x:.3f}' for x in v)
        unit = 'GPU ms' if metric == 'gpu_ms' else 'ms/frame'
        print(f'  {100 * s:6.1f}%  {unit} {vals}  {k[0]} {k[1]} {rlo["label"]}  (#{lo + 1} -> #{hi + 1}){differ(rlo, rhi)}')
    twos = [r for r in rows if 0.8 <= r[0] <= 1.2]
    print(f'\njumps near 2x (1.8-2.2): {len(twos)}')
    for s, k, metric, v, rlo, rhi, lo, hi in twos[:a.top]:
        print(f'  {1 + s:.2f}x  {k[1]} {rlo["label"]}{differ(rlo, rhi)}')
    print('\nmedian ratio to sweep #1 (above 1 is slower)')
    for i in range(1, len(loaded)):
        rs = [r[3][i] / r[3][0] for r in rows]
        print(f'  #{i + 1}: {st.median(rs):.3f}  ({len(rs)} passes)')
    if a.o:
        with open(a.o, 'w') as f:
            json.dump({json.dumps(r[1]): round(r[0], 4) for r in sorted(rows, key=lambda r: r[1])}, f, indent=0)
        print(f'\nwrote {a.o}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
