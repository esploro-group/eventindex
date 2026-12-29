"""Run after building cluster_screen. No network or external data."""
import collections
import json
import random
import subprocess
import sys

exe = sys.argv[1] if len(sys.argv) > 1 else "target/debug/examples/cluster_screen"


def fixture(seed, size, shape):
    rng = random.Random(seed)
    rows = []
    for i in range(30):
        a = i % size
        b = (a + 1) % size if shape == 'cycle' else size
        q = rng.randint(5, 10)
        for buyer, seller in [(a, b), (b, a)]:
            rows.append(dict(timestamp=1704067200 + rng.randrange(3600),
                             market="example", buyer=str(buyer), seller=str(seller),
                             price=0.45, quantity=q))
    if shape == 'cross':
        rows.append(dict(rows[0], buyer='0', seller='1', quantity=1))
    rng.shuffle(rows)
    return rows


def main():
    for shape in ['dealer', 'cross', 'cycle', 'planted_hub']:
        cases = [fixture(seed, size, shape)
                 for size in [3, 4, 5, 6] for seed in range(500, 525)]
        lines = ''.join(json.dumps(rows) + '\n' for rows in cases)
        result = subprocess.run([exe, '--detail'], input=lines, check=True,
                                text=True, capture_output=True)
        output = [json.loads(line) for line in result.stdout.splitlines()]
        assert len(output) == len(cases)
        counts = collections.Counter()
        for rows, signals in zip(cases, output):
            assert len(rows) == len(signals)
            counts.update(signals)
        if shape == 'dealer':
            dealer = cases, output
        if shape == 'planted_hub':
            # Identical observations with different intent cannot be separated.
            assert (cases, output) == dealer
        print(shape, len(cases), dict(counts))


if __name__ == '__main__':
    main()
