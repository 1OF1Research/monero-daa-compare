//! monero-daa-compare — deterministic expected-value simulator for the
//! Monero difficulty adjustment algorithm (DAA) debate in
//! monero-project/research-lab issue #165 (MRL agendas 2026-12-02/09/16/23).
//!
//! Compares, on identical hashrate scenarios:
//!   * current  — the CryptoNote rule Monero runs today: window 720,
//!                cut 60 at each end after sorting timestamps, lag 15,
//!                target 120 s (difficulty.cpp parameters).
//!   * asert    — relative ASERT:  D' = D * exp(-(t/T - 1) / N) applied to
//!                difficulty, with the anchor measurement optionally lagged.
//!                N = halflife_blocks / ln(2); default half-life 12 h
//!                (360 blocks) as in the #165 proposal configuration.
//!   * wtema    — WTEMA, the linearisation of relative ASERT
//!                (zawy12): target' = target * (1 + t/(T*N) - 1/N), i.e.
//!                D' = D / (1 + t/(T*N) - 1/N), same N and lag options.
//!
//! Model: expected-value (non-stochastic). The expected solvetime of the
//! next block is difficulty / hashrate. Timestamps fed to the algorithms
//! are the simulated (honest, monotonic) block timestamps. This isolates
//! the algorithms' response shape; it does NOT model Poisson arrival
//! noise, selfish mining, or timestamp manipulation. Those limits are
//! stated in the README and in every report header.
//!
//! Usage: monero-daa-compare [--blocks N] [--n N] [--lag L]
//! Prints one CSV-like table per scenario plus a summary table.

use std::env;
use std::process::ExitCode;

const TARGET: f64 = 120.0; // seconds, Monero block target
const WINDOW: usize = 720; // current DAA window
const CUT: usize = 60; // current DAA cut at each end
const CURRENT_LAG: usize = 15; // current DAA lag

/// One simulated chain history: timestamps and per-block difficulties.
struct History {
    ts: Vec<f64>,
    diff: Vec<f64>,
    cum: Vec<f64>, // cumulative difficulty
}

impl History {
    fn new(bootstrap_blocks: usize) -> Self {
        // Bootstrap at exact equilibrium: difficulty 1, solvetime = TARGET.
        let mut h = History { ts: Vec::new(), diff: Vec::new(), cum: Vec::new() };
        let mut t = 0.0;
        let mut c = 0.0;
        for _ in 0..bootstrap_blocks {
            t += TARGET;
            c += 1.0;
            h.ts.push(t);
            h.diff.push(1.0);
            h.cum.push(c);
        }
        h
    }
    fn push(&mut self, solvetime: f64, d: f64) {
        let t = self.ts.last().copied().unwrap_or(0.0) + solvetime;
        let c = self.cum.last().copied().unwrap_or(0.0) + d;
        self.ts.push(t);
        self.diff.push(d);
        self.cum.push(c);
    }
}

/// Current CryptoNote/Monero rule (window/cut/lag as on mainnet today).
/// Returns the difficulty for the next block.
fn current_daa(h: &History) -> f64 {
    let len = h.ts.len();
    if len <= WINDOW + CURRENT_LAG {
        return 1.0;
    }
    // Blocks considered end `lag` blocks before the tip.
    let end = len - CURRENT_LAG; // exclusive
    let begin = end - WINDOW;
    let mut stamps: Vec<f64> = h.ts[begin..end].to_vec();
    stamps.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let cut_begin = if len <= WINDOW - 2 * CUT {
        0
    } else {
        (len.min(WINDOW) + 2 * CUT + 1) / 2 - CUT // not used: window is full here
    };
    let _ = cut_begin;
    // With a full window, Monero cuts CUT from each end of the sorted list.
    let lo = CUT;
    let hi = WINDOW - CUT; // exclusive index into sorted stamps / cum indices
    let time_span = stamps[hi - 1] - stamps[lo];
    if time_span == 0.0 {
        return h.diff[len - 1];
    }
    // Total work over the same (unsorted) block range, offset by the cut:
    // Monero uses cumulative difficulties at (begin+hi-1) and (begin+lo).
    let total_work = h.cum[begin + hi - 1] - h.cum[begin + lo];
    (total_work * TARGET / time_span).max(1e-9)
}

/// Relative ASERT next difficulty from one solvetime (lag 0 form).
/// `solvetime` is the measured solvetime; `d_prev` the previous difficulty.
fn asert_next(d_prev: f64, solvetime: f64, n: f64) -> f64 {
    d_prev * (-(solvetime / TARGET - 1.0) / n).exp()
}

/// Absolute ASERT (the BCH / DA-ASERT form) for a lagged anchor:
/// D_next = D_anchor * 2^((expected - elapsed) / halflife), where
/// elapsed is the anchor-to-tip timestamp span and expected is the
/// number of block intervals in that span, plus the new block, times
/// the target. `n` here is not used; half-life enters in seconds.
fn asert_anchor(d_anchor: f64, elapsed: f64, intervals: usize, halflife_secs: f64) -> f64 {
    let expected = intervals as f64 * TARGET;
    d_anchor * ((expected - elapsed) * std::f64::consts::LN_2 / halflife_secs).exp()
}
fn wtema_next(d_prev: f64, solvetime: f64, n: f64) -> f64 {
    let factor = 1.0 + solvetime / (TARGET * n) - 1.0 / n;
    if factor <= 0.0 {
        // The WTEMA singularity zawy12 and issue #165 warn about: only
        // reachable with non-monotonic / deeply negative solvetimes.
        // The simulator enforces monotonic timestamps, so treat as a
        // hard signal rather than silently clamping.
        panic!("WTEMA singularity reached (factor {factor}) — non-monotonic timestamps?");
    }
    d_prev / factor
}

#[derive(Clone, Copy, PartialEq)]
enum Algo {
    Current,
    Asert { lag: usize },
    Wtema { lag: usize },
}

impl Algo {
    fn name(&self) -> String {
        match self {
            Algo::Current => "current(720/60/lag15)".to_string(),
            Algo::Asert { lag } => format!("asert(lag{lag})"),
            Algo::Wtema { lag } => format!("wtema(lag{lag})"),
        }
    }
    fn next(&self, h: &History, n: f64) -> f64 {
        match *self {
            Algo::Current => current_daa(h),
            Algo::Asert { lag } => {
                let tip = h.ts.len() - 1;
                if lag == 0 {
                    // Relative per-block form (anchor = previous block).
                    let solvetime = if tip == 0 { TARGET } else { h.ts[tip] - h.ts[tip - 1] };
                    return asert_next(h.diff[tip], solvetime, n);
                }
                // Absolute anchor form: anchor sits `lag` blocks behind
                // the tip.
                let anchor = tip - lag.min(tip);
                let elapsed = h.ts[tip] - h.ts[anchor];
                let halflife_secs = n * std::f64::consts::LN_2 * TARGET;
                asert_anchor(h.diff[anchor], elapsed, tip - anchor, halflife_secs)
            }
            Algo::Wtema { lag } => {
                // Lagged *measurement*: the solvetime is read from the
                // block `lag` behind the tip, but applied to the tip
                // difficulty (WTEMA is a per-block relative rule; the
                // #165 thread itself questions whether a lagged
                // measurement keeps WTEMA's properties — this variant
                // exists to measure exactly that cost).
                let tip = h.ts.len() - 1;
                let idx = tip - lag.min(tip);
                let solvetime = if idx == 0 { TARGET } else { h.ts[idx] - h.ts[idx - 1] };
                wtema_next(h.diff[tip], solvetime, n)
            }
        }
    }
}

/// Hashrate scenarios, as a multiple of the bootstrap hashrate.
fn hashrate(scenario: &str, block: usize) -> f64 {
    match scenario {
        "steady" => 1.0,
        "drop50" => 0.5,
        "drop90" => 0.1,
        "surge5x" => 5.0,
        // Miner switching (the BCH/BTC cross-chain switching pattern the
        // #165 discussion cites): hashrate alternates every 360 blocks.
        "switching" => {
            if (block / 360) % 2 == 0 { 0.5 } else { 2.0 }
        }
        _ => unreachable!(),
    }
}

struct RunResult {
    mean_solvetime_first720: f64,
    mean_solvetime_all: f64,
    recovery_blocks: Option<usize>,
    recovery_secs: Option<f64>,
    diff_min: f64,
        diff_max: f64,
}

fn run(algo: Algo, scenario: &str, blocks: usize, n: f64) -> RunResult {
    let mut h = History::new(WINDOW + CURRENT_LAG + 1);
    // Equilibrium difficulty after the shock is hashrate * TARGET in our
    // units (bootstrap: difficulty 1 at hashrate 1/120 per second).
    let mut solvetimes = Vec::with_capacity(blocks);
    let mut diffs = Vec::with_capacity(blocks);
    for b in 0..blocks {
        let d = algo.next(&h, n);
        let hr = hashrate(scenario, b) / TARGET; // hashes/sec in model units
        let solvetime = d / hr;
        h.push(solvetime, d);
        solvetimes.push(solvetime);
        diffs.push(d);
    }
    let first = &solvetimes[..720.min(blocks)];
    let mean_first = first.iter().sum::<f64>() / first.len() as f64;
    let mean_all = solvetimes.iter().sum::<f64>() / blocks as f64;
    // Recovery: first block after which difficulty stays within 10% of
    // the scenario's final-segment equilibrium for 100 straight blocks.
    // For "switching" there is no single equilibrium; skip.
    let recovery = if scenario == "switching" {
        None
    } else {
        let eq = hashrate(scenario, blocks - 1); // difficulty eq = hr_multiple * 1
        let mut streak = 0usize;
        let mut found = None;
        for (i, d) in diffs.iter().enumerate() {
            if (d / eq - 1.0).abs() <= 0.10 {
                streak += 1;
                if streak == 100 {
                    found = Some(i + 1 - 100);
                    break;
                }
            } else {
                streak = 0;
            }
        }
        found
    };
    let recovery_secs = recovery.map(|b| solvetimes[..b].iter().sum());
    RunResult {
        mean_solvetime_first720: mean_first,
        mean_solvetime_all: mean_all,
        recovery_blocks: recovery,
        recovery_secs,
        diff_min: diffs.iter().cloned().fold(f64::INFINITY, f64::min),
        diff_max: diffs.iter().cloned().fold(0.0, f64::max),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let mut blocks = 2880usize;
    let mut halflife_blocks = 360.0f64; // 12 h at 120 s target (#165 config)
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--blocks" => { i += 1; blocks = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(2880); }
            "--halflife-blocks" => { i += 1; halflife_blocks = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(360.0); }
            "--help" | "-h" => {
                println!("usage: monero-daa-compare [--blocks N] [--halflife-blocks H]");
                return ExitCode::SUCCESS;
            }
            other => { eprintln!("unknown argument: {other}"); return ExitCode::from(2); }
        }
        i += 1;
    }
    let n = halflife_blocks / std::f64::consts::LN_2;
    println!("# monero-daa-compare — expected-value model, honest monotonic timestamps, target {TARGET}s");
    println!("# N (ASERT/WTEMA smoothing) = {n:.1} from half-life {halflife_blocks} blocks; blocks per run = {blocks}");
    println!("# limits: no Poisson noise, no selfish mining, no timestamp manipulation — see README");
    let algos = [
        Algo::Current,
        Algo::Asert { lag: 0 },
        Algo::Asert { lag: 15 },
        Algo::Asert { lag: 30 },
        Algo::Wtema { lag: 0 },
        Algo::Wtema { lag: 15 },
        Algo::Wtema { lag: 30 },
    ];
    for scenario in ["steady", "drop50", "drop90", "surge5x", "switching"] {
        println!("\n## scenario: {scenario}");
        println!("algo,mean_solvetime_first720_s,mean_solvetime_all_s,recovery_blocks,recovery_hours,diff_min,diff_max");
        for algo in algos {
            let r = run(algo, scenario, blocks, n);
            let rec = r.recovery_blocks.map(|v| v.to_string()).unwrap_or_else(|| "none".into());
            let rech = r.recovery_secs.map(|v| format!("{:.1}", (v / 3600.0).max(0.0))).unwrap_or_else(|| "none".into());
            println!("{},{:.1},{:.1},{},{},{:.4},{:.4}",
                algo.name(), r.mean_solvetime_first720, r.mean_solvetime_all, rec, rech, r.diff_min, r.diff_max);
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_state_holds_target_for_all_algos() {
        let n = 360.0 / std::f64::consts::LN_2;
        for algo in [Algo::Current, Algo::Asert { lag: 0 }, Algo::Asert { lag: 30 }, Algo::Wtema { lag: 0 }, Algo::Wtema { lag: 30 }] {
            let r = run(algo, "steady", 2880, n);
            assert!((r.mean_solvetime_all - TARGET).abs() < 6.0,
                "{} steady mean solvetime {} not within 5% of target", algo.name(), r.mean_solvetime_all);
            assert_eq!(r.recovery_blocks, Some(0), "{} should start recovered", algo.name());
        }
    }

    #[test]
    fn wtema_tracks_asert_closely() {
        // WTEMA is the linearisation of relative ASERT (zawy12): on the
        // same history the two must stay within a few percent.
        let n = 360.0 / std::f64::consts::LN_2;
        let mut d_a = 1.0;
        let mut d_w = 1.0;
        for st in [120.0, 600.0, 60.0, 1200.0, 120.0, 30.0] {
            d_a = asert_next(d_a, st, n);
            d_w = wtema_next(d_w, st, n);
            assert!((d_a / d_w - 1.0).abs() < 0.02, "asert {d_a} vs wtema {d_w} after solvetime {st}");
        }
    }

    #[test]
    fn drop90_recovers_faster_under_asert_than_current() {
        let n = 360.0 / std::f64::consts::LN_2;
        let cur = run(Algo::Current, "drop90", 2880, n);
        let ase = run(Algo::Asert { lag: 30 }, "drop90", 2880, n);
        // The direction the #165 proposal reports: ASERT's first-day mean
        // solvetime after a 90% drop is materially below the current rule's.
        assert!(ase.mean_solvetime_first720 < cur.mean_solvetime_first720,
            "asert first720 {} !< current {}", ase.mean_solvetime_first720, cur.mean_solvetime_first720);
        // Both settle within 10% of the new equilibrium in this model;
        // the block-count vs wall-clock difference between the two is a
        // measured result recorded in the README, not an assumption here.
        assert!(ase.recovery_blocks.is_some() && cur.recovery_blocks.is_some());
        assert!(ase.recovery_secs.unwrap() > 0.0 && cur.recovery_secs.unwrap() > 0.0);
    }

    #[test]
    fn current_daa_bootstrap_is_equilibrium() {
        let h = History::new(WINDOW + CURRENT_LAG + 1);
        assert!((current_daa(&h) - 1.0).abs() < 0.02);
    }

    #[test]
    fn surge_moves_difficulty_up_not_down() {
        let n = 360.0 / std::f64::consts::LN_2;
        for algo in [Algo::Current, Algo::Asert { lag: 15 }, Algo::Wtema { lag: 15 }] {
            let r = run(algo, "surge5x", 2880, n);
            assert!(r.diff_max > 3.0, "{} did not raise difficulty on surge: max {}", algo.name(), r.diff_max);
        }
    }
}
