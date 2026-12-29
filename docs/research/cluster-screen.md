# Counterparty concentration on simulated logs

**Recommendation: research only.** A concentrated legitimate dealer and a closed
ring can look alike. Do not treat these flags as findings about an account.

[Sirolly et al.](https://business.columbia.edu/faculty/research/network-based-detection-wash-trading)
motivate looking for near-closed groups. This exploratory screen uses its own
component and flow thresholds. It is not a reproduction of their estimator.

Group each market by UTC hour, at window close. Ignore self-edges, which
belong to the existing rule. Sum quantity, not price. Connect pairs trading
at least twice with at least 10% of each endpoint's volume together.
For each connected component, count all internal and external trades once.
Require ten internal trades, internal volume at least twice external volume,
and summed per-account min(bought, sold) at least 60% of internal volume.
Report the internal rows. No orders, calls to a venue or wall-clock inputs.

## Reproduce

From the workspace root run

```sh
cargo test --locked -p liquidity
cargo build --locked -p liquidity --example cluster_screen
python3 docs/research/cluster_eval.py > /tmp/cluster-scores.csv
```

Each log contains 1,000 unit trades in a single minute. Ring sizes 2, 3, 5,
10 cross shares 1%, 5%, 20% and outside fractions 0%, 25%, 50%, 75%
(rounded to whole trades). Each cell has 20 seeds. Cycle trades go to the
next member, mixed trades to another random member. Background trades
use 100 distinct candidate accounts. Additional controls have no ring,
a one-directional dealer or a balanced dealer. Use trade-level micro totals.
All buyers differ from sellers, so the existing same-ID prerequisite
cannot fire. Its precision is undefined and recall is zero on this fixture.
This does not measure its ability to find actual self-trades.

Seeds 0–19 were used to tune the closure settings. Seeds 100–119 (the
default run) were used to tune the hub heuristic. Of these three sets,
only seeds 800–819 were held out from both tuning steps.

Each dealer column counts false positives out of 800 legitimate
dealer trades (20 logs with 40 dealer trades each). The inclusive screen
counts Review and AmbiguousHub together. Priority counts Review alone.

| Method | TP | FP | Misses | Precision | Recall | One-way dealer FP | Balanced dealer FP |
|---|---:|---:|---:|---:|---:|---:|---:|
| Same-ID prerequisite | 0 | 0 | 166400 | undefined | 0% | 0 | 0 |
| Inclusive screen | 80537 | 800 | 85863 | 99.02% | 48.40% | 0 | 800 |
| Priority only | 80517 | 0 | 85883 | 100% | 48.39% | 0 | 0 |

Inclusive results follow. Recall on cycles was 98.17% at zero
outside traffic and 97.02% at 25%. For mixed pairs it was 97.84% and
94.17%. The closure rule excluded every planted trade at 50% and 75% outside volume. All 20 balanced
dealer controls triggered false alerts, 40 trades each. None of 20 random
or 20 one-way dealer controls did. Precision depends on this artificial mix.
The 20 seeds vary background flow, not the design of the dealer controls.

The method needs stable buyer and seller identifiers, market IDs and
historical timestamps rather than live ingestion times. Window boundaries,
legitimate concentrated counterparties and fragmented identity remain
unresolved. Test against independently labeled, authorized records before
considering operational use. No live account or venue was examined.

## Distinguish ambiguous activity from priority review

The Boolean output above retains every candidate. Use --detail for per-row
classification. For components of three or more accounts, if one account
touches at least 95% of internal quantity, report AmbiguousHub instead of
Review. Two accounts always share all their volume, so this heuristic cannot
help with pairs. The threshold is exploratory. Exact 100% failed on a single
small customer-to-customer trade. Never equate a deferred row with a clean row.

With Python 3.10+ run these from the workspace root after building the example.

```sh
python3 docs/research/cluster_eval.py target/debug/examples/cluster_screen 800 > /tmp/held.csv
python3 docs/research/hub_controls.py
python3 docs/research/window_check.py
```

The CSV counts Review only as positive. Deferred positives are included
in fn. Add deferred_positive to tp and deferred_negative to fp to recover
the inclusive screen. Both runs use the same generator.

| Seeds | Review TP | Review FP | Deferred planted | Deferred legitimate | Review recall | Inclusive recall |
|---|---:|---:|---:|---:|---:|---:|
| 100–119 | 80517 | 0 | 20 | 800 | 48.39% | 48.40% |
| 800–819 | 80876 | 0 | 10 | 800 | 48.60% | 48.61% |

Priority recall on seeds 800–819 by group size, averaging the four
outside fractions equally. Each column denotes planted share of a log.

| Members | Cycle 1% | 5% | 20% | Mixed 1% | 5% | 20% |
|---|---:|---:|---:|---:|---:|---:|
| 2 | 43.75% | 48.75% | 50% | 45% | 50% | 50% |
| 3 | 38.75% | 50% | 50% | 37.5% | 50% | 50% |
| 5 | 15% | 48.75% | 50% | 0% | 48.75% | 50% |
| 10 | 0% | 45% | 50% | 0% | 44.65% | 50% |

On seeds 800–819 at 1% share the priority screen recovered no mixed trades in groups of
five or ten and no cycle trades in groups of ten. At 5% share it recovered
some trades in every tested size for both shapes. This is a grid result,
not an estimated universal cutoff.

The two-thirds closure requirement excludes intact groups with half or
more outside volume. A second generator uses reciprocal trades of varying
quantities with 3–6 clients. All 6,000 legitimate dealer rows and all 6,100
rows with an added small cross trade were deferred. The 6,000 identical
rows labeled as planted hubs were also deferred. All 6,000 cycle rows
were prioritized. These are controlled examples, not evidence of intent.

## Window sensitivity

The window test uses the same unit grid generator with seeds 900–939,
sizes 3, 5 and 10, a 1% share and outside fractions 0%, 25% and 50%.
Weighted fixtures use 30 reciprocal pairs, uniform integer quantities 5–10,
3–6 clients, and seeds 500–524 for hub controls or 950–974 for window tests.
The cross case adds a single unit between clients.

The opt-in --staggered mode combines two hourly grids offset by 30 minutes.
Count a row once, giving ambiguity precedence. Use only after both windows
have closed. The extra pass costs processing time and can delay a result.

For 720 logs centered on the hour with ten planted trades each, fixed windows
prioritized 0/7,200. Staggering prioritized 1,510/7,200 (20.97%) and deferred
80 further planted rows. No additional background row entered priority review.
Across 120 control logs and 200 weighted dealer logs, the deferred legitimate
count rose from 13,295 to 13,700 (+405). Another 100 weighted cycle logs
went from 5,980 to 6,000 priority rows. This deliberately stresses a boundary,
not its prevalence. Retain the fixed default. Before deployment, measure
review time and errors on independently labeled data, including paired
dealers, multiple linked hubs and unrelated participants in thin markets.
