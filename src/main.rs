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
        // Participation oscillation (the shape sech1 asked the Lab to
        // test, per the December meeting reports): miners join and
        // leave on a short cycle — hashrate alternates every 120
        // blocks (~4 h) between 0.5x and 1.5x. Shorter period and
        // smaller swing than "switching", so the algorithms cannot
        // settle at either level.
        "oscillate" => {
            if (block / 120) % 2 == 0 { 0.5 } else { 1.5 }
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
    mean_solvetime_low_phase: f64,
    mean_solvetime_high_phase: f64,
    track_err: f64,
}

/// Phase means (hashrate below 1.0 vs at/above 1.0) and the mean
/// absolute log tracking error |ln(difficulty / hashrate_multiple)|:
/// how far difficulty sits from the level the present hashrate
/// would set, averaged over the run. 0 is perfect tracking.
fn phase_stats(solvetimes: &[f64], diffs: &[f64], scenario: &str) -> (f64, f64, f64) {
    let (mut lo, mut lo_n, mut hi, mut hi_n, mut te) = (0.0, 0usize, 0.0, 0usize, 0.0);
    for (b, (st, d)) in solvetimes.iter().zip(diffs.iter()).enumerate() {
        let hr = hashrate(scenario, b);
        if hr < 1.0 { lo += st; lo_n += 1; } else { hi += st; hi_n += 1; }
        te += (d / hr).ln().abs();
    }
    (if lo_n > 0 { lo / lo_n as f64 } else { f64::NAN },
     if hi_n > 0 { hi / hi_n as f64 } else { f64::NAN },
     te / solvetimes.len() as f64)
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
    let recovery = if scenario == "switching" || scenario == "oscillate" {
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
    let (lo_m, hi_m, te) = phase_stats(&solvetimes, &diffs, scenario);
    RunResult {
        mean_solvetime_first720: mean_first,
        mean_solvetime_all: mean_all,
        recovery_blocks: recovery,
        recovery_secs,
        diff_min: diffs.iter().cloned().fold(f64::INFINITY, f64::min),
        diff_max: diffs.iter().cloned().fold(0.0, f64::max),
        mean_solvetime_low_phase: lo_m,
        mean_solvetime_high_phase: hi_m,
        track_err: te,
    }
}

/// SplitMix64: small deterministic PRNG for the Monte Carlo mode, so
/// every stochastic run in the record reproduces byte-for-byte from
/// its seed.
struct SplitMix64(u64);
impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    /// Exponential sample with the given mean (Poisson block arrivals):
    /// the stochastic counterpart of the expected-value model's
    /// solvetime = difficulty / hashrate.
    fn exp_sample(&mut self, mean: f64) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64; // [0,1)
        -mean * (1.0 - u).ln()
    }
}

/// One Monte Carlo run: identical scenario and algorithm path as
/// `run`, but each block's solvetime is an exponential draw around the
/// expected value instead of the expected value itself. Timestamps
/// stay monotonic by construction (draws are positive).
fn run_mc(algo: Algo, scenario: &str, blocks: usize, n: f64, rng: &mut SplitMix64) -> RunResult {
    let mut h = History::new(WINDOW + CURRENT_LAG + 1);
    let mut solvetimes = Vec::with_capacity(blocks);
    let mut diffs = Vec::with_capacity(blocks);
    for b in 0..blocks {
        let d = algo.next(&h, n);
        let hr = hashrate(scenario, b) / TARGET;
        let solvetime = rng.exp_sample(d / hr);
        h.push(solvetime, d);
        solvetimes.push(solvetime);
        diffs.push(d);
    }
    let first = &solvetimes[..720.min(blocks)];
    let mean_first = first.iter().sum::<f64>() / first.len() as f64;
    let mean_all = solvetimes.iter().sum::<f64>() / blocks as f64;
    let recovery = if scenario == "switching" || scenario == "oscillate" {
        None
    } else {
        let eq = hashrate(scenario, blocks - 1);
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
    let (lo_m, hi_m, te) = phase_stats(&solvetimes, &diffs, scenario);
    RunResult {
        mean_solvetime_first720: mean_first,
        mean_solvetime_all: mean_all,
        recovery_blocks: recovery,
        recovery_secs,
        diff_min: diffs.iter().cloned().fold(f64::INFINITY, f64::min),
        diff_max: diffs.iter().cloned().fold(0.0, f64::max),
        mean_solvetime_low_phase: lo_m,
        mean_solvetime_high_phase: hi_m,
        track_err: te,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let mut blocks = 2880usize;
    let mut halflife_blocks = 360.0f64; // 12 h at 120 s target (#165 config)
    let mut mc_runs = 0usize;
    let mut seed = 0xDAA_2026_1219u64;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--blocks" => { i += 1; blocks = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(2880); }
            "--halflife-blocks" => { i += 1; halflife_blocks = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(360.0); }
            "--mc" => { i += 1; mc_runs = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(0); }
            "--seed" => { i += 1; seed = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(seed); }
            "--help" | "-h" => {
                println!("usage: monero-daa-compare [--blocks N] [--halflife-blocks H] [--mc RUNS [--seed S]]");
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
    if mc_runs > 0 {
        // Monte Carlo mode: Poisson arrivals around the same expected
        // values, common random numbers across algorithms (run index r
        // uses the same seed for every algorithm, so the paired
        // comparisons below share one noise stream per run).
        println!("# monero-daa-compare — MONTE CARLO mode: Poisson (exponential) solvetimes, {mc_runs} runs per cell, seed {seed:#x}, common random numbers across algorithms");
        println!("# N (ASERT/WTEMA smoothing) = {n:.1} from half-life {halflife_blocks} blocks; blocks per run = {blocks}");
        println!("# limits: honest miners, no selfish mining, no timestamp manipulation — see README");
        for scenario in ["steady", "drop50", "drop90", "surge5x", "switching", "oscillate"] {
            println!("\n## scenario: {scenario}");
            println!("algo,mean_first720_s,mean_all_s,recovery_rate,mean_recovery_blocks,mean_recovery_hours,mean_low_phase_s,mean_high_phase_s,mean_track_err");
            for algo in algos {
                let mut mf = 0.0;
                let mut ma = 0.0;
                let mut rec_b = 0.0;
                let mut rec_h = 0.0;
                let mut rec_n = 0usize;
                let mut lo_a = 0.0;
                let mut hi_a = 0.0;
                let mut te_a = 0.0;
                for r in 0..mc_runs {
                    let mut rng = SplitMix64(seed.wrapping_add(r as u64));
                    let res = run_mc(algo, scenario, blocks, n, &mut rng);
                    mf += res.mean_solvetime_first720;
                    ma += res.mean_solvetime_all;
                    lo_a += res.mean_solvetime_low_phase;
                    hi_a += res.mean_solvetime_high_phase;
                    te_a += res.track_err;
                    if let (Some(b), Some(s)) = (res.recovery_blocks, res.recovery_secs) {
                        rec_b += b as f64;
                        rec_h += s / 3600.0;
                        rec_n += 1;
                    }
                }
                let rate = rec_n as f64 / mc_runs as f64;
                let rb = if rec_n > 0 { format!("{:.0}", rec_b / rec_n as f64) } else { "none".into() };
                let rh = if rec_n > 0 { format!("{:.1}", rec_h / rec_n as f64) } else { "none".into() };
                println!("{},{:.1},{:.1},{:.2},{},{},{:.1},{:.1},{:.4}",
                    algo.name(), mf / mc_runs as f64, ma / mc_runs as f64, rate, rb, rh,
                    lo_a / mc_runs as f64, hi_a / mc_runs as f64, te_a / mc_runs as f64);
            }
        }
        // Paired sensitivity: the expected-value model's headline
        // comparative claim for drop90 is that ASERT's first-720 mean
        // solvetime sits materially below the current rule's. Count,
        // per shared noise stream, how often that ordering survives
        // Poisson noise.
        println!("\n## paired-claim: drop90 first720 mean solvetime, ASERT below current");
        for (label, a) in [("asert(lag0)", Algo::Asert { lag: 0 }), ("asert(lag30)", Algo::Asert { lag: 30 })] {
            let mut below = 0usize;
            for r in 0..mc_runs {
                let mut rng1 = SplitMix64(seed.wrapping_add(r as u64));
                let cur = run_mc(Algo::Current, "drop90", blocks, n, &mut rng1);
                let mut rng2 = SplitMix64(seed.wrapping_add(r as u64));
                let ase = run_mc(a, "drop90", blocks, n, &mut rng2);
                if ase.mean_solvetime_first720 < cur.mean_solvetime_first720 {
                    below += 1;
                }
            }
            println!("{label}: {below}/{mc_runs} runs");
        }
        println!("\n## paired-claim: oscillate track_err, candidate below current");
        for (label, a) in [("asert(lag0)", Algo::Asert { lag: 0 }), ("asert(lag15)", Algo::Asert { lag: 15 }), ("asert(lag30)", Algo::Asert { lag: 30 }), ("wtema(lag0)", Algo::Wtema { lag: 0 }), ("wtema(lag15)", Algo::Wtema { lag: 15 }), ("wtema(lag30)", Algo::Wtema { lag: 30 })] {
            let mut below = 0usize;
            for r in 0..mc_runs {
                let mut rng1 = SplitMix64(seed.wrapping_add(r as u64));
                let cur = run_mc(Algo::Current, "oscillate", blocks, n, &mut rng1);
                let mut rng2 = SplitMix64(seed.wrapping_add(r as u64));
                let cand = run_mc(a, "oscillate", blocks, n, &mut rng2);
                if cand.track_err < cur.track_err {
                    below += 1;
                }
            }
            println!("{label}: {below}/{mc_runs} runs");
        }
        return ExitCode::SUCCESS;
    }
    for scenario in ["steady", "drop50", "drop90", "surge5x", "switching", "oscillate"] {
        println!("\n## scenario: {scenario}");
        println!("algo,mean_solvetime_first720_s,mean_solvetime_all_s,recovery_blocks,recovery_hours,diff_min,diff_max,mean_solvetime_low_phase_s,mean_solvetime_high_phase_s,track_err");
        for algo in algos {
            let r = run(algo, scenario, blocks, n);
            let rec = r.recovery_blocks.map(|v| v.to_string()).unwrap_or_else(|| "none".into());
            let rech = r.recovery_secs.map(|v| format!("{:.1}", (v / 3600.0).max(0.0))).unwrap_or_else(|| "none".into());
            println!("{},{:.1},{:.1},{},{},{:.4},{:.4},{:.1},{:.1},{:.4}",
                algo.name(), r.mean_solvetime_first720, r.mean_solvetime_all, rec, rech, r.diff_min, r.diff_max,
                r.mean_solvetime_low_phase, r.mean_solvetime_high_phase, r.track_err);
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
    fn oscillate_phase_stats_are_finite_and_ordered() {
        let n = 360.0 / std::f64::consts::LN_2;
        for algo in [Algo::Current, Algo::Asert { lag: 0 }, Algo::Wtema { lag: 0 }] {
            let r = run(algo, "oscillate", 2880, n);
            assert!(r.mean_solvetime_low_phase.is_finite() && r.mean_solvetime_high_phase.is_finite());
            assert!(r.track_err > 0.0 && r.track_err < 2.0, "{} track_err {}", algo.name(), r.track_err);
            // Low-hashrate phases must not solve faster than high ones.
            assert!(r.mean_solvetime_low_phase > r.mean_solvetime_high_phase,
                "{} low {} !> high {}", algo.name(), r.mean_solvetime_low_phase, r.mean_solvetime_high_phase);
        }
    }

    #[test]
    fn current_daa_bootstrap_is_equilibrium() {
        let h = History::new(WINDOW + CURRENT_LAG + 1);
        assert!((current_daa(&h) - 1.0).abs() < 0.02);
    }

    #[test]
    fn mc_steady_state_stays_near_target() {
        // Seeded, so deterministic: with Poisson arrivals at the
        // equilibrium hashrate, the current rule's mean solvetime over
        // one run must sit near the target (sampling noise over 2880
        // blocks is a few seconds, far inside the 10% band).
        let n = 360.0 / std::f64::consts::LN_2;
        let mut rng = SplitMix64(0xDAA_2026_1219);
        let r = run_mc(Algo::Current, "steady", 2880, n, &mut rng);
        assert!((r.mean_solvetime_all - TARGET).abs() < 12.0,
            "mc steady mean solvetime {} not within 10% of target", r.mean_solvetime_all);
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
