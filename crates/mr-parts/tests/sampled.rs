//! The fourth binding test: with fusion off, sampled valid structures run, and their fused outputs'
//! ideal-ness is measured. Structures are sampled from the library by seed
//! ([`mr_core::sample::sample`]: components wired by type alone). Each is compiled unfused:
//! refused, every reason must be one the document lists as making a structure invalid (any other,
//! "not yet" included, is a finding); valid, it runs a few
//! frames at each of a few sizes its seed gives (changing while it runs, no elements among them,
//! an input stating one sometimes of its own: [`mr_core::sample::sizes`]; its input nodes fed
//! values the library's generators make, [`mr_core::sample::Feeds`]), where a node refusing an
//! input outside the region it states is a defined failure (counted) and any other failure is a
//! finding. A structure is drawn asking for no feature, so what the world's lights light and the
//! media are asked for where it holds them ([`asking`]), else nothing of them would run. Then it is
//! compiled fused (builds waited for) and runs the same frames, both on a
//! deterministic schedule ([`compared`]); each output is compared with the unfused one
//! in its type's own measure ([`Compared`]) and the ideal-ness printed per structure and in total,
//! no tolerance asserted, with how many structures fused an edge (at least [`FUSING`] in a full
//! run: further seeds sampled until so many did, bounded, their findings kept; per structure the
//! components drawn and why each stored edge is not fused printed); a difference of a kind not
//! counted in steps is a finding.
//!
//! What the compiler does to a structure beside fusing it is held to the same structure run without
//! it, on the same frames ([`Change`]). Bit for bit: the options that change no result turned off
//! all at once ([`plainly`]: values skipped, words written, rounds joined and code folded, parts
//! merged), and a node split over a work group of two ([`split`], the first that can be). As
//! far as its components are exact: the nodes a structure draws on a device brought to the host
//! ([`home`]), equal where each of them is ([`exact`]), else measured, a difference of a kind
//! not counted in steps a finding (how roundings add up along a structure no component states). A
//! fault planted for each change is caught.
//!
//! Findings fail the test, each with its structure held as a program (its seed, the sizes it ran at
//! and the program building it, [`Held`]) to paste into [`REPLAY`] or [`LEFT_OUT`];
//! `MR_SAMPLED_SEED=N` samples seed N alone, its structure printed before it runs.
//!
//! `MR_SAMPLED_SEEDS=N` samples seeds 0..N (default [`SEEDS`]). A seed's structure changes as the
//! library grows, so a finding holds its structure, never its seed alone: the structures in
//! [`REPLAY`] run as their own test; the seeds of the structures in [`LEFT_OUT`] are left out of
//! the default set, each with its finding said, and an entry whose seed draws another structure now
//! is a finding.

use std::collections::BTreeMap;

use mr_testing::{built, end, link, node_of};
use mr_core::check::Compared;
use mr_core::feed::Generated;
use mr_core::guard::Records;
use mr_core::sample::{Feeds, NODES, draws, sample, sample_from, sizes};
use mr_core::structure::{NodeSpec, Structure, written};
use mr_core::{
    Access, Builds, Component, Domain, DynNode, EdgeHow, EdgeOf, FnDecl, BuiltStructure, InputElement, Io, Library, Meaning, Merge,
    MetaField, MetaValue, NodeType, Options, Out, Port, Program, Read, Stored, UnitSpec, Write, input,
};
use std::sync::OnceLock;
use std::time::Duration;

/// Seeds sampled by default.
const SEEDS: u64 = 100;

/// Structures that fused an edge a full run asks for (a tenth of [`SEEDS`]): fewer among the seeds
/// sampled, further seeds are sampled until so many did, up to [`FURTHEST`].
const FUSING: usize = 10;

/// The seed further sampling stops before.
const FURTHEST: u64 = 10 * SEEDS;

/// A structure a finding was about, held as the program building it (a seed draws another structure
/// whenever the library grows, so an entry never holds a seed alone), as a finding prints it
/// ([`held`]).
struct Held {
    /// What was found.
    found: &'static str,
    /// The seed its inputs are fed values of, and that drew it.
    seed: u64,
    /// The sizes it runs at one after the other, `; ` between them, each its inputs stating a
    /// size as `NAME WxH`, `, ` between them, `-` for none.
    sizes: &'static str,
    program: fn(&Structure),
}

impl Held {
    /// Its structure and the sizes it runs at.
    fn read(&self) -> (BuiltStructure, Vec<Size>) {
        let g = built(self.program);
        let sizes = sizes_of(&g, self.sizes).unwrap_or_else(|e| panic!("the structure held of seed {}: {e}", self.seed));
        (g, sizes)
    }
}

/// Structures whose seeds are left out of the default set, each with what it found (never
/// silently); an entry whose seed no longer draws its structure is a finding.
const LEFT_OUT: &[Held] = &[];

/// Structures that once found something: they stay tests.
const REPLAY: &[Held] = &[
    Held {
        found: "runs unfused, a fused frame failed: n1.hits failed: panicked: binding 1 is not a alloc::sync::Arc<alloc::vec::Vec<mr_parts::edges::triangles::Triangle>>",
        seed: 144,
        sizes: "i0 12x16, i2 12x16; i0 26x6, i2 7x11; i0 5x22, i2 5x22",
        program: |s| {
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("world").named("i1");
            let i2 = s.input("camera data").named("i2");
            let n0 = s.node("lit_shade").named("n0");
            let n1 = s.node("triangle_rays").named("n1").knob("edge", 0).knob("tie", 1).knob("plane", 0);
            let n2 = s.node("orthographic_reference").named("n2");
            let n3 = s.node("height_march").named("n3");
            let n4 = s.node("faces_to_triangles").named("n4");
            let n5 = s.node("height_mips").named("n5");
            let n6 = s.node("met_faces").named("n6");
            let n7 = s.node("light_rays").named("n7");
            let n8 = s.node("ambient_occlusion").named("n8");
            n0.read("hits", n1.out("hits"));
            n0.read("view", i0);
            n0.read("materials", i1);
            n0.read("sky", i1);
            n0.read("lights", i1);
            n0.read("camera", n2.out("camera"));
            n0.read("share", n7.out("share"));
            n7.read("hits", n1.out("hits"));
            n7.read("view", i0);
            n7.read("camera", n2.out("camera"));
            n7.read("lights", i1);
            n7.read("query", n3.out("query"));
            n0.read("openness", n8.out("openness"));
            n8.read("view", i0);
            n8.read("query", n3.out("query"));
            n1.read("triangles", n4.out("triangles"));
            n1.read("camera", n2.out("camera"));
            n1.read("view", i0);
            n2.read("view", i2);
            n3.read("heightfield", n5.out("heightfield"));
            n4.read("faces", n6.out("faces"));
            n4.read("view", i0);
            n5.read("changes", i1).asynchronous();
            n6.read("hits", n1.out("hits")).late();
            n6.read("last", n6.out("faces")).late();
            n6.read("volume", n5.out("filled"));
            n6.read("drawn", n1.out("hits")).late();
            s.output(n0.out("colour")).named("n0_colour");
            s.output(n4.out("triangles")).named("n4_triangles");
        },
    },
    Held {
        found: "a GPU node bound to an empty state buffer smaller than one element the shader declares",
        seed: 153,
        sizes: "i0 13x25; i0 19x24; i0 25x8",
        program: |s| {
            let k_gpu = s.unit(&["gpu"]).named("k_gpu");
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("world").named("i1");
            let n0 = s.node("query_probe").named("n0").within(k_gpu).api("wgsl").knob("seed", 47341);
            let n1 = s.node("hardware_cell_query").named("n1").api("scalar");
            n0.read("query", n1.out("query"));
            n0.read("view", i0);
            n1.read("changes", i1).asynchronous();
            s.output(n0.out("hits")).named("n0_hits");
        },
    },
    Held {
        found: "the same as seed 153 through another world (then the node test_world, now an input)",
        seed: 205,
        sizes: "i1 32x3; i1 10x1; i1 5x26",
        program: |s| {
            let k_gpu = s.unit(&["gpu"]).named("k_gpu");
            let i0 = s.input("world").named("i0");
            let i1 = s.input("camera data").named("i1");
            let i2 = s.input("world").named("i2");
            let i3 = s.input("world").named("i3");
            let n0 = s.node("query_probe").named("n0").within(k_gpu).api("wgsl").knob("seed", 61660);
            let n1 = s.node("hardware_cell_query").named("n1").api("scalar");
            let n3 = s.node("material_shade").named("n3").api("scalar");
            n0.read("query", n1.out("query"));
            n1.read("changes", i0).asynchronous();
            n0.read("view", i1);
            n3.read("hits", n0.out("hits"));
            n3.read("view", i1);
            n3.read("materials", i2);
            n3.read("sky", i3);
            s.output(n3.out("colour")).named("n3_colour");
            s.output(n0.out("hits")).named("n0_hits");
        },
    },
    Held {
        found: "a march by screen columns panicked at an output of columns without rows",
        seed: 1161,
        sizes: "i0 7x0, i1 7x0; i0 9x16, i1 15x15; i0 5x5, i1 5x5",
        program: |s| {
            let k_gpu = s.unit(&["gpu"]).named("k_gpu");
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("camera data").named("i1");
            let i2 = s.input("world").named("i2");
            let n0 = s.node("column_march").named("n0").knob("tilt", 1);
            let n1 = s.node("pinhole_camera").named("n1").within(k_gpu).api("wgsl");
            let n2 = s.node("top_surface").named("n2").knob("update", 0);
            n0.read("camera", n1.out("camera"));
            n0.read("heightfield", n2.out("heightfield"));
            n0.read("view", i0);
            n1.read("view", i1);
            n2.read("changes", i2).late();
            s.output(n0.out("hits")).named("n0_hits");
        },
    },
    Held {
        found: "a late value not fitted to its grid, read by a writer compiled into its reader",
        seed: 3557,
        sizes: "i0 20x24, i1 5x12, i2 9x14; i0 12x5, i1 12x5, i2 14x9; i0 5x12, i1 5x12, i2 6x6",
        program: |s| {
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("camera data").named("i1");
            let i2 = s.input("camera data").named("i2");
            let n1 = s.node("tone_curve").named("n1").api("scalar");
            let n2 = s.node("tone_reference").named("n2").api("scalar");
            let n3 = s.node("tone_reference").named("n3");
            let n4 = s.node("tone_curve").named("n4").api("scalar");
            let n5 = s.node("tone_curve").named("n5").api("scalar");
            n1.read("view", i2);
            n1.read("colour", n2.out("colour"));
            n2.read("colour", n3.out("colour"));
            n2.read("view", i0);
            n3.read("colour", n4.out("colour"));
            n3.read("view", i1);
            n4.read("colour", n5.out("colour"));
            n4.read("view", i2);
            n5.read("colour", n4.out("colour")).late();
            n5.read("view", i2);
            s.output(n1.out("colour")).named("n1_toned");
        },
    },
    Held {
        found: "a walk in WGSL over a late octree, called by rays on the cpu: 431 of 1308 hits differed fused",
        seed: 5,
        sizes: "i0 27x11, i1 27x11, i3 27x11; i0 11x27, i1 11x27, i3 11x27; i0 2x30, i1 2x30, i3 2x30",
        program: |s| {
            let k_gpu = s.unit(&["gpu"]).named("k_gpu");
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("camera data").named("i1");
            let i2 = s.input("world").named("i2");
            let i3 = s.input("camera data").named("i3");
            let n0 = s.node("pixel_rays").named("n0").api("scalar");
            let n1 = s.node("pinhole_reference").named("n1");
            let n2 = s.node("octree_restart_walk").named("n2").within(k_gpu).api("wgsl");
            let n3 = s.node("sparse_octree").named("n3");
            let n4 = s.node("volume_probe").named("n4").api("scalar").knob("seed", 25377);
            n0.read("camera", n1.out("camera"));
            n0.read("query", n2.out("query"));
            n0.read("view", i0);
            n1.read("view", i1);
            n2.read("volume", n3.out("volume")).late();
            n3.read("changes", i2).late();
            n4.read("volume", n3.out("volume"));
            n4.read("view", i3);
            s.output(n0.out("hits")).named("n0_hits");
            s.output(n4.out("samples")).named("n4_samples");
        },
    },
    Held {
        found: "runs unfused, a fused frame failed: corner_discover's built code took its query as holding the parts its hits hold, the query holding none (its writer on the GPU, the query called, not compiled in)",
        seed: 37,
        sizes: "i0 7x28, i1 7x28, i2 7x28; i0 22x15, i1 19x12, i2 22x15; i0 12x16, i1 12x16, i2 12x16",
        program: |s| {
            let k_gpu = s.unit(&["gpu"]).named("k_gpu");
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("camera data").named("i1");
            let i2 = s.input("camera data").named("i2");
            let i3 = s.input("world").named("i3");
            let n0 = s.node("volume_probe").named("n0").knob("seed", 1393);
            let n1 = s.node("rope_octree").named("n1").api("scalar");
            let n3 = s.node("corner_discover").named("n3").api("scalar");
            let n4 = s.node("panoramic_camera").named("n4").within(k_gpu).api("wgsl");
            let n5 = s.node("octree_restart_walk").named("n5").within(k_gpu).api("wgsl");
            n0.read("volume", n1.out("volume"));
            n0.read("view", i0).late();
            n1.read("changes", i3);
            n3.read("volume", n1.out("volume"));
            n3.read("camera", n4.out("camera"));
            n3.read("query", n5.out("query"));
            n3.read("tiles", n3.out("children")).late();
            n3.read("view", i1);
            n4.read("view", i2);
            n5.read("volume", n1.out("volume")).late();
            s.output(n3.out("hits")).named("n3_hits");
            s.output(n0.out("cursor")).named("n0_cursor");
        },
    },
    Held {
        found: "runs unfused, a fused frame failed: n3.cast failed: panicked: input 0 has no value this run",
        seed: 8,
        sizes: "i0 18x24; i0 16x28; i0 6x11",
        program: |s| {
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("world").named("i1");
            let n0 = s.node("lit_shade").named("n0").api("scalar");
            let n1 = s.node("corner_discover").named("n1").api("scalar");
            let n2 = s.node("pinhole_reference").named("n2").api("scalar");
            let n3 = s.node("dda").named("n3").api("scalar");
            let n4 = s.node("span_columns").named("n4");
            let n5 = s.node("shadow_map").named("n5").api("scalar");
            n0.read("hits", n1.out("hits"));
            n0.read("view", i0);
            n0.read("materials", i1);
            n0.read("sky", i1);
            n0.read("lights", i1);
            n0.read("camera", n2.out("camera"));
            n0.read("pictures", i1);
            n0.read("share", n5.out("share"));
            n5.read("hits", n1.out("hits"));
            n5.read("view", i0);
            n5.read("camera", n2.out("camera"));
            n5.read("lights", i1);
            n5.read("query", n3.out("query"));
            n1.read("camera", n2.out("camera"));
            n1.read("volume", n4.out("volume"));
            n1.read("query", n3.out("query"));
            n1.read("tiles", n1.out("children")).late();
            n1.read("view", i0);
            n2.read("view", i0);
            n3.read("volume", n4.out("volume"));
            n4.read("changes", i1).asynchronous();
            s.output(n0.out("colour")).named("n0_colour");
            s.output(n1.out("hits")).named("n1_hits");
        },
    },
    Held {
        found: "split, a late value joined of pieces kept the size it had before its grid changed: Split: frame 3: output n1_embossed differs at word 0 (Some(1065353216), was Some(1056964608))",
        seed: 45,
        sizes: "i0 4x1, i1 4x1, i2 4x1; i0 25x23, i1 25x23, i2 8x6; i0 16x14, i1 16x14, i2 16x14",
        program: |s| {
            let k_gpu = s.unit(&["gpu"]).named("k_gpu");
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("camera data").named("i1");
            let i2 = s.input("camera data").named("i2");
            let n0 = s.node("clamped_history").named("n0").within(k_gpu).api("wgsl").knob("space", 1);
            let n1 = s.node("emboss").named("n1").api("scalar");
            let n2 = s.node("channel_shift").named("n2").api("scalar");
            n0.read("colour", n0.out("colour")).late();
            n0.read("last", n1.out("colour")).late();
            n0.read("view", i0);
            n1.read("colour", n1.out("colour")).late();
            n1.read("view", i1).late();
            n2.read("colour", n0.out("colour"));
            n2.read("view", i2);
            s.output(n2.out("colour")).named("n2_shifted");
            s.output(n1.out("colour")).named("n1_embossed");
        },
    },
    Held {
        found: "split, a value handed on holding more parts than its readers read, fitted to another grid as if it held theirs: Split: frame 4: output n0_colour differs at word 0 (Some(1061855318), was Some(1061664081))",
        seed: 200,
        sizes: "i0 12x9; i0 9x30; i0 25x21",
        program: |s| {
            let i0 = s.input("camera data").named("i0");
            let i1 = s.input("world").named("i1");
            let n0 = s.node("lit_shade").named("n0").api("scalar");
            let n1 = s.node("query_probe").named("n1").api("scalar").knob("seed", 21860);
            let n2 = s.node("orthographic_reference").named("n2").api("scalar");
            let n3 = s.node("height_mip_march").named("n3").api("scalar");
            let n4 = s.node("top_surface").named("n4").api("scalar").knob("update", 1);
            let n5 = s.node("light_rays").named("n5").api("scalar");
            let n6 = s.node("corner_ao").named("n6").api("scalar");
            n0.read("hits", n1.out("hits"));
            n0.read("view", i0);
            n0.read("materials", i1);
            n0.read("sky", i1);
            n0.read("lights", i1);
            n0.read("camera", n2.out("camera"));
            n0.read("share", n5.out("share"));
            n5.read("hits", n1.out("hits"));
            n5.read("view", i0);
            n5.read("camera", n2.out("camera"));
            n5.read("lights", i1);
            n5.read("query", n3.out("query"));
            n0.read("openness", n6.out("openness"));
            n6.read("view", i0);
            n6.read("query", n3.out("query"));
            n1.read("query", n3.out("query"));
            n1.read("view", i0).late();
            n2.read("view", i0);
            n3.read("volume", n4.out("filled"));
            n4.read("changes", i1).asynchronous();
            s.output(n0.out("colour")).named("n0_colour");
            s.output(n1.out("hits")).named("n1_hits");
        },
    },
];

/// The seed of the structure [`REPLAY`] holds that runs on the host alone: the planted finding's.
const LATE_TONE: u64 = 3557;

/// How many sizes each valid structure runs at, the longest side of one, frames per size.
const SIZES: usize = 3;
const MOST: u32 = 32;
const FRAMES: usize = 2;

/// The reasons the document lists as making a structure invalid, each with the beginnings of the
/// compiler's texts that state it.
const LASTING: &[(&str, &[&str])] = &[
    ("mismatched types", &["mismatched types"]),
    ("a node missing an input it needs", &["needs input", "needs one of its inputs"]),
    ("no implementation for a node's unit devices and API", &["runs on", "no implementation in ", "invalid in "]),
    ("a feature its unit does not offer", &[]),
    ("a cycle with no timing to break it", &["a cycle with no timing to break it"]),
    ("a self-reference", &["a self-reference"]),
];

/// The lasting reason a reason is, if it is one; a refusal beginning "not yet" is none (the
/// system states no gap any more, so one is a finding).
fn classify(reason: &str) -> Option<&'static str> {
    LASTING.iter().find(|(_, starts)| starts.iter().any(|s| reason.starts_with(s))).map(|(r, _)| *r)
}

/// One frame's outputs (name, words, stored form), the values arrived on asynchronous edges
/// and those the frame replaced untaken (named `replaced NODE`).
type Frame = (Vec<(String, std::sync::Arc<[u32]>, Stored)>, Vec<(String, u64)>);

/// Per input node whose type states a size: its name, its type's port and the fields to set.
type Size = Vec<(String, Port, Vec<(String, f64)>)>;

/// The sizes structure `g` of seed `seed` runs at, one after the other.
fn sized(g: &BuiltStructure, seed: u64) -> Vec<Size> {
    let inputs: Vec<(String, String)> = mr_parts::inputs_of(g);
    let stating = mr_parts::dimensioned(&inputs);
    let port = |name: &str| input::stored_type(&mr_parts::library(), &g.inputs.iter().find(|i| i.name == name).unwrap().ty).unwrap();
    sizes(seed, SIZES, stating.len(), MOST)
        .into_iter()
        .map(|step| stating.iter().zip(step).map(|((name, d), size)| (name.clone(), port(name), d.set(size))).collect())
        .collect()
}

/// Of structure `g`, the sizes `text` writes (as [`Held`] does), or why it does not.
fn sizes_of(g: &BuiltStructure, text: &str) -> Result<Vec<Size>, String> {
    let inputs: Vec<(String, String)> = mr_parts::inputs_of(g);
    let stating = mr_parts::dimensioned(&inputs);
    let lib = mr_parts::library();
    let step = |step: &str| -> Result<Size, String> {
        let step = step.trim();
        if step == "-" {
            return Ok(vec![]);
        }
        step.split(", ")
            .map(|one| {
                let bad = || format!("`{one}` is no `NAME WxH`");
                let (name, size) = one.split_once(' ').ok_or_else(bad)?;
                let (w, h) = size.split_once('x').ok_or_else(bad)?;
                let size = [w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?];
                let (_, d) = stating.iter().find(|(n, _)| n == name).ok_or(format!("no input `{name}` states a size"))?;
                let ty = &g.inputs.iter().find(|i| i.name == name).expect("a stating input").ty;
                Ok((name.to_string(), input::stored_type(&lib, ty)?, d.set(size)))
            })
            .collect()
    };
    text.split("; ").map(step).collect()
}

/// `sizes` as [`Held`] writes them.
fn shown(sizes: &[Size]) -> String {
    let step = |step: &Size| {
        let one: Vec<String> = step.iter().map(|(n, _, f)| format!("{n} {}x{}", f[0].1, f[1].1)).collect();
        if one.is_empty() { "-".into() } else { one.join(", ") }
    };
    sizes.iter().map(step).collect::<Vec<_>>().join("; ")
}

/// Structure `g` of seed `seed` run over `sizes`, which found `what` (its first line), as an entry
/// of [`REPLAY`] or [`LEFT_OUT`] is written; or why no program builds it.
fn held(what: &str, seed: u64, g: &BuiltStructure, sizes: &[Size]) -> Result<String, String> {
    let (found, sizes) = (what.lines().next().unwrap_or(""), shown(sizes));
    let program = written(g, "", |_| None)?;
    let (_, body) = program.split_once("s: &Structure) {\n").expect("a function");
    // The body of `fn build` inside `impl Build`: its closing braces dropped, a chain of calls
    // the written form wraps joined into its statement's line, its lines one level less deep,
    // then as deep as the entry's closure.
    let mut lines: Vec<String> = vec![];
    for l in body.trim_end().lines() {
        match lines.last_mut() {
            Some(last) if l.trim_start().starts_with('.') => last.push_str(l.trim_start()),
            _ => lines.push(l.to_string()),
        }
    }
    while lines.last().is_some_and(|l| l.trim() == "}") {
        lines.pop();
    }
    let body: String = lines.iter().map(|l| format!("        {}\n", l.strip_prefix("    ").unwrap_or(l))).collect();
    Ok(format!(
        "    Held {{\n        found: {found:?},\n        seed: {seed},\n        sizes: {sizes:?},\n        program: |s| {{\n{body}        }},\n    }},\n"
    ))
}

/// Runs `p` over `sizes`, its input nodes fed generated values of them: every frame, or the
/// failure that stopped it.
fn run(p: &mut Program, feeds: &mut Feeds, sizes: &[Size]) -> Result<Vec<Frame>, String> {
    let mut frames = vec![];
    for size in sizes {
        for _ in 0..FRAMES {
            for (name, element, mut words) in feeds.values().map_err(|f| f.to_string())? {
                if let Some((_, port, fields)) = size.iter().find(|(n, ..)| *n == name) {
                    words = input::with_fields(port, Some(words), fields)?.expect("a value given");
                }
                // A failed program refuses inputs; its frame says why.
                let _ = p.set_input(&name, &element, words);
            }
            let out = p.next_stored().map_err(|f| f.to_string())?;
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
    equal: usize,
    total: usize,
    /// Frames not compared because their asynchronous edges had delivered differently.
    uncompared: usize,
    /// Edges the fused programs fused, the structures with one, and builds they made.
    fused: usize,
    fusing: usize,
    builds: usize,
    /// Structures run that ask for a feature, by feature ([`asking`]).
    asked: BTreeMap<&'static str, usize>,
    /// Structures held to themselves under each [`Change`].
    changed: BTreeMap<Change, usize>,
    /// Edges sampled, by timing.
    timings: BTreeMap<&'static str, usize>,
    findings: Vec<String>,
}

/// A finding `what` of structure `g` of seed `seed` run over `sizes`: said with the entry
/// holding it to paste into [`REPLAY`] or [`LEFT_OUT`].
fn finding(t: &mut Tally, seed: u64, g: &BuiltStructure, sizes: &[Size], what: String) {
    let entry = held(&what, seed, g, sizes).unwrap_or_else(|why| format!("no program builds it ({why}): {g:?}"));
    t.findings.push(format!("seed {seed}: {what}\nheld (into REPLAY or LEFT_OUT):\n{entry}"));
}

fn one(t: &mut Tally, seed: u64) {
    let g = sample(&mr_parts::library(), seed);
    let sizes = sized(&g, seed);
    one_structure(t, seed, g, sizes);
}

/// The options a structure is run with to be compared, fused (builds waited for) or not: a
/// deterministic schedule, so that the frames of both runs hold values made from the same
/// inputs whatever the pace of their producers. Outputs made by different parts arrive at no
/// time known in advance (an output's arrivals are no edge's, so none is reported); run on
/// their own schedule two runs' frames would match by time, not by what made them.
fn compared(fuse: bool) -> Options {
    let builds = if fuse { Builds::Wait } else { Options::default().builds };
    Options { fuse, builds, deterministic: true, ..Options::default() }
}

/// What is done to a structure that changes no value beyond what its components state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Change {
    Plainly,
    Home,
    Split,
}

/// `options` with every option off that changes no result; the feature skipping what did not
/// change, which changes none either, is off beside them.
fn plainly(options: Options) -> Options {
    Options { fold: false, join_on_device: false, write_changed: false, merge: Merge::Off, ..options }
}

/// Whether component `c`, named `name`, gives its type's reference's values on every device: it
/// states no loss, or roundings of 0 steps, and none is recorded of it (a recorded score below
/// 100 % is a loss it ought to state).
fn exact(name: &str, c: &Component) -> bool {
    static RECORDS: OnceLock<Records> = OnceLock::new();
    let records = RECORDS.get_or_init(|| {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        Records::load(&root.join(mr_core::guard::NODE_SCORES)).expect("the records are read")
    });
    let stated = match c.loss {
        mr_core::Loss::None => true,
        mr_core::Loss::Design => false,
        rounding => rounding.stated().all(|(_, steps)| steps == 0),
    };
    stated && records.but_ends(name).all(|(_, o)| o.equal == o.total)
}

/// `g` with each node on a unit of a device beside the host, whose functions `lib` has code of the
/// host's for, on the default unit (`None`: there is none), and whether every node on such a unit
/// is [`exact`]: the others run as they did, on equal values then.
fn home(g: &BuiltStructure, lib: &Library) -> Option<(BuiltStructure, bool)> {
    const HOST: &str = "cpu";
    let native: Vec<&str> = lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    let (mut home, mut moved, mut alike) = (g.clone(), false, true);
    for n in &mut home.nodes {
        let Some(unit) = n.unit.as_ref().and_then(|u| g.topology.unit(u)) else { continue };
        if unit.devices.iter().all(|d| d == HOST) {
            continue;
        }
        let c = lib.component(&n.component).expect("listed");
        alike &= exact(&n.component, &c);
        if native.iter().any(|api| c.functions.iter().all(|f| f.apis.contains(api))) {
            (n.unit, n.api, n.on) = (None, None, vec![]);
            moved = true;
        }
    }
    moved.then_some((home, alike))
}

/// `g` with its node `k` on a work group of two units of the host's: the input `port` it reads
/// split before it by the algorithm it is given with (none: every one read whole), its output `out`
/// joined after it.
fn split(g: &BuiltStructure, k: usize, port: Option<(&str, Option<&str>)>, out: &str) -> BuiltStructure {
    let mut g = g.clone();
    g.topology.units.extend(built(|s| {
        let units = [0, 1].map(|u| s.unit(&["cpu"]).cores(1).named(&format!("split{u}")));
        s.work_group(&units).named("split");
    }).topology.units);
    (g.nodes[k].unit, g.nodes[k].api) = (Some("split".into()), None);
    let id = g.nodes[k].id.clone();
    let (from, joined) = (end(&format!("{id}.{out}")), end("joined.whole"));
    g.edges.iter_mut().filter(|e| e.from == from).for_each(|e| e.from = joined.clone());
    g.outputs.iter_mut().filter(|o| o.1 == from).for_each(|o| o.1 = joined.clone());
    g.nodes.push(node_of("joined", "join"));
    g.edges.push(link(&from.to_string(), "joined.pieces"));
    if let Some((port, by)) = port {
        let to = end(&format!("{id}.{port}"));
        let read = g.edges.iter_mut().find(|e| e.to == to).expect("a bound port");
        let whole = std::mem::replace(&mut read.from, end("cut.pieces"));
        g.nodes.push(NodeSpec { by: by.map(Into::into), ..node_of("cut", "split") });
        g.edges.push(link(&whole.to_string(), "cut.whole"));
    }
    g
}

/// `g` split ([`split`]) at the first of its nodes on the default unit that can be, by one of the
/// algorithms the type split states, the one `seed` draws, compiled with `lib`; `None`: at none.
/// One the compiler panicked on, in place of refusing it: `Err`, said.
fn first_split(g: &BuiltStructure, lib: &Library, seed: u64) -> Option<Result<Program, String>> {
    let plain = |port: &str, id: &str| {
        let mut to = g.edges.iter().filter(|e| e.to.node == id && e.to.port == port);
        to.any(|e| !e.late && !e.asynchronous && !e.iterated)
    };
    g.nodes.iter().enumerate().filter(|(_, n)| n.unit.is_none()).find_map(|(k, n)| {
        let c = lib.component(&n.component)?;
        let drawn = |p: &mr_core::Port| p.splittings.get(seed as usize % p.splittings.len().max(1)).map(|s| s.name());
        let ports = c.inputs.iter().filter(|p| plain(p.name, &n.id)).map(|p| Some((p.name, drawn(p)))).chain([None]);
        let read = g.outputs.iter().map(|o| &o.1).chain(g.edges.iter().map(|e| &e.from));
        let outs = c.outputs.iter().map(|o| o.name).filter(|o| read.clone().any(|x| x.node == n.id && x.port == *o));
        let outs: Vec<&str> = outs.collect();
        ports.flat_map(|port| outs.iter().map(move |out| (port, *out))).find_map(|(port, out)| {
            match Program::compile_with(&split(g, k, port, out), lib, compared(false)) {
                Ok(p) => Some(Ok(p)),
                Err(e) => Some(mr_core::compile::said(&e)).filter(|why| why.contains("panicked: ")).map(Err),
            }
        })
    })
}

/// The first word an output of the frames `got` differs in from `want`, said; `None`: none does.
/// A frame whose asynchronous edges delivered differently is passed over.
fn differing(got: &[Frame], want: &[Frame]) -> Option<String> {
    got.iter().zip(want).enumerate().filter(|(_, (a, b))| a.1 == b.1).find_map(|(f, (got, want))| {
        want.0.iter().find_map(|(name, words, _)| {
            let ours = &got.0.iter().find(|o| o.0 == *name)?.1;
            let at = (0..words.len().max(ours.len())).find(|&i| words.get(i) != ours.get(i))?;
            Some(format!("frame {f}: output {name} differs at word {at} ({:?}, was {:?})", ours.get(at), words.get(at)))
        })
    })
}

/// How an output of the frames `got` differs from `want`, said, where it may not: at all where
/// `exact`, else by a kind not counted in steps; `None`: none does. One differing as it may is
/// printed. Frames are passed over as by [`differing`].
fn beyond(got: &[Frame], want: &[Frame], exact: bool) -> Option<String> {
    got.iter().zip(want).enumerate().filter(|(_, (a, b))| a.1 == b.1).find_map(|(f, (got, want))| {
        want.0.iter().find_map(|(name, words, stored)| {
            let mut c = Compared::new(name, stored);
            c.add(&got.0.iter().find(|o| o.0 == *name)?.1, words);
            if c.equal == c.total {
                return None;
            }
            let said = format!("frame {f}: {c}");
            if exact || c.kinds.iter().any(|k| k.largest.is_none()) {
                return Some(said);
            }
            println!("on the host, {said}");
            None
        })
    })
}

/// Holds structure `g`, which gives `plain` run with [`compared`] options unfused, to it under each
/// [`Change`]: those it took, each with how it differs if it does.
fn changed(lib: &Library, g: &BuiltStructure, seed: u64, sizes: &[Size], plain: &[Frame]) -> Vec<(Change, Option<String>)> {
    let options = compared(false);
    let refused = |e: Vec<mr_core::Invalid>| format!("refused: {}", mr_core::compile::said(&e));
    let run = |p: Result<Program, String>, differ: &dyn Fn(&[Frame]) -> Option<String>| -> Option<String> {
        let ran = p.and_then(|mut p| {
            let mut feeds = Feeds::new(lib, &p, seed)?;
            run(&mut p, &mut feeds, sizes)
        });
        match ran {
            Ok(got) => differ(&got),
            Err(why) => Some(why),
        }
    };
    let alike = |got: &[Frame]| differing(got, plain);
    let mut all = vec![(Change::Plainly, run(Program::compile_with(&mr_testing::without(g, lib, mr_core::compile::SKIP_UNCHANGED.name), lib, plainly(options)).map_err(refused), &alike))];
    if let Some((at_home, exact)) = home(g, lib) {
        match Program::compile_with(&at_home, lib, options) {
            // A node it reads may have code of a device alone, which nothing on the host calls.
            Err(e) if e.iter().all(|i| classify(&i.reason).is_some()) => {
                println!("not on the host: {}", mr_core::compile::said(&e));
            }
            p => all.push((Change::Home, run(p.map_err(refused), &|got| beyond(got, plain, exact)))),
        }
    }
    if let Some(p) = first_split(g, lib, seed) {
        all.push((Change::Split, run(p, &alike)));
    }
    all
}

/// The features [`asking`] asks for.
const ASKED: [&str; 2] = ["lighting", "media"];

/// `g` with the views of each of its nodes asking for lighting where the node reads the world's
/// lights only with it, and for media where it reads what they do only with them; not where that
/// would refuse `g`: an output the view feeds lacks it, or a provider does not give the parts read
/// with it. A shading by the sky's side alone stays as drawn, unlit.
fn asking(g: &BuiltStructure, lib: &Library) -> BuiltStructure {
    let mut made = g.clone();
    let Ok((_, outputs)) = mr_core::features::apply(g, lib) else { return made };
    for n in &g.nodes {
        let Some(c) = lib.component(&n.component) else { continue };
        let into = |port: &str| g.edges.iter().find(|e| e.to.node == n.id && e.to.port == port);
        let bound = |p: &&Port| into(p.name).is_some();
        let only = |p: &Port, f: &str| p.only_with.iter().any(|w| w.name == f);
        let wants = |f: &str| match f {
            "lighting" => c.inputs.iter().filter(bound).any(|p| only(p, f) && p.reads.iter().any(|(r, _)| *r == "lighting.lights")),
            _ => c.inputs.iter().filter(bound).any(|p| only(p, f)),
        };
        let views = c.inputs.iter().filter(|p| p.parts.as_ref().is_some_and(|q| !q.stated.is_empty()));
        let views: Vec<&str> = views.filter_map(|p| into(p.name)).map(|e| e.from.node.as_str()).collect();
        for f in ASKED.into_iter().filter(|f| wants(f)) {
            let mut asked = made.clone();
            for i in asked.inputs.iter_mut().filter(|i| views.contains(&i.name.as_str())) {
                let lacks = outputs.iter().any(|o| o.views.contains(&i.name) && o.unsupported.contains(&f));
                if !lacks && !i.fields.iter().any(|(name, _)| name == f) {
                    i.fields.push((f.into(), 1.0));
                }
            }
            if !mr_core::members::as_compiled(&asked, lib).is_err_and(|e| e.iter().any(|e| e.parts_not_given)) {
                made = asked;
            }
        }
    }
    made
}

/// Structure `drawn` run unfused and fused over `sizes`, asking for what it shows ([`asking`]), its
/// inputs fed values of seed `seed`: tallied in `t`, what differs a finding.
fn one_structure(t: &mut Tally, seed: u64, drawn: BuiltStructure, sizes: Vec<Size>) {
    let lib = mr_parts::library();
    let g = asking(&drawn, &lib);
    t.sampled += 1;
    for e in &g.edges {
        *t.timings.entry(e.timing()).or_default() += 1;
    }
    if let Err(why) = written(&g, "", |_| None) {
        return finding(t, seed, &drawn, &sizes, format!("no program builds it: {why}"));
    }
    let fed = |t: &mut Tally, p: &Program| match Feeds::new(&lib, p, seed) {
        Ok(f) => Some(f),
        Err(e) => {
            finding(t, seed, &drawn, &sizes, format!("its inputs cannot be fed: {e}"));
            None
        }
    };
    let mut p = match Program::compile_with(&g, &lib, compared(false)) {
        Ok(p) => p,
        Err(invalid) => {
            for i in &invalid {
                match classify(&i.reason) {
                    Some(r) => *t.lasting.entry(r).or_default() += 1,
                    None => finding(t, seed, &drawn, &sizes, format!("refused for a reason the document does not list (a gap stated as \"not yet\" is a finding): {i}")),
                }
            }
            println!("seed {seed}: invalid: {}", invalid.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "));
            return;
        }
    };
    t.valid += 1;
    let finding = |t: &mut Tally, what: String| finding(t, seed, &drawn, &sizes, what);
    let Some(mut feeds) = fed(t, &p) else { return };
    let plain = match run(&mut p, &mut feeds, &sizes) {
        Ok(frames) => frames,
        Err(f) if f.contains("failed: refused: ") => {
            t.refused_in_region += 1;
            println!("seed {seed}: valid, refused an input outside its region: {f}");
            return;
        }
        Err(f) => return finding(t, format!("valid, unfused, and a frame failed: {f}")),
    };
    drop(p);
    t.ran += 1;
    for f in ASKED {
        *t.asked.entry(f).or_default() += usize::from(g.inputs.iter().any(|i| i.fields.iter().any(|(name, _)| name == f)));
    }
    for (change, how) in changed(&lib, &g, seed, &sizes, &plain) {
        *t.changed.entry(change).or_default() += 1;
        if let Some(how) = how {
            finding(t, format!("{change:?}: {how}"));
        }
    }
    let mut q = match Program::compile_with(&g, &lib, compared(true)) {
        Ok(q) => q,
        Err(e) => return finding(t, format!("runs unfused, refused fused: {}", e.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))),
    };
    let edges = q.edges().iter().filter(|e| e.how == EdgeHow::Fused).count();
    t.fused += edges;
    t.fusing += usize::from(edges > 0);
    let drawn: Vec<&str> = g.nodes.iter().map(|n| n.component.as_str()).collect();
    let stored: Vec<String> = q
        .edges()
        .iter()
        .filter_map(|e| match &e.how {
            EdgeHow::Stored(why) | EdgeHow::Called(Some(why)) => Some(format!("{} ({why})", e.edge)),
            _ => None,
        })
        .collect();
    let (drawn, stored) = (drawn.join(" "), stored.join("; "));
    println!("seed {seed}: {edges} fused of {} edges; drawn {drawn}; stored: {stored}", g.edges.len());
    t.builds += q.builds().len();
    let Some(mut feeds) = fed(t, &q) else { return };
    let built = match run(&mut q, &mut feeds, &sizes) {
        Ok(frames) => frames,
        Err(f) => return finding(t, format!("runs unfused, a fused frame failed: {f}")),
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
            finding(t, format!("fused output {} differs from unfused by {} ({} elements), not in steps", c.output, k.name, k.count));
        }
    }
}

/// The library's first stored type stating parts, by name.
fn parted() -> &'static (String, Port) {
    static TYPE: OnceLock<(String, Port)> = OnceLock::new();
    TYPE.get_or_init(|| input::stored_types(&mr_parts::library()).into_iter().find(|(_, p)| p.parts.as_ref().is_some_and(|q| q.stated.is_empty())).expect("a stored type stating parts, none by knobs"))
}

/// The words of a planted value of [`parted`]'s type holding `held`: three elements.
fn words(held: u32) -> Vec<u32> {
    (1..=3 * parted().1.holding(held).stored.unwrap().words as u32).collect()
}

/// A planted once-a-frame node handing on a value holding `held`: the one it reads, else
/// [`words`].
struct Hands {
    held: u32,
    reads: bool,
}

impl DynNode for Hands {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = parted().1.holding(self.held).stored.unwrap();
        let words = match self.reads {
            true => (stored.upload)(io.value(0).expect("connected")),
            false => words(self.held),
        };
        io.put_value(0, (stored.download)(&words, None, stored.held));
    }
}

fn hands(inputs: Vec<Port>, output: Port, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>) -> Component {
    let reads = (0..inputs.len()).map(|input| Read::Input { input, how: Access::AtAny }).collect();
    Component {
        inputs,
        outputs: vec![output],
        functions: vec![FnDecl {
            reads,
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
            ..FnDecl::new("hand", Domain::Once)
        }],
        ..Component::new("Hands on a value.", mr_core::node_maker(new))
    }
}

/// A generator of [`parted`]'s type, its value holding what its output is asked.
fn generator() -> Component {
    let new = |k: &mr_core::Knobs| -> Box<dyn DynNode> {
        let parts = parted().1.parts.clone().unwrap();
        Box::new(Hands { held: parts.bits(parts.parts.iter().map(|p| p.name).filter(|p| k.output_holds(0, p))), reads: false })
    };
    let parts = parted().1.parts.clone().unwrap().parts;
    let out = parts.iter().fold(Port { name: "out", ..parted().1.clone() }, |p, part| p.gives(part.name));
    Component { meta: &[("is", "generator")], ..hands(vec![], out, new) }
}

/// The node type of [`generator`], known by [`Hands`]: a source of [`parted`]'s type.
fn source() -> NodeType {
    let port = &parted().1;
    NodeType {
        doc: "Gives values of the type.",
        is: Some(std::any::TypeId::of::<Hands>()),
        outputs: vec![mr_core::OutputOf::new("out", EdgeOf { ty: port.ty, ty_name: port.ty_name })],
        form: &[MetaField { name: "is", doc: "A generator.", values: &[MetaValue { name: "generator", meaning: Some(Meaning::Generator) }], ..MetaField::NONE }],
        ..Default::default()
    }
}

/// A node reading the parts `HELD` and handing on the element holding them, a type of its own.
fn reader<const HELD: u32>() -> Component {
    let port = Port { name: "in", ..parted().1.clone() };
    let parts = port.parts.as_ref().unwrap().names(HELD);
    let input = parts.into_iter().fold(port.clone(), |p, part| p.reads(part));
    hands(vec![input], Port { name: "out", parts: None, ..port.holding(HELD) }, |_| Box::new(Hands { held: HELD, reads: true }))
}

/// What makes a planted component.
type Makes = fn() -> Component;

/// The library with [`generator`] (named `gives`) and `parts`, every port of [`parted`]'s type
/// listing that generator alone.
fn giving(parts: &[(&'static str, Makes)]) -> Library {
    let mut lib = mr_parts::library();
    lib.components_mut().push(("gives", mr_core::component_of::<Hands>(generator)));
    lib.components_mut().extend(parts.iter().map(|(n, c)| (*n, mr_core::component_maker(*c))));
    lib.types_mut().push(("planted_source", source));
    for (_, make) in lib.components_mut() {
        let own = make.clone();
        *make = mr_core::component_maker(move || {
            let mut c = own();
            for p in c.inputs.iter_mut().chain(&mut c.outputs).filter(|p| p.typed() == parted().1.typed()) {
                p.generators = &["gives"];
            }
            c
        });
    }
    lib
}

/// How long a run of [`slow`] takes.
const SLOW: Duration = Duration::from_millis(100);

/// A node reading every part of [`parted`]'s type and handing it on, each call taking [`SLOW`].
fn slow() -> Component {
    struct Slow(Hands);
    impl DynNode for Slow {
        fn call(&mut self, i: usize, io: &mut Io) {
            std::thread::sleep(SLOW);
            self.0.call(i, io);
        }
    }
    let new = |_: &mr_core::Knobs| -> Box<dyn DynNode> { Box::new(Slow(Hands { held: u32::MAX, reads: true })) };
    hands(reader::<{ u32::MAX }>().inputs, reader::<{ u32::MAX }>().outputs.remove(0), new)
}

/// Two outputs made apart, one by a node taking a while, compare frame by frame whatever their
/// pace: run with the options of the comparison ([`compared`]) the frames are the same whether
/// the caller waits between them, the slow part finishing meanwhile, or not.
#[test]
fn outputs_made_apart_compare_whatever_their_pace() {
    let lib = giving(&[("every", reader::<{ u32::MAX }>), ("slow", slow)]);
    let g = built(|s| {
        let i = s.input(&parted().0).named("i");
        let (r, w) = (s.node("every").named("r"), s.node("slow").named("w"));
        r.read("in", i);
        w.read("in", i);
        s.output(r.out("out")).named("quick");
        s.output(w.out("out")).named("slow");
    });
    let frames = |pause: Duration| {
        let mut p = Program::compile_with(&g, &lib, compared(false)).unwrap_or_else(|e| panic!("{e:?}"));
        let mut feeds = Feeds::new(&lib, &p, 1).unwrap();
        let frame = |p: &mut Program, feeds: &mut Feeds| {
            feeds.feed(p).unwrap();
            let out: Vec<(String, Vec<u32>)> = p.next_stored().unwrap().into_iter().map(|(n, w, _)| (n, w.to_vec())).collect();
            std::thread::sleep(pause);
            (out, p.arrived())
        };
        (0..4).map(|_| frame(&mut p, &mut feeds)).collect::<Vec<_>>()
    };
    let (hurried, waited) = (frames(Duration::ZERO), frames(3 * SLOW));
    assert!(waited.iter().any(|(out, _)| out.iter().any(|(n, w)| n == "slow" && !w.is_empty())), "the slow output arrives: {waited:?}");
    assert_eq!(hurried, waited);
}

/// An input is fed the parts it holds, asked of the program, by a generator giving parts on
/// demand: none, all.
#[test]
fn an_input_is_fed_exactly_the_parts_it_holds() {
    const ALL: u32 = u32::MAX;
    let (name, port) = parted();
    let parts = port.parts.clone().unwrap();
    let all = (1 << parts.parts.len()) - 1;
    let lib = giving(&[("none", reader::<0>), ("every", reader::<ALL>)]);
    for held in [0, all] {
        let node = if held == 0 { "none" } else { "every" };
        let g = built(|s| {
            let i = s.input(name).named("i");
            let r = s.node(node).named("r");
            r.read("in", i);
            s.output(r.out("out")).named("o");
        });
        let mut p = Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{node}: {e:?}"));
        let element = InputElement::of(name, &parts.names(held));
        assert_eq!(p.input_element("i"), Ok(&element));
        let mut feeds = Feeds::new(&lib, &p, 1).unwrap();
        let stored = port.holding(held).stored.unwrap();
        let given = (stored.upload)(&(stored.download)(&words(held), None, stored.held));
        assert_eq!(feeds.values().unwrap(), [("i".to_string(), element, given.clone())]);
        feeds.feed(&mut p).unwrap();
        assert_eq!(p.next_stored().unwrap()[0].1[..], given[..], "{node}");
    }
}

/// What an input of a stored type holds does not depend on which component carries the type
/// first: components listed first, one reading every part of [`parted`]'s type, one reading the world
/// only with a feature, change none of the stored types there were.
#[test]
fn stored_types_are_the_same_whichever_component_carries_one_first() {
    const ALL: u32 = u32::MAX;
    let before = input::stored_types(&mr_parts::library());
    let mut lib = mr_parts::library();
    let reads = mr_core::component_maker(reader::<ALL>);
    lib.components_mut().insert(0, ("planted_reads_every_part", reads));
    let world = input::stored_type(&mr_parts::library(), "world").unwrap();
    let inputs = lib.made().parts.iter().flat_map(|p| p.component.inputs.clone()).collect::<Vec<_>>();
    let port = inputs.into_iter().find(|p| p.ty == world.ty && !p.only_with.is_empty()).expect("the pictures' port");
    let sometimes = mr_core::component_maker(move || Component { inputs: vec![port.clone()], ..reader::<ALL>() });
    lib.components_mut().insert(0, ("planted_reads_the_world_with_textures", sometimes));
    let after = input::stored_types(&lib);
    // Most of its ports exist with no feature, and so does the type, in both libraries.
    let sure = |t: &[(String, Port)]| t.iter().any(|(_, p)| p.ty == world.ty && p.only_with.is_empty());
    assert!(sure(&before) && sure(&after), "the world exists only with a feature");
    let facts = |t: &[(String, Port)]| -> Vec<String> {
        let known = t.iter().filter(|(_, p)| before.iter().any(|(_, b)| b.ty == p.ty));
        let with = |p: &Port| p.only_with.iter().map(|f| f.name).collect::<Vec<_>>();
        known.map(|(n, p)| format!("{n} {:?} {:?} {:?} {:?}", p.reads, p.gives, p.carries, with(p))).collect()
    };
    assert_eq!(facts(&after), facts(&before));
    assert!(after.iter().all(|(_, p)| p.reads.is_empty()), "{:?}", facts(&after));
}

/// A node handing on what it reads as [`reader`] does, but its last element where `wrong` says
/// so, asked with the calls it had: a fault no declaration tells of.
struct Drops(u32, fn(u32) -> bool);

impl DynNode for Drops {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = parted().1.holding(u32::MAX).stored.unwrap();
        let mut words = (stored.upload)(io.value(0).expect("connected"));
        if (self.1)(self.0) {
            words.truncate(words.len() - stored.words);
        }
        self.0 += 1;
        io.put_value(0, (stored.download)(&words, None, stored.held));
    }
}

/// [`reader`] of every part, wrong in every call but its first: its state undeclared.
fn counts() -> Component {
    let r = reader::<{ u32::MAX }>();
    hands(r.inputs, r.outputs[0].clone(), |_| Box::new(Drops(0, |calls| calls > 0)))
}

/// Hands on the cells of the picture it is called for, the first element of each call another.
struct Marks(Stored);

impl DynNode for Marks {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (all, n) = ((self.0.upload)(io.value(0).expect("connected")), self.0.words);
        let mut words: Vec<u32> = io.indices().flat_map(|i| &all[i as usize * n..][..n]).copied().collect();
        words.iter_mut().take(1).for_each(|w| *w = 7f32.to_bits());
        io.put_value(0, (self.0.download)(&words, None, self.0.held));
    }
}

/// An effect of the library stating no rounding, whose code for a device is its own and whose code
/// for the host is [`Marks`]: what it gives depends on where it runs.
fn skewed() -> Component {
    let c = mr_parts::library().component("emboss").unwrap();
    let stored = c.inputs[0].stored.unwrap();
    Component { new: mr_core::node_maker(move |_| Box::new(Marks(stored))), ..c }
}

/// A picture handed on by [`Marks`]: over pieces it is not what it is over the whole.
fn marks() -> Component {
    let c = mr_parts::library().component("fxaa").unwrap();
    let stored = c.inputs[0].stored.unwrap();
    Component {
        inputs: vec![Port { name: "in", ..c.inputs[0].clone() }, c.inputs[1].clone()],
        outputs: vec![Port { name: "out", ..c.inputs[0].clone() }.carries("in")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("mark", c.functions[0].domain)
        }],
        ..Component::new("Marks a picture.", mr_core::node_maker(move |_| Box::new(Marks(stored))))
    }
}

/// Each [`Change`] is one a fault shows under: a node keeping state it does not declare differs
/// with every call made, one whose code for the host gives another value differs brought there
/// from a device, one whose value depends on the cells it is called for differs split; and none
/// under a change it is no fault of.
#[test]
fn a_fault_planted_for_each_change_is_caught() {
    let lib = giving(&[("every", reader::<{ u32::MAX }>), ("counts", counts), ("skewed", skewed), ("marks", marks)]);
    let two = |node: &str| built(|s| {
        let i = s.input(&parted().0).named("i");
        for (n, c) in [("a", node), ("b", "every")] {
            let r = s.node(c).named(n);
            r.read("in", i);
            s.output(r.out("out")).named(n);
        }
    });
    let after = |component: &str, [takes, gives]: [&str; 2]| {
        let mut g = mr_testing::structure("spine");
        let shown = std::mem::replace(&mut g.outputs[0].1, end(&format!("mark.{gives}")));
        g.nodes.push(node_of("mark", component));
        let view = mr_testing::input_of(&g, "camera data").to_string();
        g.edges.extend([link(&shown.to_string(), &format!("mark.{takes}")), link(&format!("{view}.value"), "mark.view")]);
        // Its other nodes on a unit of their own: the one split, or brought home, is this.
        g.topology.units.push(UnitSpec::on("rest", &["cpu"]));
        g.nodes.iter_mut().filter(|n| n.id != "mark").for_each(|n| n.unit = Some("rest".into()));
        g
    };
    let caught = |g: &BuiltStructure| -> Option<Vec<Change>> {
        let sizes = sized(g, 1);
        let mut p = mr_testing::made(g, &lib, compared(false))?;
        let mut feeds = Feeds::new(&lib, &p, 1).unwrap();
        let plain = run(&mut p, &mut feeds, &sizes).unwrap();
        let all = changed(&lib, g, 1, &sizes, &plain);
        Some(all.iter().filter_map(|(c, how)| how.as_ref().map(|how| println!("{c:?}: {how}")).map(|()| *c)).collect())
    };
    assert_eq!(caught(&two("every")), Some(vec![]));
    assert_eq!(caught(&two("counts")), Some(vec![Change::Plainly]));
    assert_eq!(caught(&after("marks", ["in", "out"])), Some(vec![Change::Split]));
    let c = skewed();
    let mut away = after("skewed", [c.inputs[0].name, c.outputs[0].name]);
    mr_testing::node_mut(&mut away, "mark").unit = None;
    mr_testing::on_gpu(&mut away, |n| n.id == "mark");
    match caught(&away) {
        Some(found) => assert_eq!(found, [Change::Home]),
        None => eprintln!("SKIPPED: a device not opened here"),
    }
}

/// The seeds `entries` (as [`LEFT_OUT`]) leave out, each said with what it found; a finding of
/// each entry whose seed no longer draws its structure.
fn left_out(t: &mut Tally, entries: &[Held], structure: impl Fn(&Held) -> BuiltStructure) -> Vec<u64> {
    let lib = mr_parts::library();
    let mut seeds = vec![];
    for h in entries {
        let (found, seed) = (h.found, h.seed);
        println!("seed {seed} left out: {found}");
        if sample(&lib, seed) != structure(h) {
            t.findings.push(format!("seed {seed} no longer draws the structure this entry is about (left out for: {found}); the entry goes, or holds what the seed draws now"));
        }
        seeds.push(seed);
    }
    seeds
}

#[test]
fn sampled_valid_structures_run_and_fused_is_measured() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let mut t = Tally::default();
    let left_out = left_out(&mut t, LEFT_OUT, |h| h.read().0);
    // The seeds, and whether the run is a full one (sampling further seeds where too few fused).
    let (seeds, full): (Vec<u64>, bool) = match std::env::var("MR_SAMPLED_SEED") {
        Ok(s) => (vec![s.parse().expect("MR_SAMPLED_SEED is a number")], false),
        Err(_) => {
            let n = std::env::var("MR_SAMPLED_SEEDS").map_or(SEEDS, |s| s.parse().expect("MR_SAMPLED_SEEDS is a number"));
            ((0..n).filter(|s| !left_out.contains(s)).collect(), n >= SEEDS)
        }
    };
    let alone = std::env::var("MR_SAMPLED_SEED").is_ok();
    for &seed in &seeds {
        if !alone {
            one(&mut t, seed);
        } else {
            // A seed asked alone: its structure shown before it runs, as a finding would hold it.
            let g = sample(&mr_parts::library(), seed);
            let sizes = sized(&g, seed);
            println!("seed {seed}, sizes {}:\n{g}", shown(&sizes));
            one_structure(&mut t, seed, g, sizes);
        }
    }
    let mut further = (0..FURTHEST).filter(|s| full && !seeds.contains(s) && !left_out.contains(s));
    let mut last = None;
    while t.fusing < FUSING
        && let Some(seed) = further.next()
    {
        one(&mut t, seed);
        last = Some(seed);
    }
    if let Some(last) = last {
        println!("further seeds sampled to {last}: {} structures fused an edge", t.fusing);
    }
    let lasting: Vec<String> = t.lasting.iter().map(|(r, n)| format!("{n}x {r}")).collect();
    let timings: Vec<String> = t.timings.iter().map(|(r, n)| format!("{n} {r}")).collect();
    println!(
        "sampled {} (edges: {}), valid {}, ran {}, refused in a region {}; invalid for: {}; fused ideal-ness {:.4} % ({} of {}){}, {} edges fused in {} structures, {} builds",
        t.sampled,
        timings.join(", "),
        t.valid,
        t.ran,
        t.refused_in_region,
        if lasting.is_empty() { "none".into() } else { lasting.join(", ") },
        if t.total == 0 { 100.0 } else { 100.0 * t.equal as f64 / t.total as f64 },
        t.equal,
        t.total,
        if t.uncompared > 0 { format!(", {} frames not compared (arrivals differ)", t.uncompared) } else { String::new() },
        t.fused,
        t.fusing,
        t.builds,
    );
    println!("held to themselves: {:?}; asking for {:?}", t.changed, t.asked);
    assert!(t.findings.is_empty(), "{} findings:\n{}", t.findings.len(), t.findings.join("\n"));
    let mut each = [Change::Plainly, Change::Home, Change::Split].iter();
    assert!(!full || each.all(|c| t.changed.get(c) >= Some(&FUSING)), "{:?}", t.changed);
    let fusing = t.fusing;
    assert!(!full || fusing >= FUSING, "{fusing} of {} structures run fused an edge, seeds to {FURTHEST}", t.ran);
}

/// A structure stated with no feature asks for lighting where the world's lights are read only with
/// it and for media where a medium stands in it, and is then lit and seen through them; one shaded by
/// the sky's side alone, or one a view of which would be refused, asks for nothing more.
#[test]
fn a_structure_drawn_asks_for_the_light_and_the_media_it_holds() {
    let lib = mr_parts::library();
    let of = |g: &BuiltStructure| {
        let made = asking(g, &lib);
        let fields = made.inputs.iter().flat_map(|i| i.fields.iter().filter(|(f, _)| ASKED.contains(&f.as_str())).map(|(f, v)| (f.clone(), *v)));
        let mut fields: Vec<_> = fields.collect();
        fields.sort_by(|a, b| a.0.cmp(&b.0));
        (made, fields)
    };
    let bare = |name: &str| {
        let mut g = mr_testing::unasked(name);
        g.inputs.iter_mut().for_each(|i| i.fields.retain(|(f, _)| !ASKED.contains(&f.as_str())));
        g
    };
    let (lit, media) = (("lighting".to_string(), 1.0), ("media".to_string(), 1.0));
    let calls = |g: &BuiltStructure| mr_testing::compile_feeding(g, &lib, compared(false)).unwrap_or_else(|e| panic!("{e:?}")).calls();
    let finds = |g: &BuiltStructure, node: &str| calls(g).iter().any(|c| c.split('.').next() == Some(node));
    let drawn = bare("spine-lit-medium");
    let (made, fields) = of(&drawn);
    assert_eq!(fields, [lit.clone(), media]);
    for node in ["share", "shafts"] {
        assert!(finds(&made, node) && !finds(&drawn, node), "{node}: {:?}, drawn {:?}", calls(&made), calls(&drawn));
    }
    assert_eq!(of(&bare("spine-lit")).1, [lit]);
    let mut refused = drawn;
    refused.edges.retain(|e| e.to != end("seen.stretch"));
    assert!(of(&refused).1.iter().all(|(f, _)| f == "lighting"));
    assert_eq!(of(&bare("spine")).1, []);
    // The sky's light read of a giver of cells alone, which gives none on demand.
    let mut unlit = bare("spine-lit");
    let cells = lib.component("conservative_voxels").expect("a component of the library");
    unlit.nodes.push(node_of("cells", "conservative_voxels"));
    unlit.inputs.push(mr_testing::input_node("mesh", &cells.inputs[0].category_name(), &[]));
    unlit.edges.retain(|e| e.to != end("shade.sky"));
    unlit.edges.extend([link("mesh", "cells.triangles"), link("cells.changes", "shade.sky")]);
    assert_eq!(of(&unlit).1, []);
}

/// Valid sampled structures grown from one component a check of it alone runs.
const DRAWING: usize = 4;

/// Structures grown from the component `MR_CHECK_COMPONENT` names ([`sample_from`]: each holds it,
/// however large the library), of the first seeds until [`DRAWING`] were valid, at most
/// [`SEEDS`], run as the whole run's test runs its seeds (`scripts/check.py component NAME`).
/// None valid fails: it ran in no sampled structure. A generator, which feeds structures from
/// outside, is in none.
#[test]
#[ignore = "run by `scripts/check.py component NAME`"]
fn sampled_structures_drawing_one_component() {
    let name = std::env::var("MR_CHECK_COMPONENT").expect("MR_CHECK_COMPONENT names a component");
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let c = lib.component(&name).unwrap_or_else(|| panic!("`{name}` is no component"));
    if mr_core::meta::meaning(&lib, &c) == Some(Meaning::Generator) {
        println!("one component: a generator, no node of a structure: none drawn");
        return;
    }
    let mut t = Tally::default();
    let mut seeds = vec![];
    for seed in 0..SEEDS {
        if t.valid == DRAWING {
            break;
        }
        if let Some(g) = sample_from(&lib, &name, seed) {
            let sizes = sized(&g, seed);
            one_structure(&mut t, seed, g, sizes);
            seeds.push(seed);
        }
    }
    println!(
        "one component: {} structures grown from it, valid {}, ran {}, {} findings",
        seeds.len(),
        t.valid,
        t.ran,
        t.findings.len()
    );
    assert!(t.valid > 0, "{name}: no valid structure of {} grown from it by {SEEDS} seeds: it ran in no sampled structure", seeds.len());
    assert!(t.findings.is_empty(), "{name}: {} findings:\n{}", t.findings.len(), t.findings.join("\n"));
}

/// However many components its type has, a named one is in every structure grown from it: planted
/// beside 200 copies of itself, with a stored output of its own or (one giving none) shown
/// through what reads it; the structure is the seed's own. A generator is drawn as no node.
#[test]
fn a_named_component_is_drawn_however_large_the_library() {
    let mut lib = mr_parts::library();
    let made = lib.made();
    let stored = |stored: bool| {
        let gives = |p: &&mr_core::meta::Part| p.meaning == Some(Meaning::Compared) && p.component.outputs.iter().any(|o| o.stored_form().is_some()) == stored;
        made.parts.iter().find(gives).expect("such a technique").name
    };
    let names = [stored(true), stored(false)];
    let generator = made.parts.iter().find(|p| p.meaning == Some(Meaning::Generator)).expect("a generator").name;
    for name in names {
        let make = lib.listed(name).unwrap().1.clone();
        lib.components_mut().extend((0..200).map(|i| (&*format!("planted_{name}_{i}").leak(), make.clone())));
    }
    for name in names {
        for seed in 0..4 {
            let g = sample_from(&lib, name, seed).unwrap_or_else(|| panic!("{name}: no structure of seed {seed}"));
            assert_eq!(g.nodes[0].component, name);
            assert!(!g.outputs.is_empty(), "{name}, seed {seed}: shows nothing");
            assert_eq!(Some(g), sample_from(&lib, name, seed), "{name}, seed {seed}");
        }
    }
    assert_eq!(sample_from(&lib, generator, 0), None);
}

/// Each structure [`REPLAY`] holds runs, at its sizes and fed values of its seed, with no finding.
#[test]
fn every_held_structure_gives_no_finding() {
    let _keep = mr_core::Keep::new();
    let mut t = Tally::default();
    for h in REPLAY {
        let (g, sizes) = h.read();
        println!("held structure of seed {}, found: {}", h.seed, h.found);
        one_structure(&mut t, h.seed, g, sizes);
    }
    println!("{} held, valid {}, ran {}, refused in a region {}", REPLAY.len(), t.valid, t.ran, t.refused_in_region);
    assert!(t.findings.is_empty(), "{} findings:\n{}", t.findings.len(), t.findings.join("\n"));
}

/// A finding says its structure as the entry to paste: every entry held is, word for word, what a
/// finding of its structure prints, and the one of [`LATE_TONE`] runs.
#[test]
fn a_finding_pasted_holds_its_structure_and_runs() {
    let _keep = mr_core::Keep::new();
    let this = include_str!("sampled.rs");
    for h in REPLAY.iter().chain(LEFT_OUT) {
        let (g, sizes) = h.read();
        let entry = held(h.found, h.seed, &g, &sizes).unwrap();
        assert!(this.contains(&entry), "seed {}: not held as a finding prints it:\n{entry}", h.seed);
    }
    let h = REPLAY.iter().find(|h| h.seed == LATE_TONE).expect("its structure");
    let (g, sizes) = h.read();
    let mut t = Tally::default();
    finding(&mut t, h.seed, &g, &sizes, format!("{}\nsaid on a second line", h.found));
    assert!(t.findings[0].ends_with(&held(h.found, h.seed, &g, &sizes).unwrap()), "{}", t.findings[0]);
    let mut t = Tally::default();
    one_structure(&mut t, h.seed, g, sizes);
    assert_eq!(t.ran, 1, "it runs");
    assert!(t.findings.is_empty(), "{}", t.findings.join("\n"));
}

/// The nodes of `g` whose component is a generator ([`Meaning::Generator`], as its declaration
/// says): a generator feeds a structure from outside, through its inputs, and is never its node.
fn generator_nodes(g: &BuiltStructure) -> Vec<String> {
    let lib = mr_parts::library();
    let made = lib.made();
    let generator = |name: &str| made.parts.iter().any(|p| p.name == name && p.meaning == Some(Meaning::Generator));
    g.nodes.iter().filter(|n| generator(&n.component)).map(|n| format!("{} = {}", n.id, n.component)).collect()
}

/// No shipped structure, no structure held here, no structure of the seeds sampled by default and
/// no structure a check builds has a generator node; a structure with one is told by
/// [`generator_nodes`] and refused by the compiler.
#[test]
fn no_shipped_held_or_sampled_structure_has_a_generator_node() {
    let lib = mr_parts::library();
    let mut structures = mr_testing::shipped();
    assert!(structures.len() > 1);
    for h in REPLAY.iter().chain(LEFT_OUT) {
        structures.push((format!("held structure of seed {} ({})", h.seed, h.found), h.read().0));
    }
    structures.extend((0..SEEDS).map(|seed| (format!("seed {seed}"), sample(&lib, seed))));
    let with: Vec<String> = structures
        .iter()
        .filter_map(|(name, g)| Some(generator_nodes(g)).filter(|n| !n.is_empty()).map(|n| format!("{name}: {}", n.join(", "))))
        .collect();
    assert!(with.is_empty(), "structures with a generator node:\n{}", with.join("\n"));
    // Planted: a structure of a generator of the library is told.
    let made = lib.made();
    let p = made.parts.iter().find(|p| p.meaning == Some(Meaning::Generator)).expect("a generator");
    let out = p.component.outputs[0].name;
    let planted = built(|s| {
            let n0 = s.node(p.name).named("n0");
            s.output(n0.out(out)).named("o");
        });
    assert_eq!(generator_nodes(&planted), [format!("n0 = {}", p.name)]);
    // Compiled, it is refused, the refusal naming the node and saying where it belongs.
    let refused = mr_core::Program::compile(&planted, &lib).err().expect("refused");
    assert!(refused.iter().any(|e| e.at == "n0" && e.reason.contains("belongs outside the structure, feeding an input")), "{refused:?}");
    // Every structure a check builds is compiled so: a check of every component, a refusal of a
    // generator node in any structure it tried its failure, says none.
    let sampling = mr_core::check::Sampling { seeds: vec![1], frames: 1, ways: 1 };
    let (scores, _) = mr_core::check::check_all(&lib, &sampling);
    assert!(!scores.is_empty());
    let said: Vec<String> = scores
        .iter()
        .filter_map(|s| s.outcome.as_ref().err().filter(|u| u.why.contains("belongs outside the structure")).map(|u| format!("{}: {}", s.component, u.why)))
        .collect();
    assert!(said.is_empty(), "checks building a generator node:\n{}", said.join("\n"));
}

/// A structure a generator feeds holds an input node where the generator was: each generator of the
/// library added to a feed ([`Generated::node`]) and shown by a structure output
/// ([`Generated::output`]) leaves the structure no generator node, and joined again it is the
/// structure planted.
#[test]
fn a_fed_structure_holds_input_nodes_where_its_generators_were() {
    let lib = mr_parts::library();
    let made = lib.made();
    let generators: Vec<_> = made.parts.iter().filter(|p| p.meaning == Some(Meaning::Generator)).collect();
    assert!(generators.len() > 1);
    for p in generators {
        let out = p.component.outputs[0].name;
        let planted = built(|s| {
            let n0 = s.node(p.name).named("n0");
            s.output(n0.out(out)).named("o");
        });
        let mut fed = Generated::new(BuiltStructure::default());
        fed.node(planted.nodes[0].clone(), true);
        fed.output(&lib, "o".into(), planted.outputs[0].1.clone());
        assert!(generator_nodes(&fed.structure).is_empty(), "{}: {:?}", p.name, fed.structure.nodes);
        assert_eq!(fed.structure.inputs.len(), 1, "{}", p.name);
        assert_eq!(fed.joined(), planted, "{}", p.name);
    }
}

/// An entry of [`LEFT_OUT`] leaves its seed out while the seed draws its structure, and is a
/// finding once the seed draws another.
#[test]
fn a_seed_left_out_for_a_structure_it_no_longer_draws_is_a_finding() {
    let lib = mr_parts::library();
    let g = sample(&lib, 0);
    // Entries of seeds 0 and 1, each holding what seed 0 draws.
    let entry = |seed: u64| Held { found: "planted", seed, sizes: "-", program: |_| {} };
    let mut t = Tally::default();
    assert_eq!(left_out(&mut t, &[entry(0)], |_| g.clone()), [0]);
    assert!(t.findings.is_empty(), "{}", t.findings.join("\n"));
    assert_ne!(sample(&lib, 1), g, "seeds 0 and 1 draw different structures");
    assert_eq!(left_out(&mut t, &[entry(1)], |_| g.clone()), [1]);
    assert_eq!(t.findings.len(), 1);
    assert!(t.findings[0].starts_with("seed 1 no longer draws the structure this entry is about"), "{}", t.findings[0]);
}

/// A structure refused for a provider not giving the parts its readers read is drawn again, and the
/// one kept is a structure the part rule accepts: planted, no output of the library giving a part
/// on demand, the first [`REFUSED`] seeds whose first attempt is so refused (how many of
/// the library's own are, printed).
#[test]
fn a_structure_refused_for_parts_not_given_is_drawn_again() {
    const REFUSED: usize = 4;
    let refused = |g: &BuiltStructure, lib: &Library| mr_core::members::as_compiled(g, lib).is_err_and(|e| e.iter().any(|e| e.parts_not_given));
    let once = |seed: &u64, lib: &Library| draws(lib, *seed, NODES).next().is_some_and(|g| refused(&g, lib));
    let mut lib = mr_parts::library();
    println!("of the library itself: {} of {SEEDS} seeds", (0..SEEDS).filter(|s| once(s, &lib)).count());
    for (_, make) in lib.components_mut() {
        let own = make.clone();
        *make = mr_core::component_maker(move || {
            let mut c = own();
            c.outputs.iter_mut().for_each(|o| o.gives.clear());
            c
        });
    }
    let seeds: Vec<u64> = (0..SEEDS).filter(|s| once(s, &lib)).take(REFUSED).collect();
    println!("planted: seeds {seeds:?} refused at first");
    assert_eq!(seeds.len(), REFUSED);
    for seed in seeds {
        let g = sample(&lib, seed);
        assert_eq!(g, sample(&lib, seed), "seed {seed} draws the same structure twice");
        assert!(!refused(&g, &lib), "seed {seed}: kept, and refused\n{g}");
    }
}

/// A component more changes the structures it is drawn into and no other: planted, copies of a
/// technique (as many as its type has components, so that some are drawn) and of a
/// generator its type then lists too. Every attempt at a structure not holding a copy is the one
/// drawn without them, and no structure changes for a generator more, which is an input node as
/// those before it.
#[test]
fn a_component_more_changes_only_the_structures_it_is_drawn_into() {
    let lib = mr_parts::library();
    let made = lib.made();
    let of = |m: Meaning| made.parts.iter().find(|p| p.meaning == Some(m) && p.component.outputs[0].stored.is_some()).expect("such a part");
    let changed = |more: &Library| {
        let holds = |g: &BuiltStructure| g.nodes.iter().any(|n| n.component.starts_with("planted_more"));
        let mut changed = 0;
        for seed in 0..SEEDS {
            for (now, was) in draws(more, seed, NODES).zip(draws(&lib, seed, NODES)).take(2) {
                assert!(now == was || holds(&now), "seed {seed}: changed, and holds no copy\n{was}\n{now}");
            }
            changed += usize::from(sample(more, seed) != sample(&lib, seed));
        }
        changed
    };
    let technique = of(Meaning::Compared);
    let copies = made.of_type(made.type_name(technique).unwrap()).count();
    let mut more = lib.clone();
    let make = lib.listed(technique.name).unwrap().1.clone();
    more.components_mut().extend((0..copies).map(|i| (&*format!("planted_more_{i}").leak(), make.clone())));
    let n = changed(&more);
    println!("{copies} copies of `{}` more: {n} of {SEEDS} structures changed, each holding one", technique.name);
    assert!(n > 0, "no copy drawn");

    let generator = of(Meaning::Generator);
    let ty = generator.component.outputs[0].typed();
    let mut more = lib.clone();
    let make = lib.listed(generator.name).unwrap().1.clone();
    more.components_mut().insert(0, ("planted_more", make));
    for (_, make) in more.components_mut() {
        let own = make.clone();
        *make = mr_core::component_maker(move || {
            let mut c = own();
            for p in c.inputs.iter_mut().filter(|p| p.typed() == ty) {
                p.generators = Box::leak([&["planted_more"], p.generators].concat().into_boxed_slice());
            }
            c
        });
    }
    assert_eq!(changed(&more), 0, "a generator more");
}
