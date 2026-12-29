"""Compare fixed and overlapping windows on paired synthetic logs."""
from collections import Counter
from cluster_eval import simulate
from hub_controls import fixture, exe
import json
import subprocess


def compare(shape, cases):
    lines = ''.join(json.dumps(rows) + '\n' for rows, _ in cases)
    for mode in ['--detail', '--staggered']:
        proc = subprocess.run([exe, mode], input=lines, text=True,
                              capture_output=True, check=True)
        counts = Counter()
        for (_, truth), line in zip(cases, proc.stdout.splitlines(), strict=True):
            for target, signal in zip(truth, json.loads(line), strict=True):
                counts[target, signal] += 1
        print(shape, mode, len(cases), dict(counts))


for name in ['ring', 'mixed', 'clean', 'maker', 'balanced']:
    planted = name in ['ring', 'mixed']
    cases = []
    for seed in range(900, 940):
        for size in ([3, 5, 10] if planted else [0]):
            for outside in ([0, 25, 50] if planted else [0]):
                rows, truth = simulate(size, 1 if planted else 0, outside, seed, name)
                # Center each log on the UTC boundary.
                for row in rows:
                    row['timestamp'] -= 30
                cases.append((rows, truth))
    compare(name, cases)

for name in ['dealer', 'cross', 'cycle']:
    cases = []
    for size in [3, 4, 5, 6]:
        for seed in range(950, 975):
            rows = fixture(seed, size, name)
            for row in rows:
                row['timestamp'] -= 1800
            cases.append((rows, [name == 'cycle'] * len(rows)))
    compare(name, cases)
