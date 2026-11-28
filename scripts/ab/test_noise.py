"""noise.py over sweeps of one build: the spread per pass, a 2x jump named, the per-pass file.

Run by `scripts/check.py test` (MR_BIN, default the dev build's binary); alone:
`python3 -m unittest discover -s scripts/ab -p 'test_*.py'`.
"""
import json, os, subprocess, sys, tempfile, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from test_records import record, sweep
from test_guard import v7


def noise(*gpu_ms):
    with tempfile.TemporaryDirectory() as d:
        dirs = []
        for i, ms in enumerate(gpu_ms):
            dirs.append(os.path.join(d, f's{i}'))
            sweep(dirs[-1], [v7(record(), gpu_ms=ms)])
        out = os.path.join(d, 'noise.json')
        p = subprocess.run([sys.executable, os.path.join(HERE, 'noise.py'), *dirs, '-o', out], capture_output=True, text=True)
        spread = None
        if os.path.exists(out):
            with open(out) as f:
                spread = json.load(f)
        return p.returncode, p.stdout + p.stderr, spread


class Noise(unittest.TestCase):
    def test_spread_per_pass(self):
        code, out, spread = noise(2.0, 2.1, 2.2)
        self.assertEqual(code, 0, out)
        self.assertIn('3 sweeps, 1 passes in all of them', out)
        self.assertEqual(list(spread.values()), [0.1])
        self.assertIn('jumps near 2x (1.8-2.2): 0', out)

    def test_a_2x_jump_is_named(self):
        code, out, _ = noise(2.0, 4.0)
        self.assertEqual(code, 0, out)
        self.assertIn('jumps near 2x (1.8-2.2): 1', out)

    def test_one_sweep_is_not_enough(self):
        code, out, spread = noise(2.0)
        self.assertEqual(code, 2, out)
        self.assertIsNone(spread)
