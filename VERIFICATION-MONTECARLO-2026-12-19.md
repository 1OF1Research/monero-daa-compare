# Monte Carlo sensitivity of the expected-value model — 2026-12-19

Question under test: the published simulator is an expected-value
model (each block's solvetime set to difficulty / hashrate). Which of
its comparative claims survive when solvetimes are instead drawn from
the Poisson arrival process the expected value summarises?

## Method

`--mc 32` mode added to the same binary (seeded SplitMix64, seed
0xdaa20261219; exponential solvetime draws around the identical
per-block means; common random numbers across algorithms, so each
run index is one shared noise stream for every algorithm). 32 runs
per algorithm × scenario cell, 2,880 blocks per run, same recovery
criterion as the base model (within 10% of equilibrium, sustained
100 blocks). Full output: `results-montecarlo-2026-12-19.txt`.
Regression guard: the deterministic mode's output after the change
is byte-identical to the published `results-2026-12-17.txt`, and the
suite is 6/6 (one new seeded Monte Carlo steady-state test).

## Results

**The headline claim is robust.** In drop90, the paired comparison
(ASERT first-720 mean solvetime below the current rule's, same noise
stream) holds in **32/32 runs** for ASERT lag 0 and **32/32** for
ASERT lag 30. Cell means track the expected-value table closely
(drop90 first-720: current 416.9 s stochastic vs 415.7 s
expected-value; ASERT lag 30: 301.7 vs 302.0; drop50 and surge5x
means likewise within ~1%). Steady state: every algorithm's mean
solvetime 119.7–120.2 s across 32 runs.

**One metric is fragile, and it is now named.** Recovery-block counts
for the lagged absolute-anchor ASERT forms degrade sharply under
noise in drop90: ASERT lag 15 met the strict criterion inside the
2,880-block window in only 1/32 runs (rate 0.03), ASERT lag 30 in
20/32 (0.62) — against a clean recovery in the expected-value model —
while the relative ASERT and all WTEMA forms, and the current rule,
recovered in 32/32. Drop50 shows a milder form (ASERT lag 15: 0.94).
The mechanism is visible in the design: the anchor form recomputes
difficulty from a lagged anchor each block, so noise compounds
through the anchor window and the difficulty wanders outside the
10% band for long stretches even though mean solvetimes settle. The
published recovery-block figures for lagged ASERT should therefore
be cited, if at all, as model-shape indicators; the first-720
solvetime comparisons are the robust output.

Display note: in the Monte Carlo table the switching scenario shows
recovery rate 0.00 for every algorithm — by design there is no
recovery metric for switching (no single equilibrium), the same as
the base model's "none"; the 0.00 is the table's rendering of that
absence, not a measured failure.

## What this does not change

Selfish mining and timestamp manipulation are still unmodelled in
both modes; the ASERT/WTEMA legs remain simulations of unpublished
proposals with no external implementation to check against; the
`current` leg's live-network verification of 2026-12-18 stands
untouched. The expected-value model stays the headline tool; the
Monte Carlo mode bounds where its numbers are tender.
