# Live-network verification of the `current` rule — 2026-12-18

Question under test: is the simulator's `current` leg actually the
difficulty rule Monero mainnet runs today (window 720, cut 60 at each
end after sorting timestamps, lag 15, target 120 s), or only the
model's own restatement of it?

## Data

1,001 consecutive mainnet block headers, heights 3,559,250–3,560,250
(height, timestamp, difficulty, cumulative difficulty), fetched
2026-12-18 from Cake Wallet's public node
(`get_block_headers_range`). Internal consistency: cumulative
difficulty differences equal each block's difficulty at all 1,000
steps. Spot cross-check: block 3,560,000's difficulty
(762,204,655,718), cumulative difficulty (549,646,410,373,285,186),
timestamp and hash agree field-for-field with moneroblocks.info's
independent record of the same block.

## Method and results

Two implementations were run against the same windows at 12 target
heights (3,559,986 and every 25 blocks to 3,560,236, plus 3,560,000):

1. **An integer implementation written directly from**
   `monero-project/monero` `src/cryptonote_basic/difficulty.cpp`
   (read firsthand 2026-12-18): take the 735 preceding blocks in
   chronological order, resize to the first 720 (this resize is the
   lag), sort timestamps, cut_begin 60 / cut_end 660, ceiling
   division `(total_work * 120 + time_span - 1) / time_span`.
   It reproduced the chain's actual difficulty at **12 of 12**
   heights **exactly** — the window, lag and cut semantics are the
   network's, not a reading of them.

2. **This packet's own `current_daa`**, driven with the same real
   windows through a test harness (736-block histories, the shape
   the function is written for): predictions matched the actual
   difficulties at all 12 heights to within 1 difficulty unit
   (relative error ~1e-12; e.g. height 3,560,000: predicted
   762,204,655,717.3 vs actual 762,204,655,718). The sub-unit gap is
   the expected effect of the packet's float arithmetic without the
   ceiling term — it is not a formula difference.

The packet's own test suite (5 tests) passes, and a fresh full run
reproduces `results-2026-12-17.txt` byte-for-byte.

## What this proves, and what it does not

Proved: the `current` leg is Monero's live algorithm, verified
against live network data — its parameters and formula are no longer
resting on the model alone. Not proved, and not claimed: the
ASERT/WTEMA legs are simulations of unpublished proposals, so there
is no external implementation to check them against; they remain
model constructions, unit-tested for the ASERT/WTEMA linearisation
relationship. The expected-value model limits in the README
(no Poisson noise, no selfish mining, no timestamp manipulation)
are unchanged and still govern every comparative number.
