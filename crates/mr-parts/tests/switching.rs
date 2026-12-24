//! Features switched while a program runs (`mr_core::compile::Switching`): a view's knobs
//! `switchable.FEATURE` state the set; the feature's own knob then switches it with no
//! recompilation. With the library: the spine, lighting in the set, switched off and on while
//! it runs, gives word for word the frames of the spine compiled for each request, at once at
//! each switch, and the combination compiled again finds every build of its code already loaded.
//! With planted parts and the planted view's three features: 1 + k programs compiled for k = 3,
//! never 2^k, each run giving what its combination compiled alone gives; a switch to a
//! combination not ready waits, the present one running, and is made once it is; what is kept
//! stays within the cap; a member the graph cannot be switched to, a feature the type does not
//! state and a value other than 0 or 1 are refused by name; no set prepares nothing. A switch
//! takes over a running asynchronous producer with its state, as a program compiled anew does,
//! and the values of a type of changes waiting for the part switched: every one arrives after it; what the
//! caller counts (a gate's bytes, calls through open values) goes on being counted.
use mr_core::{
    Access, Builds, Category, Component, Domain, DynNode, Feature, FnDecl, Graph, Io, Kind, Library,
    Options, Out, Port, Program, Read, Stored, Value, Write,
};
use mr_core::structure::Gate;
use mr_parts::planted;
use std::sync::atomic::{AtomicU64, Ordering};
use mr_testing::{built, set_field};

const SIZE: [u32; 2] = [64, 40];

fn options() -> Options {
    Options { builds: Builds::Wait, ..Options::default() }
}

fn compiled(g: &Graph, lib: &Library) -> Result<Program, String> {
    Program::compile_with(g, lib, options()).map_err(|e| mr_core::compile::said(&e))
}

// ---- Lighting, with the library.

/// The spine, lighting requested as `lighting` says, in the switchable set where `switchable`.
fn spine(lighting: f64, switchable: bool) -> Graph {
    let mut g = mr_testing::graph("spine");
    set_field(&mut g, "view", "lighting", Some(lighting));
    set_field(&mut g, "view", "switchable.lighting", switchable.then_some(1.0));
    g
}

/// A fed program of `g` at the tests' size.
fn fed(g: &Graph, lib: &Library) -> mr_parts::feed::Fed {
    let mut fed = mr_testing::fed(compiled(g, lib).unwrap());
    mr_parts::set_size(&mut fed.program, SIZE).unwrap();
    fed
}

/// The first output's words of each of `n` frames.
fn frames(fed: &mut mr_parts::feed::Fed, n: usize) -> Vec<Vec<u32>> {
    (0..n).map(|_| fed.frame().unwrap().remove(0).words.to_vec()).collect()
}

#[test]
fn the_spine_switches_lighting_off_and_on_as_compiled_for_each() {
    let lib = mr_parts::library();
    let (mut lit, mut unlit) = (fed(&spine(1.0, false), &lib), fed(&spine(0.0, false), &lib));
    let (lit_frames, unlit_frames) = (frames(&mut lit, 6), frames(&mut unlit, 6));
    assert_ne!(lit_frames[5], unlit_frames[5], "lit and unlit give the same image");
    let mut switched = fed(&spine(1.0, true), &lib);
    switched.program.finish_preparing().unwrap();
    let s = switched.program.switching().expect("a set");
    assert_eq!((s.present.clone(), s.prepared.clone(), s.compiled), (vec![true], vec![vec![false]], 2));
    let mut got = frames(&mut switched, 2);
    switched.program.set_knob("view", "lighting", 0.0).unwrap();
    // At once: the program compiled before runs from the next frame on.
    let s = switched.program.switching().unwrap();
    assert_eq!((s.present, s.waiting), (vec![false], None));
    assert!(switched.program.inputs().iter().all(|(n, _)| !n.starts_with("world.lighting")), "{:?}", switched.program.inputs());
    got.extend(frames(&mut switched, 2));
    switched.program.finish_preparing().unwrap();
    let before = switched.program.builds().len();
    switched.program.set_knob("view", "lighting", 1.0).unwrap();
    assert_eq!(switched.program.switching().unwrap().waiting, None);
    got.extend(frames(&mut switched, 2));
    let expected: Vec<Vec<u32>> = [&lit_frames[..2], &unlit_frames[2..4], &lit_frames[4..]].concat();
    assert!(got == expected, "the frames switched differ from those compiled for each request");
    // Compiled again, the lit combination built nothing: every build was loaded before.
    let again = &switched.program.builds()[before..];
    assert!(!again.is_empty(), "the lit program builds code");
    assert!(again.iter().all(|b| b.how.as_deref().is_ok_and(|h| h.contains("already loaded"))), "{again:?}");
    assert_eq!(switched.program.switching().unwrap().refused, vec![]);
}

#[test]
fn a_feature_the_graph_does_not_support_is_refused_in_the_set() {
    let lib = mr_parts::library();
    let mut g = spine(1.0, true);
    set_field(&mut g, "view", "switchable.textures", Some(1.0));
    let e = compiled(&g, &lib).err().expect("refused");
    assert!(e.contains("`textures` of the switchable set cannot be switched on"), "{e}");
    assert!(!e.contains("`lighting` of the switchable set"), "{e}");
}

// ---- Three planted features: `shine`, `gleam` and `glint` of the planted view.

const LOOK: Kind = Kind { name: "look", doc: "planted" };
const FEATURES: [Feature; 3] = [
    Feature { name: "shine", doc: "planted", concerns: &[LOOK] },
    Feature { name: "gleam", doc: "planted", concerns: &[LOOK] },
    Feature { name: "glint", doc: "planted", concerns: &[LOOK] },
];

/// A planted value: a list of words.
struct Words(Vec<u32>);

fn words(name: &'static str) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Words>().expect("words").0.clone();
    let download = |w: &[u32], _: Option<Value>, _: u32| -> Value { Box::new(Words(w.to_vec())) };
    let category = Category::new("Words", "A planted list of words.").carrying(&[LOOK]);
    Port::of::<Words>(name).stored(Stored::new(1, upload, download)).category(category)
}

/// The native API and one holding words, of the library.
fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

fn first(io: &Io, i: usize) -> u32 {
    io.input::<Words>(i).0.first().copied().unwrap_or(0)
}

fn once(name: &'static str, reads: &[usize]) -> FnDecl {
    FnDecl {
        reads: reads.iter().map(|&input| Read::Input { input, how: Access::AtAny }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0],
        ..FnDecl::new(name, Domain::Once)
    }
}

/// Gives `[n]`.
struct Constant(u32);
impl DynNode for Constant {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Words(vec![self.0]));
    }
}

/// Its input `x`, plus its input `glow` when made with its feature.
struct Glowing(bool);
impl DynNode for Glowing {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glow = if self.0 { first(io, 1) } else { 0 };
        io.put(0, Words(vec![first(io, 0) + glow]));
    }
}

fn constant(n: u32) -> Component {
    let f = once("make", &[]);
    Component { outputs: vec![words("out")], functions: vec![f], ..Component::new("A planted part.", mr_core::node_maker(move |_| Box::new(Constant(n)))) }
}

/// Adds `glow` to `x` with feature `f`, read from its view.
fn glowing(f: Feature) -> Component {
    let view = planted::sight::sight("view", apis().0, apis().1);
    let inputs = vec![words("x"), words("glow").only_with(f), view.reads(f.name)];
    let new = mr_core::node_maker(move |k| Box::new(Glowing(k.with(f.name))));
    Component { inputs, outputs: vec![words("out").carries("x")], functions: vec![once("paint", &[0, 1])], ..Component::new("A planted part.", new) }
}

/// Gives `[n]` at its nth run: its state. Counts as a call of an open value too.
#[derive(Default)]
struct Counting(u32);
impl DynNode for Counting {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.open_calls().tick();
        self.0 += 1;
        io.put(0, Words(vec![self.0]));
    }
}

/// A planted list of changes, each a step of one.
struct Steps(Vec<u32>);

fn steps(name: &'static str) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Steps>().expect("steps").0.clone();
    let download = |w: &[u32], _: Option<Value>, _: u32| -> Value { Box::new(Steps(w.to_vec())) };
    Port::of::<Steps>(name).stored(Stored::new(1, upload, download)).changes(mr_core::end_to_end)
}

/// How many runs of `stepping` began.
static STEPPED: AtomicU64 = AtomicU64::new(0);

/// Gives one step a run.
struct Stepping;
impl DynNode for Stepping {
    fn call(&mut self, _: usize, io: &mut Io) {
        STEPPED.fetch_add(1, Ordering::SeqCst);
        io.put(0, Steps(vec![1]));
    }
}

fn stepping() -> Component {
    let f = FnDecl { pure: false, ..once("step", &[]) };
    Component { outputs: vec![steps("out")], functions: vec![f], ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(Stepping))) }
}

/// The steps its run took, plus its input `glow` when made with its feature.
struct Counted(bool);
impl DynNode for Counted {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glow = if self.0 { first(io, 1) } else { 0 };
        io.put(0, Words(vec![io.input::<Steps>(0).0.len() as u32 + glow]));
    }
}

/// [`Counted`] of `shine`, reading its steps asynchronously.
fn steps_later() -> Component {
    let f = FEATURES[0];
    let view = planted::sight::sight("view", apis().0, apis().1);
    let inputs = vec![steps("x").asynchronous(), words("glow").only_with(f), view.reads(f.name)];
    let new = mr_core::node_maker(move |k| Box::new(Counted(k.with(f.name))));
    Component { inputs, outputs: vec![words("out")], functions: vec![once("count", &[0, 1])], ..Component::new("A planted part.", new) }
}

fn planted_library() -> Library {
    let mut lib = mr_parts::library();
    let counting = || {
        let f = FnDecl { pure: false, ..once("count", &[]) };
        Component { outputs: vec![words("out")], functions: vec![f], ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(Counting::default()))) }
    };
    let shines_later = || {
        let mut c = glowing(FEATURES[0]);
        c.inputs[0] = words("x").asynchronous();
        c
    };
    lib.components_mut().extend([
        ("counting", mr_core::component_maker(counting)),
        ("shines_later", mr_core::component_maker(shines_later)),
        ("stepping", mr_core::component_maker(stepping)),
        ("steps_later", mr_core::component_maker(steps_later)),
        ("one", mr_core::component_maker(|| constant(1))),
        ("ten", mr_core::component_maker(|| constant(10))),
        ("hundred", mr_core::component_maker(|| constant(100))),
        ("thousand", mr_core::component_maker(|| constant(1000))),
        ("shines", mr_core::component_maker(|| glowing(FEATURES[0]))),
        ("gleams", mr_core::component_maker(|| glowing(FEATURES[1]))),
        ("glints", mr_core::component_maker(|| glowing(FEATURES[2]))),
    ]);
    lib
}

/// `one`, then a node per feature of `features` adding its constant where its feature is on
/// (`on`), the view requesting them and stating `set` switchable.
fn planted_graph(features: usize, on: &[bool], set: &[&str]) -> Graph {
    built(|s| {
        let mut v = s.input("Vec<Sight<0>>").named("v");
        for (f, &o) in FEATURES.iter().zip(on) {
            v = v.field(f.name, i32::from(o));
        }
        for f in set {
            v = v.field(&format!("switchable.{f}"), 1);
        }
        let mut x = s.node("one").named("one").out("out");
        let parts = [("shines", "ten"), ("gleams", "hundred"), ("glints", "thousand")];
        for (component, glow) in &parts[..features] {
            let n = s.node(component).named(component);
            n.read("x", x);
            n.read("glow", s.node(glow).named(glow).out("out"));
            n.read("view", v);
            x = n.out("out");
        }
        s.output(x).named("out");
    })
}

fn value(p: &mut Program) -> u32 {
    p.next_values().unwrap()[0].words[0]
}

/// What the graph of combination `on` compiled alone gives.
fn alone(lib: &Library, on: &[bool]) -> u32 {
    value(&mut compiled(&planted_graph(3, on, &[]), lib).unwrap())
}

#[test]
fn three_features_compile_one_plus_three_programs_and_switch_at_once() {
    let lib = planted_library();
    let set = ["shine", "gleam", "glint"];
    let mut p = compiled(&planted_graph(3, &[true, false, false], &set), &lib).unwrap();
    p.finish_preparing().unwrap();
    let s = p.switching().unwrap();
    assert_eq!(s.set.iter().map(|m| m.feature.as_str()).collect::<Vec<_>>(), set);
    let mut prepared = s.prepared.clone();
    prepared.sort();
    assert_eq!(prepared, vec![vec![false, false, false], vec![true, false, true], vec![true, true, false]]);
    assert_eq!(s.compiled, 1 + 3, "1 + k, not 2^k");
    assert_eq!(value(&mut p), 11);
    assert_eq!(alone(&lib, &[true, false, false]), 11);
    // One switch away: at once.
    p.set_knob("v", "gleam", 1.0).unwrap();
    let s = p.switching().unwrap();
    assert_eq!((s.present, s.waiting), (vec![true, true, false], None));
    assert_eq!(value(&mut p), alone(&lib, &[true, true, false]));
    p.finish_preparing().unwrap();
    // Its three neighbours compiled, the one left among them (its program taken over); the two
    // no longer near are kept, within the cap.
    let s = p.switching().unwrap();
    assert_eq!(s.compiled, 4 + 3, "{:?}", s.prepared);
    assert!(s.prepared.len() <= 3 + Options::default().kept_paths as usize, "{:?}", s.prepared);
    // Two at once: the second leads to a neighbour of the first, which may not be ready yet.
    p.set_knob("v", "shine", 0.0).unwrap();
    p.set_knob("v", "glint", 1.0).unwrap();
    let target = vec![false, true, true];
    match p.switching().unwrap().waiting {
        Some(w) => {
            assert_eq!(w, target);
            // The present one runs until it is ready.
            let present = p.switching().unwrap().present;
            assert_ne!(present, target);
            assert_eq!(value(&mut p), alone(&lib, &present));
        }
        None => assert_eq!(p.switching().unwrap().present, target),
    }
    p.finish_preparing().unwrap();
    let s = p.switching().unwrap();
    assert_eq!((s.present, s.waiting, s.refused), (target.clone(), None, vec![]));
    assert_eq!(value(&mut p), alone(&lib, &target));
    assert_eq!(value(&mut p), 1101);
}

#[test]
fn a_switch_takes_over_a_running_producer_with_its_state() {
    let lib = planted_library();
    let g = built(|s| {
        let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
        let n = s.node("shines_later").named("shines");
        n.read("x", s.node("counting").named("counting").out("out")).asynchronous();
        n.read("glow", s.node("ten").named("ten").out("out"));
        n.read("view", v);
        s.output(n.out("out")).named("out");
    });
    let mut p = compiled(&g, &lib).unwrap();
    p.finish_preparing().unwrap();
    // The producer counted to 5 at least.
    let mut counted = 0;
    for _ in 0..100_000 {
        counted = value(&mut p);
        if counted >= 5 {
            break;
        }
    }
    assert!(counted >= 5, "{counted}");
    p.set_knob("v", "shine", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().present, vec![true]);
    // Switched, the count goes on from where it was: the producer and its state taken over.
    let now = value(&mut p);
    assert!(now >= counted + 10, "{now}: the count restarted (was {counted}), the glow 10 added");
}

/// The counts a caller holds go on across a switch: the bytes of a gate only the combination
/// switched to has, and the calls through open values.
#[test]
fn a_switch_goes_on_counting_where_the_caller_looks() {
    let lib = planted_library();
    let g = built(|s| {
        let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
        let n = s.node("shines").named("shines");
        n.read("x", s.node("counting").named("counting").out("out"));
        n.read("glow", s.node("ten").named("ten").out("out")).gate(Gate::default().knob("latency", 0));
        n.read("view", v);
        s.output(n.out("out")).named("out");
    });
    let mut p = compiled(&g, &lib).unwrap();
    p.finish_preparing().unwrap();
    let (traffic, open) = (p.traffic(), p.open_calls());
    open.counting(true);
    assert_eq!((value(&mut p), traffic.taken(), open.calls()), (1, 0, 1));
    p.set_knob("v", "shine", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().present, vec![true]);
    assert_eq!(value(&mut p), 2 + 10);
    assert_eq!(open.calls(), 2, "the calls the caller counts");
    assert!(traffic.taken() > 0, "the bytes of the gate switched to");
    assert_eq!(p.traffic().taken(), traffic.taken());
}

#[test]
fn a_switch_keeps_the_changes_waiting_for_the_part_switched() {
    let lib = planted_library();
    let g = built(|s| {
        let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
        let n = s.node("steps_later").named("counts");
        n.read("x", s.node("stepping").named("stepping").out("out")).asynchronous().knob("waiting", 4.0);
        n.read("glow", s.node("ten").named("ten").out("out"));
        n.read("view", v);
        s.output(n.out("out")).named("out");
    });
    let mut p = compiled(&g, &lib).unwrap();
    p.finish_preparing().unwrap();
    // The first run takes nothing; the producer then finishes the four that may wait, and stops.
    assert_eq!(value(&mut p), 0);
    let start = std::time::Instant::now();
    while STEPPED.load(Ordering::SeqCst) < 4 || !p.settled() {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "the producer stopped short");
        std::thread::yield_now();
    }
    assert_eq!(STEPPED.load(Ordering::SeqCst), 4);
    p.set_knob("v", "shine", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().present, vec![true]);
    // Switched, its first run takes the four that waited, the glow 10 added.
    assert_eq!(value(&mut p), 4 + 10);
}

#[test]
fn the_set_refuses_what_cannot_be_switched_by_name() {
    let lib = planted_library();
    // Two of the three features' nodes: `glint` is supported by nothing.
    let e = compiled(&planted_graph(2, &[true, false, false], &["gleam", "glint"]), &lib).err().expect("refused");
    assert!(e.contains("`glint` of the switchable set cannot be switched on"), "{e}");
    assert!(!e.contains("`gleam` of the switchable set"), "{e}");
    let e = compiled(&planted_graph(3, &[true, false, false], &["sparkle"]), &lib).err().expect("refused");
    assert!(e.contains("knob `switchable.sparkle`: its type `Vec<Sight<0>>` states no feature `sparkle`"), "{e}");
    let mut g = planted_graph(3, &[true, false, false], &[]);
    set_field(&mut g, "v", "switchable.shine", Some(2.0));
    let e = compiled(&g, &lib).err().expect("refused");
    assert!(e.contains("knob `switchable.shine` is 1 (switchable) or 0, not 2"), "{e}");
    let mut p = compiled(&planted_graph(3, &[true, false, false], &["shine"]), &lib).unwrap();
    let e = p.set_knob("v", "shine", 0.5).expect_err("refused");
    assert!(e.contains("1 (on) or 0, not 0.5"), "{e}");
}

#[test]
fn no_set_prepares_nothing() {
    let lib = planted_library();
    let mut p = compiled(&planted_graph(3, &[true, false, false], &[]), &lib).unwrap();
    assert_eq!(p.switching(), None);
    p.finish_preparing().unwrap();
    assert_eq!(value(&mut p), 11);
    // Not in a set, a feature's knob switches nothing at run time, as before.
    let mut g = planted_graph(3, &[true, false, false], &["shine"]);
    set_field(&mut g, "v", "switchable.shine", Some(0.0));
    assert_eq!(compiled(&g, &lib).unwrap().switching(), None);
}
