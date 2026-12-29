"""Offline fixture generator. Run from workspace root after building cluster_screen."""
import csv
import itertools
import json
import random
import subprocess
import sys


def simulate(size, share, outside, seed, shape):
    r = random.Random(seed + 100 * size + share * 10000 + outside * 1000000)
    # 1000 unit trades. Internal volume share is fixed. Outside volume
    # fraction is rounded to the nearest feasible number of trades.
    internal = share * 10
    crossing = round(internal * outside / (100 - outside))
    trades = []
    for i in range(internal):
        a = r.randrange(size)
        b = (a + 1) % size if shape == "ring" else (a + r.randrange(1, size)) % size
        trades.append((a, b, True))
    pool = range(100, 200)
    for _ in range(crossing):
        trades.append((r.randrange(size), r.choice(pool), False))
    if shape == "maker":
        trades.extend((300, 301 + i % 3, False) for i in range(40))
    if shape == "balanced":
        for i in range(20):
            pair = (300, 301 + i % 3)
            trades.extend([(*pair, False), (*pair[::-1], False)])
    while len(trades) < 1000:
        a, b = r.sample(pool, 2)
        trades.append((a, b, False))
    r.shuffle(trades)
    rows = [dict(timestamp=1704067200 + i % 60, buyer=str(a), seller=str(b),
                 price=0.5, quantity=1, market="fixture") for i, (a, b, _) in enumerate(trades)]
    assert all(t['buyer'] != t['seller'] for t in rows)
    return rows, [v for _, _, v in trades]


def run():
    start = int(sys.argv[2]) if len(sys.argv) > 2 else 100
    grid = itertools.product(("ring", "mixed"), (2, 3, 5, 10), (1, 5, 20),
                             (0, 25, 50, 75), range(start, start + 20))
    controls = itertools.product(("clean", "maker", "balanced"), (0,), (0,), (0,), range(start, start + 20))
    writer = csv.writer(sys.stdout)
    writer.writerow("shape size share outside seed tp fp fn deferred_positive deferred_negative".split())
    with subprocess.Popen([sys.argv[1] if len(sys.argv) > 1 else "target/debug/examples/cluster_screen", "--detail"], text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        for shape, size, share, outside, seed in itertools.chain(grid, controls):
            rows, labels = simulate(size, share, outside, seed, shape)
            print(json.dumps(rows, separators=(",", ":")), file=p.stdin, flush=True)
            signals = json.loads(p.stdout.readline())
            assert set(signals) <= {"Review", "Unflagged", "AmbiguousHub"}
            flags = [s == "Review" for s in signals]
            dp = sum(y and s == "AmbiguousHub" for y, s in zip(labels, signals))
            dn = signals.count("AmbiguousHub") - dp
            assert len(flags) == len(labels)
            tp = sum(a and b for a, b in zip(labels, flags))
            writer.writerow([shape, size, share, outside, seed, tp, sum(flags)-tp, sum(labels)-tp, dp, dn])
        p.stdin.close()
        assert p.wait() == 0


if __name__ == "__main__":
    run()
