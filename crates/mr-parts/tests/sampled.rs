//! The fourth binding test: with fusion off, sampled valid graphs run, and their fused outputs'
//! ideal-ness is measured. Graphs are sampled from the library by seed
//! ([`mr_core::sample::sample`]: components wired by type alone). Each is compiled unfused:
//! refused, every reason must be one the document lists as making a graph invalid (any other,
//! "not yet" included, is a finding); valid, it runs a few
//! frames at each of a few sizes its seed gives (changing while it runs, no elements among them,
//! an input stating one sometimes of its own: [`mr_core::sample::sizes`]; its input nodes fed
//! values the library's generators make, [`mr_core::sample::Feeds`]), where a node refusing an
//! input outside the region it states is a defined failure (counted) and any other failure is a finding. Then it is compiled fused
//! (builds waited for) and runs the same frames; each output is compared with the unfused one
//! in its type's own measure ([`Compared`]) and the ideal-ness printed per graph and in total,
//! no tolerance asserted, with how many graphs fused an edge (at least [`FUSING`] in a full
//! run: further seeds sampled until so many did, bounded, their findings kept; per graph the
//! components drawn and why each stored edge is not fused printed); a difference of a kind not
//! counted in steps is a finding. Findings fail the test with the seed and the graph's text, to be replayed by `MR_SAMPLED_SEED=N`.
//!
//! `MR_SAMPLED_SEEDS=N` samples seeds 0..N (default [`SEEDS`]), and the seeds in [`REPLAY`]
//! always run beside them; seeds in [`LEFT_OUT`] are left
//! out of the default set, each with its finding written beside it.

use std::collections::BTreeMap;

use mr_core::check::Compared;
use mr_core::sample::{Feeds, sample, sizes};
use mr_core::{
    Access, Builds, Component, Domain, DynNode, EdgeHow, EdgeOf, FnDecl, Graph, InputElement, Io, Meaning, MetaField,
    MetaValue, NodeType, Options, Out, Port, Program, Read, Stored, Write, input,
};
use std::sync::OnceLock;

/// Seeds sampled by default.
const SEEDS: u64 = 100;

/// Graphs that fused an edge a full run asks for (a tenth of [`SEEDS`]): fewer among the seeds
/// sampled, further seeds are sampled until so many did, up to [`FURTHEST`].
const FUSING: usize = 10;

/// The seed further sampling stops before.
const FURTHEST: u64 = 10 * SEEDS;

/// Seeds left out of the default set, each with what it found (never silently).
const LEFT_OUT: &[(u64, &str)] = &[];

/// Seeds whose graphs once found something, each with what it found: they stay tests.
const REPLAY: &[(u64, &str)] = &[
    (153, "a GPU node bound to an empty state buffer smaller than one element the shader declares"),
    (205, "the same as seed 153, through another world"),
    (1161, "a march by screen columns panicked at an output of columns without rows"),
    (3557, "a late value not fitted to its grid, read by a writer compiled into its reader"),
];

/// How many sizes each valid graph runs at, the longest side of one, frames per size.
const SIZES: usize = 3;
const MOST: u32 = 32;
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

/// The lasting reason a reason is, if it is one; a refusal beginning "not yet" is none (the
/// system states no gap any more, so one is a finding).
fn classify(reason: &str) -> Option<&'static str> {
    LASTING.iter().find(|(_, starts)| starts.iter().any(|s| reason.starts_with(s))).map(|(r, _)| *r)
}

/// One frame's outputs (name, words, stored form), the values arrived on asynchronous edges
/// and those the frame replaced untaken (named `replaced NODE`).
type Frame = (Vec<(String, Vec<u32>, Stored)>, Vec<(String, u64)>);

/// Per input node whose type states a size: its name, its type's port and the fields to set.
type Size = Vec<(String, Port, Vec<(String, f64)>)>;

/// The sizes graph `g` of seed `seed` runs at, one after the other.
fn sized(g: &Graph, seed: u64) -> Vec<Size> {
    let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
    let stating = mr_parts::dimensioned(&inputs);
    let port = |name: &str| input::stored_type(&mr_parts::library(), &g.inputs.iter().find(|i| i.name == name).unwrap().ty).unwrap();
    sizes(seed, SIZES, stating.len(), MOST)
        .into_iter()
        .map(|step| stating.iter().zip(step).map(|((name, d), size)| (name.clone(), port(name), d.set(size))).collect())
        .collect()
}

/// Of graph `g`, the sizes `steps` one after the other, each set on every input node whose
/// type states a size.
fn sized_as(g: &Graph, steps: &[[u32; 2]]) -> Vec<Size> {
    let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
    let stating = mr_parts::dimensioned(&inputs);
    let port = |name: &str| input::stored_type(&mr_parts::library(), &g.inputs.iter().find(|i| i.name == name).unwrap().ty).unwrap();
    steps.iter().map(|&size| stating.iter().map(|(name, d)| (name.clone(), port(name), d.set(size))).collect()).collect()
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
            let out = p.frame_stored().map_err(|f| f.to_string())?;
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
    /// Edges the fused programs fused, the graphs with one, and builds they made.
    fused: usize,
    fusing: usize,
    builds: usize,
    /// Edges sampled, by timing.
    timings: BTreeMap<&'static str, usize>,
    findings: Vec<String>,
}

fn finding(t: &mut Tally, seed: u64, g: &Graph, what: String) {
    t.findings.push(format!("seed {seed}: {what}\n{g}"));
}

fn one(t: &mut Tally, seed: u64) {
    let g = sample(&mr_parts::library(), seed);
    let sizes = sized(&g, seed);
    one_graph(t, seed, g, sizes);
}

/// Graph `g` run unfused and fused over `sizes`, its inputs fed values of seed `seed`: tallied
/// in `t`, what differs a finding.
fn one_graph(t: &mut Tally, seed: u64, g: Graph, sizes: Vec<Size>) {
    let lib = mr_parts::library();
    t.sampled += 1;
    for e in &g.edges {
        *t.timings.entry(e.timing()).or_default() += 1;
    }
    match Graph::parse(&g.to_string()) {
        Ok(back) if back == g => {}
        _ => return finding(t, seed, &g, "its text does not read back as the same graph".into()),
    }
    let unfused = Options { fuse: false, ..Options::default() };
    let fed = |t: &mut Tally, p: &Program| match Feeds::new(&lib, p, seed) {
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
                    Some(r) => *t.lasting.entry(r).or_default() += 1,
                    None => finding(t, seed, &g, format!("refused for a reason the document does not list (a gap stated as \"not yet\" is a finding): {i}")),
                }
            }
            println!("seed {seed}: invalid: {}", invalid.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "));
            return;
        }
    };
    t.valid += 1;
    let finding = |t: &mut Tally, what: String| {
        let shown: Vec<String> = sizes.iter().map(|step| step.iter().map(|(n, _, f)| format!("{n} {}x{}", f[0].1, f[1].1)).collect::<Vec<_>>().join(", ")).collect();
        finding(t, seed, &g, format!("{what}\nsizes: {}", shown.join("; ")));
    };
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
    let fused = Options { fuse: true, builds: Builds::Wait, ..Options::default() };
    let mut q = match Program::compile_with(&g, &lib, fused) {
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
            EdgeHow::Stored(why) => Some(format!("{} ({why})", e.edge)),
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
    TYPE.get_or_init(|| input::stored_types(&mr_parts::library()).into_iter().find(|(_, p)| p.parts.is_some()).expect("a stored type stating parts"))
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
        io.put_value(0, (stored.download)(&words, None));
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
            pure: true,
            apis: mr_parts::library().apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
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

/// The node type of [`generator`]: a source of [`parted`]'s type.
fn source() -> NodeType {
    let port = &parted().1;
    NodeType {
        doc: "Gives values of the type.",
        outputs: vec![EdgeOf { ty: port.ty, ty_name: port.ty_name }],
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

/// An input is fed the parts it holds, asked of the program, by a generator giving parts on
/// demand: none, all.
#[test]
fn an_input_is_fed_exactly_the_parts_it_holds() {
    const ALL: u32 = u32::MAX;
    let (name, port) = parted();
    let parts = port.parts.clone().unwrap();
    let all = (1 << parts.parts.len()) - 1;
    for held in [0, all] {
        let mut lib = mr_parts::library();
        lib.components.extend([("gives", mr_core::component_maker(generator)), ("none", mr_core::component_maker(reader::<0>)), ("every", mr_core::component_maker(reader::<ALL>))]);
        lib.types.push(("planted_source", source));
        let node = if held == 0 { "none" } else { "every" };
        let g = Graph::parse(&format!("input i : {name}\nnode r = {node}\nedge i -> r.in\noutput o = r.out\n")).unwrap();
        let mut p = Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{node}: {e:?}"));
        let element = InputElement::of(name, &parts.names(held));
        assert_eq!(p.input_element("i"), Ok(&element));
        let mut feeds = Feeds::new(&lib, &p, 1).unwrap();
        let stored = port.holding(held).stored.unwrap();
        let given = (stored.upload)(&(stored.download)(&words(held), None));
        assert_eq!(feeds.values().unwrap(), [("i".to_string(), element, given.clone())]);
        feeds.feed(&mut p).unwrap();
        assert_eq!(p.frame_stored().unwrap()[0].1, given, "{node}");
    }
}

/// What an input of a stored type holds does not depend on which component carries the type
/// first: a component listed first, reading every part of [`parted`]'s type, changes none of
/// the stored types there were.
#[test]
fn stored_types_are_the_same_whichever_component_carries_one_first() {
    const ALL: u32 = u32::MAX;
    let before = input::stored_types(&mr_parts::library());
    let mut lib = mr_parts::library();
    lib.components.insert(0, ("planted_reads_every_part", mr_core::component_maker(reader::<ALL>)));
    let after = input::stored_types(&lib);
    let facts = |t: &[(String, Port)]| -> Vec<String> {
        let known = t.iter().filter(|(_, p)| before.iter().any(|(_, b)| b.ty == p.ty));
        known.map(|(n, p)| format!("{n} {:?} {:?} {:?}", p.reads, p.gives, p.carries)).collect()
    };
    assert_eq!(facts(&after), facts(&before));
    assert!(after.iter().all(|(_, p)| p.reads.is_empty()), "{:?}", facts(&after));
}

/// A graph once found by sampling: a walk in WGSL on the gpu, called by rays on the cpu, over an
/// octree arriving by a late edge, itself fed changes by another late edge, its sizes changing
/// between frames.
const LATE_OCTREE_WALK: &str = "\
input i0 : View
input i1 : View
input i2 : Arc<Vec<Change>>
input i3 : View
kernel k_gpu = gpu
node n0 = pixel_rays api scalar
node n1 = pinhole_reference
node n2 = octree_restart_walk in k_gpu api wgsl
node n3 = sparse_octree
node n4 = volume_probe api scalar seed=25377
edge n1.camera -> n0.camera
edge n2.query -> n0.query
edge i0.value -> n0.view
edge i1.value -> n1.view
edge n3.volume -> n2.volume late
edge i2.value -> n3.changes late
edge n3.volume -> n4.volume
edge i3.value -> n4.view
output n0_hits = n0.hits
output n4_samples = n4.samples
";

/// [`LATE_OCTREE_WALK`] gives the same outputs fused as unfused, at the sizes it was found at.
#[test]
fn a_walk_in_wgsl_over_a_late_octree_gives_the_same_hits_fused_and_unfused() {
    let _keep = mr_core::Keep::new();
    let g = Graph::parse(LATE_OCTREE_WALK).unwrap();
    let sizes = sized_as(&g, &[[27, 11], [11, 27], [2, 30]]);
    let mut t = Tally::default();
    one_graph(&mut t, 5, g, sizes);
    assert_eq!(t.ran, 1, "it runs");
    assert!(t.findings.is_empty(), "{}", t.findings.join("\n"));
}

#[test]
fn sampled_valid_graphs_run_and_fused_is_measured() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let mut t = Tally::default();
    let left_out = |s: &u64| LEFT_OUT.iter().any(|(l, _)| l == s);
    // The seeds, and whether the run is a full one (sampling further seeds where too few fused).
    let (seeds, full): (Vec<u64>, bool) = match std::env::var("MR_SAMPLED_SEED") {
        Ok(s) => (vec![s.parse().expect("MR_SAMPLED_SEED is a number")], false),
        Err(_) => {
            let n = std::env::var("MR_SAMPLED_SEEDS").map_or(SEEDS, |s| s.parse().expect("MR_SAMPLED_SEEDS is a number"));
            let replayed = REPLAY.iter().map(|(s, _)| *s).filter(|s| *s >= n);
            ((0..n).chain(replayed).filter(|s| !left_out(s)).collect(), n >= SEEDS)
        }
    };
    for (seed, why) in LEFT_OUT {
        println!("seed {seed} left out: {why}");
    }
    for &seed in &seeds {
        one(&mut t, seed);
    }
    let mut further = (0..FURTHEST).filter(|s| full && !seeds.contains(s) && !left_out(s));
    let mut last = None;
    while t.fusing < FUSING
        && let Some(seed) = further.next()
    {
        one(&mut t, seed);
        last = Some(seed);
    }
    if let Some(last) = last {
        println!("further seeds sampled to {last}: {} graphs fused an edge", t.fusing);
    }
    let lasting: Vec<String> = t.lasting.iter().map(|(r, n)| format!("{n}x {r}")).collect();
    let timings: Vec<String> = t.timings.iter().map(|(r, n)| format!("{n} {r}")).collect();
    println!(
        "sampled {} (edges: {}), valid {}, ran {}, refused in a region {}; invalid for: {}; fused ideal-ness {:.4} % ({} of {}){}, {} edges fused in {} graphs, {} builds",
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
    assert!(t.findings.is_empty(), "{} findings:\n{}", t.findings.len(), t.findings.join("\n"));
    let fusing = t.fusing;
    assert!(!full || fusing >= FUSING, "{fusing} of {} graphs run fused an edge, seeds to {FURTHEST}", t.ran);
}
