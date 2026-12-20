# monero-daa-compare

A deterministic, dependency-free Rust simulator for the difficulty
adjustment algorithm (DAA) question that is open in the Monero Research
Lab: **monero-project/research-lab issue #165**, on the MRL agenda
2026-12-02, 2026-12-09 and 2026-12-16, and listed again for
2026-12-23. The room leaned toward WTEMA on Dec 9, split the timestamp
fix (v17) from the DAA change (v18), and left the parameters open —
half-life, and lag 30 vs 15 vs none. sech1 asked for adversarial testing
or simulations first; Rucknium's #165 review questions whether lagged
measurement should be carried over at all. This tool measures exactly
those open parameters, on the record, so anyone can re-run it.

## What it compares

On identical hashrate scenarios, over 2,880 post-shock blocks:

- **current** — the CryptoNote rule Monero runs today: window 720,
  cut 60 at each end after sorting timestamps, lag 15, target 120 s.
- **asert lag 0 / 15 / 30** — ASERT at a 12-hour half-life (the #165
  proposal configuration; `--halflife-blocks` changes it). Lag 0 uses
  the relative per-block form; lagged variants use the absolute anchor
  form, anchor `lag` blocks behind the tip.
- **wtema lag 0 / 15 / 30** — WTEMA (zawy12's linearisation of relative
  ASERT: `target' = target * (1 + t/(T*N) - 1/N)`), same N. Lagged
  variants read the solvetime from the lagged block and apply it to the
  tip difficulty — one concrete reading of "lagged measurement", kept
  separate so its cost is visible rather than assumed.

Scenarios: steady, hashrate −50%, hashrate −90%, hashrate ×5, a
switching pattern (hashrate alternating ×0.5 / ×2 every 360 blocks —
the cross-chain miner-switching pattern the #165 discussion cites),
and an oscillation pattern (hashrate alternating ×0.5 / ×1.5 every
120 blocks, about four hours — the participation shape sech1 asked to
see tested in the December meetings: miners pursuing their own
interests, joining and leaving, never settling at either level).
Every run also reports a tracking error — the mean of
|ln(difficulty / current hashrate level)| — which is 0 only when
difficulty always sits exactly where the present hashrate would
put it.

## Measured results (2026-12-17 run, `results-2026-12-17.txt`)

- **−90% drop:** current rule's first-720-block mean solvetime 415.7 s
  and wall-clock recovery to within 10% of the new equilibrium in
  80.7 h. ASERT/WTEMA: mean solvetime ≈ 297–307 s, recovery 74–85 h
  depending on lag; WTEMA lag 30 was fastest here (74.1 h), ASERT
  lag 15 slowest (85.2 h) — lag is not free even when the first-day
  block rate improves.
- **−50% drop:** the current rule recovers *faster* in wall-clock
  (29.9 h) than ASERT lag 0 (39.9 h). This matches the direction the
  #165 proposal itself reports (30 h vs 39 h), which is the model's
  main external check.
- **×5 surge:** all rules overshoot-correct slowly in block count
  (ASERT-family needs ~1,830–1,990 blocks to settle within 10%), even
  though wall-clock recovery is 35–39 h; the current rule settles in
  648 blocks / 8.2 h.
- **Switching:** every rule holds mean solvetime within ~2.5% of the
  120 s target; the current rule's difficulty range (0.64–1.00) is the
  widest of the set in this model.
- WTEMA and ASERT stay within a few percent of each other throughout,
  as zawy12's linearisation predicts (unit-tested directly).

## Oscillation results (2026-12-20 run)

Measured in both modes (`results-expected-value-2026-12-20.txt`,
`results-montecarlo-2026-12-20.txt`,
VERIFICATION-OSCILLATION-2026-12-20.md): in the oscillation scenario
every ASERT and WTEMA form tracks difficulty closer to the moving
hashrate than the current rule — Monte Carlo mean tracking error
0.552 (ASERT at all lags; WTEMA lag 0) to 0.577 (WTEMA lag 30)
against the current rule's 0.597, with the ordering holding in
32/32 paired runs for all six forms; the expected-value model
agrees (0.552 against 0.597). The honest bound: overall mean
solvetime is near-identical across algorithms in this scenario
(~125 s against the 120 s target for all of them), so the
difference is in how closely difficulty follows a moving hashrate,
not in average block time.

## Model limits (read before citing any number)

Expected-value model only: the next block's solvetime is set to
difficulty / hashrate, with honest monotonic timestamps. There is **no**
Poisson arrival noise, **no** selfish-mining strategy, and **no**
timestamp manipulation — so this tool cannot answer the selfish-mining
revenue question or the timestamp-gaming question in #165, and its
absolute numbers will differ from stochastic simulators (the #165
proposal's stochastic −90% first-day mean was 1,197 s for the current
rule vs 415.7 s here; the *recovery-time ordering and the −50%
reversal agree*). Where it is sensitive: the recovery metric (within
10% of equilibrium, sustained 100 blocks) and the expected-value
assumption itself.

A Monte Carlo mode (`--mc RUNS`, seeded and reproducible) probes the
expected-value assumption directly: solvetimes become exponential
draws (Poisson arrivals) around the same means. Measured 2026-12-19
(32 runs per cell, `results-montecarlo-2026-12-19.txt`,
VERIFICATION-MONTECARLO-2026-12-19.md): the headline −90% comparison
survives noise intact — ASERT's first-720 mean solvetime is below the
current rule's in 32/32 paired runs at both lag 0 and lag 30, and the
cell means track the expected-value table closely. The fragile part
is the recovery-block metric for the lagged absolute-anchor ASERT
forms: under noise, ASERT lag 15 met the strict recovery criterion
inside the run window in only 1/32 drop90 runs (lag 30: 20/32),
against 32/32 in the expected-value model — so those recovery-block
numbers should be read as model-shape indicators, not predictions.
Selfish mining and timestamp manipulation remain unmodelled in both
modes. The oscillation scenario measures the participation shape,
not miner strategy: selfish mining itself and timestamp
manipulation remain unmodelled there too, exactly as bounded here.

## Run

```sh
cargo test --offline    # 7 tests
cargo run --offline --release
cargo run --offline --release -- --halflife-blocks 720 --blocks 5760
cargo run --offline --release -- --mc 32   # Monte Carlo sensitivity mode
```

No network, no node, no wallet. MIT licensed.
