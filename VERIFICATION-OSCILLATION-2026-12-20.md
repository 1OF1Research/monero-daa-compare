# Oscillation scenario — the participation shape sech1 asked for — 2026-12-20

Question under test: the December Research Lab meetings carried the
difficulty question again, and a named participant (sech1) asked for
tests of difficulty algorithms with miners pursuing their own
interests — measuring what happens when miners join abruptly, when
they leave, and when participation oscillates. The published
simulator's scenarios covered drops, a surge, and cross-chain
switching, but not that oscillation shape. This run adds it.

## Method

New `oscillate` scenario in the same binary: hashrate alternates
every 120 blocks (about four hours) between 0.5x and 1.5x the
starting level, so no algorithm gets to settle at either level.
Each run now also reports a tracking error — the mean of
|ln(difficulty / current hashrate level)| — which is 0 only when
difficulty always sits exactly where the present hashrate would
put it, plus per-phase mean solvetimes. Both modes run: the
expected-value model and the Monte Carlo mode (`--mc 32`, seeded
SplitMix64, seed 0xdaa20261219 as before; common random numbers
across algorithms, so each run index is one shared noise stream
for every algorithm), 2,880 blocks per run. Full output:
`results-expected-value-2026-12-20.txt` and
`results-montecarlo-2026-12-20.txt`. Regression guard: the
pre-existing scenarios' expected-value figures are unchanged from
the published `results-2026-12-17.txt` (drop90 current rule
415.7 s first-720 mean, recovery 648 blocks / 80.7 h; drop50
current rule recovery 585 blocks / 29.9 h), and the suite is 7/7
(one new oscillation test: phase statistics finite and ordered).

## Results

**In oscillation, every ASERT and WTEMA form tracks closer than
the current rule.** Monte Carlo mean tracking error: current rule
0.597; ASERT 0.552 / 0.553 / 0.552 at lag 0 / 15 / 30; WTEMA
0.552 / 0.566 / 0.577 at lag 0 / 15 / 30. The paired comparison
(candidate tracking error below the current rule's, same noise
stream) holds in **32/32 runs for all six forms**. The
expected-value model agrees: 0.552 against 0.597. Per-phase mean
solvetimes (Monte Carlo): low phase 190.5 s for the current rule
against ~187–190 s for the candidates; high phase 58.7 s against
~61–63 s.

## Sensitivity, named plainly

Overall mean solvetime is near-identical for every algorithm in
this scenario (~125 s against the 120 s target), so the claim is
about tracking a moving hashrate, never about average block time.
Difficulty in the oscillation and switching scenarios never
exceeds the bootstrap level of 1.0 in this model (a shape the
published switching scenario shows as well) — the tracking
comparison is made inside that shape and does not claim levels
beyond it.

## What this does not change

Selfish mining itself and timestamp manipulation remain
unmodelled in both modes; this measures the participation shape
sech1 named, not miner strategy. The `current` leg's
live-network verification of 2026-12-18 stands untouched, and the
Monte Carlo findings of 2026-12-19 (including the fragile
lagged-anchor recovery metric) stand as published.
