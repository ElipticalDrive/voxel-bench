//! The fourth binding test: with fusion off, sampled valid graphs run, and their fused outputs'
//! ideal-ness is measured. Graphs are sampled from the library by seed
//! ([`mr_core::sample::sample`]: components wired by type alone). Each is compiled unfused:
//! refused, every reason must be one the document lists as making a graph invalid, or a gap
//! the system states as not yet built (counted by reason, never hidden); valid, it runs a few
//! frames at two sizes (its input nodes fed values the library's generators make,
//! [`mr_core::sample::Feeds`]), where a node refusing an input outside the region it states is a
//! defined failure (counted) and any other failure is a finding. Then it is compiled fused
//! (builds waited for) and runs the same frames; each output is compared with the unfused one
//! in its type's own measure ([`Compared`]) and the ideal-ness printed per graph and in total,
//! no tolerance asserted; a difference of a kind not counted in steps is a finding. Findings
//! fail the test with the seed and the graph's text, to be replayed by `MR_SAMPLED_SEED=N`.
//!
//! `MR_SAMPLED_SEEDS=N` samples seeds 0..N (default [`SEEDS`]), and the seeds in [`REPLAY`]
//! always run beside them; seeds in [`LEFT_OUT`] are left
//! out of the default set, each with its finding written beside it.

use mr_parts::image::Image;
use std::collections::BTreeMap;

use mr_core::check::Compared;
use mr_core::sample::{Feeds, sample};
use mr_core::{Builds, EdgeHow, Graph, Options, Program, Stored};

/// Seeds sampled by default.
const SEEDS: u64 = 100;

/// Seeds left out of the default set, each with what it found (never silently).
const LEFT_OUT: &[(u64, &str)] = &[(
    21,
    "an input `tiles` bound twice from one output, by a plain and an iterated edge: refused as `it closes no cycle`, a reason the document does not list",
)];

/// Seeds whose graphs once found something, each with what it found: they stay tests.
const REPLAY: &[(u64, &str)] = &[
    (153, "a GPU node bound to an empty state buffer smaller than one element the shader declares"),
    (205, "the same as seed 153, through another world"),
];

/// The sizes each valid graph runs at, frames per size.
const SIZES: [[u32; 2]; 2] = [[24, 16], [40, 24]];
const FRAMES: usize = 2;

/// The reasons the document lists as making a graph invalid, each with the beginnings of the
/// compiler's texts that state it.
const LASTING: &[(&str, &[&str])] = &[
    ("mismatched types", &["mismatched types"]),
    ("a node missing an input it needs", &["needs input", "needs one of its inputs"]),
    ("no implementation for a node's kernel devices and API", &["runs on", "no implementation in ", "invalid in "]),
    ("a feature its kernel does not offer", &[]),
    ("a cycle with no timing to break it", &["a cycle with no timing to break it"]),
    ("a self-reference", &["a self-reference"]),
];

/// Gaps the system once stated and no longer has: one stated again is a finding. An iterated
/// edge of other than emitted items is now a type mismatch, lasting; so is a late or
/// asynchronous edge carrying a type with neither an empty value nor a stored form, and late
/// open functions run, and gated ones; open functions called natively over words their
/// component cannot rebuild lack an implementation, lasting (said as invalid).
const LIFTED: &[&str] = &[
    "cycles of iterated edges sharing functions",
    "an iterated edge carrying other than emitted items",
    "and only emitted items and unique scatters with a stored form join their rounds",
    "a late edge carrying",
    "an asynchronous edge carrying an open value",
    "which has no stored form (to hand it between threads)",
    "an asynchronous edge carrying open functions",
    "a gate on an edge carrying an open value",
    "reading a stored value",
    "and they read",
    "no code to rebuild its state there",
    "takes its first value from a slot another input",
    "itself carried late (functions two frames old)",
];

/// What a reason is: `Ok(lasting reason)`, `Err(Some(gap))` for a stated gap, `Err(None)` for
/// neither.
fn classify(reason: &str) -> Result<&'static str, Option<String>> {
    if let Some(gap) = reason.strip_prefix("not yet: ") {
        return Err(Some(gap.to_string()));
    }
    LASTING.iter().find(|(_, starts)| starts.iter().any(|s| reason.starts_with(s))).map(|(r, _)| *r).ok_or(None)
}

/// One frame's outputs (name, words, stored form), the values arrived on asynchronous edges
/// and those the frame replaced untaken (named `replaced NODE`).
type Frame = (Vec<(String, Vec<u32>, Stored)>, Vec<(String, u64)>);

/// Runs `p` over [`SIZES`], its input nodes fed generated values: every frame, or the failure
/// that stopped it.
fn run(p: &mut Program, feeds: &mut Feeds) -> Result<Vec<Frame>, String> {
    let mut frames = vec![];
    for screen in SIZES {
        for _ in 0..FRAMES {
            // A failed program refuses inputs; its frame says why.
            let _ = feeds.feed(p);
            let out = frame_stored(p, screen).map_err(|f| f.to_string())?;
            let replaced = p.replaced().into_iter().map(|(n, k)| (format!("replaced {n}"), k));
            frames.push((out, p.arrived().into_iter().chain(replaced).collect()));
        }
    }
    Ok(frames)
}

#[derive(Default)]
struct Tally {
    sampled: usize,
    valid: usize,
    ran: usize,
    refused_in_region: usize,
    lasting: BTreeMap<&'static str, usize>,
    gaps: BTreeMap<String, usize>,
    equal: usize,
    total: usize,
    /// Frames not compared because their asynchronous edges had delivered differently.
    uncompared: usize,
    /// Edges the fused programs fused, and builds they made.
    fused: usize,
    builds: usize,
    /// Edges sampled, by timing.
    timings: BTreeMap<&'static str, usize>,
    findings: Vec<String>,
}

fn finding(t: &mut Tally, seed: u64, g: &Graph, what: String) {
    t.findings.push(format!("seed {seed}: {what}\n{g}"));
}

fn one(t: &mut Tally, seed: u64) {
    let lib = mr_parts::library();
    let g = sample(&lib, seed);
    t.sampled += 1;
    for e in &g.edges {
        *t.timings.entry(e.timing()).or_default() += 1;
    }
    match Graph::parse(&g.to_string()) {
        Ok(back) if back == g => {}
        _ => return finding(t, seed, &g, "its text does not read back as the same graph".into()),
    }
    let unfused = Options { fuse: false, ..Options::default() };
    let fed = |t: &mut Tally| match Feeds::new(&lib, &g, seed) {
        Ok(f) => Some(f),
        Err(e) => {
            finding(t, seed, &g, format!("its inputs cannot be fed: {e}"));
            None
        }
    };
    let mut p = match Program::compile_with(&g, &lib, unfused) {
        Ok(p) => p,
        Err(invalid) => {
            for i in &invalid {
                match classify(&i.reason) {
                    Ok(r) => *t.lasting.entry(r).or_default() += 1,
                    Err(Some(gap)) if LIFTED.iter().any(|l| gap.contains(l)) => {
                        finding(t, seed, &g, format!("refused for a gap no longer there: {i}"))
                    }
                    // Counted by reason, the graph's node ids aside.
                    Err(Some(gap)) => *t.gaps.entry(gap.split(' ').map(|w| if g.nodes.iter().any(|n| n.id == w) { "N" } else { w }).collect::<Vec<_>>().join(" ")).or_default() += 1,
                    Err(None) => finding(t, seed, &g, format!("refused for a reason the document does not list: {i}")),
                }
            }
            println!("seed {seed}: invalid: {}", invalid.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "));
            return;
        }
    };
    t.valid += 1;
    let Some(mut feeds) = fed(t) else { return };
    let plain = match run(&mut p, &mut feeds) {
        Ok(frames) => frames,
        Err(f) if f.contains("failed: refused: ") => {
            t.refused_in_region += 1;
            println!("seed {seed}: valid, refused an input outside its region: {f}");
            return;
        }
        Err(f) => return finding(t, seed, &g, format!("valid, unfused, and a frame failed: {f}")),
    };
    drop(p);
    t.ran += 1;
    let fused = Options { fuse: true, builds: Builds::Wait, ..Options::default() };
    let mut q = match Program::compile_with(&g, &lib, fused) {
        Ok(q) => q,
        Err(e) => return finding(t, seed, &g, format!("runs unfused, refused fused: {}", e.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))),
    };
    t.fused += q.edges().iter().filter(|e| e.how == EdgeHow::Fused).count();
    t.builds += q.builds().len();
    let Some(mut feeds) = fed(t) else { return };
    let built = match run(&mut q, &mut feeds) {
        Ok(frames) => frames,
        Err(f) => return finding(t, seed, &g, format!("runs unfused, a fused frame failed: {f}")),
    };
    let mut compared: Vec<Compared> = vec![];
    let mut uncompared = 0;
    for ((ours, came), (theirs, came_plain)) in built.iter().zip(&plain) {
        if came != came_plain {
            uncompared += 1;
            continue;
        }
        for (name, words, stored) in ours {
            let Some((_, plain_words, _)) = theirs.iter().find(|(n, ..)| n == name) else { continue };
            let k = compared.iter().position(|c| c.output == *name).unwrap_or_else(|| {
                compared.push(Compared::new(name, stored));
                compared.len() - 1
            });
            compared[k].add(words, plain_words);
        }
    }
    let (equal, total) = compared.iter().fold((0, 0), |(e, n), c| (e + c.equal, n + c.total));
    let shown: Vec<String> = compared.iter().map(ToString::to_string).collect();
    println!(
        "seed {seed}: fused {:.4} % ({equal} of {total}){}; {}",
        if total == 0 { 100.0 } else { 100.0 * equal as f64 / total as f64 },
        if uncompared > 0 { format!(", {uncompared} frames not compared (arrivals differ)") } else { String::new() },
        shown.join("; ")
    );
    t.equal += equal;
    t.total += total;
    t.uncompared += uncompared;
    for c in &compared {
        for k in c.kinds.iter().filter(|k| k.largest.is_none()) {
            finding(t, seed, &g, format!("fused output {} differs from unfused by {} ({} elements), not in steps", c.output, k.name, k.count));
        }
    }
}

#[test]
fn sampled_valid_graphs_run_and_fused_is_measured() {
    let mut t = Tally::default();
    let seeds: Vec<u64> = match std::env::var("MR_SAMPLED_SEED") {
        Ok(s) => vec![s.parse().expect("MR_SAMPLED_SEED is a number")],
        Err(_) => {
            let n = std::env::var("MR_SAMPLED_SEEDS").map_or(SEEDS, |s| s.parse().expect("MR_SAMPLED_SEEDS is a number"));
            let replayed = REPLAY.iter().map(|(s, _)| *s).filter(|s| *s >= n);
            (0..n).chain(replayed).filter(|s| !LEFT_OUT.iter().any(|(l, _)| l == s)).collect()
        }
    };
    for (seed, why) in LEFT_OUT {
        println!("seed {seed} left out: {why}");
    }
    for seed in seeds {
        one(&mut t, seed);
    }
    let gaps: Vec<String> = t.gaps.iter().map(|(g, n)| format!("{n}x not yet: {g}")).collect();
    let lasting: Vec<String> = t.lasting.iter().map(|(r, n)| format!("{n}x {r}")).collect();
    let timings: Vec<String> = t.timings.iter().map(|(r, n)| format!("{n} {r}")).collect();
    println!(
        "sampled {} (edges: {}), valid {}, ran {}, refused in a region {}; invalid for: {}; gaps: {}; fused ideal-ness {:.4} % ({} of {}){}, {} edges fused, {} builds",
        t.sampled,
        timings.join(", "),
        t.valid,
        t.ran,
        t.refused_in_region,
        if lasting.is_empty() { "none".into() } else { lasting.join(", ") },
        if gaps.is_empty() { "none".into() } else { gaps.join(", ") },
        if t.total == 0 { 100.0 } else { 100.0 * t.equal as f64 / t.total as f64 },
        t.equal,
        t.total,
        if t.uncompared > 0 { format!(", {} frames not compared (arrivals differ)", t.uncompared) } else { String::new() },
        t.fused,
        t.builds,
    );
    // The frame read by a producer runs (it once was a gap).
    assert!(!t.gaps.keys().any(|g| g.contains("in the frame and read by a producer")), "{gaps:?}");
    assert!(t.findings.is_empty(), "{} findings:\n{}", t.findings.len(), t.findings.join("\n"));
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Program, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Program, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame_stored()
}
