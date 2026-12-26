//! Features switched while a program runs (`mr_core::compile::Switching`): a view's knobs
//! `switchable.FEATURE` state the set; the feature's own knob then switches it with no
//! recompilation, also one bringing a node no input of its own. With the library: the spine,
//! lighting in the set, switched off and on while it runs, gives word for word the frames of the
//! spine compiled for each request, at once at each switch, and the combination compiled again
//! finds every build of its code already loaded.
//! With planted parts and the planted view's three features: 1 + k programs compiled for k = 3,
//! never 2^k, each run giving what its combination compiled alone gives; a switch to a
//! combination not ready waits, the present one running, and is made once it is; what is kept
//! stays within the cap; a member the structure cannot be switched to, a feature the type does not
//! state and a value other than 0 or 1 are refused by name; no set prepares nothing. A switch
//! takes over a running asynchronous producer with its state, as a program compiled anew does,
//! and the values of a type of changes waiting for the caller's part, switched: every one arrives
//! after it; a producer whose own nodes the switch changes starts fresh, what waited for it and
//! what it finished lost, and the parts beside it go on with it; an input node made a section of
//! its own as the program runs gives the value its text states, once; what the
//! caller counts (a gate's bytes, calls through open values) goes on being counted. A feature of
//! the system itself (`mr_core::of_system`) is switched by its knob in no set, every part of the
//! program following, and stays as set over a switch and an observation.
use mr_core::{
    Access, Builds, Category, Component, Domain, DynNode, Feature, FnDecl, BuiltStructure, Io, Kind, Library,
    Merge, Options, Out, Parts, Port, Program, Read, Stored, TypePart, Value, Write,
};
use mr_core::structure::{Gate, Node, Output, Structure};
use mr_parts::planted;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use mr_testing::{built, set_field};

const SIZE: [u32; 2] = [64, 40];

fn options() -> Options {
    Options { builds: Builds::Wait, ..Options::default() }
}

fn compiled(g: &BuiltStructure, lib: &Library) -> Result<Program, String> {
    Program::compile_with(g, lib, options()).map_err(|e| mr_core::compile::said(&e))
}

// ---- Lighting, with the library.

/// The spine, lighting requested as `lighting` says, in the switchable set where `switchable`.
fn spine(lighting: f64, switchable: bool) -> BuiltStructure {
    let mut g = mr_testing::structure("spine");
    set_field(&mut g, "view", "lighting", Some(lighting));
    set_field(&mut g, "view", "switchable.lighting", switchable.then_some(1.0));
    g
}

/// A fed program of `g` at the tests' size.
fn fed(g: &BuiltStructure, lib: &Library) -> mr_parts::feed::Fed {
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
fn a_feature_the_structure_does_not_support_is_refused_in_the_set() {
    let lib = mr_parts::library();
    let mut g = spine(1.0, true);
    set_field(&mut g, "view", "switchable.textures", Some(1.0));
    let e = compiled(&g, &lib).err().expect("refused");
    assert!(e.contains("`textures` of the switchable set cannot be switched on"), "{e}");
    assert!(!e.contains("`lighting` of the switchable set"), "{e}");
}

/// A history of the spine's picture begins anew as lighting is switched: the first frame after is
/// the picture as it is now, nothing of the lit one left in it; the world it is made of stays.
#[test]
fn a_history_shows_nothing_of_the_lighting_switched_off() {
    let lib = mr_parts::library();
    let mut g = spine(1.0, true);
    let (name, from) = g.outputs[0].clone();
    let mut history = mr_testing::node_of("history", "temporal_accumulate");
    history.knobs.push(("weight".into(), 0.25));
    g.nodes.push(history);
    let mut last = mr_testing::link("history.colour", "history.last");
    last.late = true;
    g.edges.extend([mr_testing::link(&from.to_string(), "history.colour"), mr_testing::link("view", "history.view"), last]);
    g.outputs = vec![(name, mr_testing::end("history.colour")), ("bare".into(), from)];
    let mut p = fed(&g, &lib);
    p.program.finish_preparing().unwrap();
    let mut before = None;
    for lighting in [1.0, 0.0, 1.0] {
        p.program.set_knob("view", "lighting", lighting).unwrap();
        assert_eq!(p.program.switching().unwrap().waiting, None);
        let of_world = |n: &String| !n.starts_with("world.lighting");
        assert!(!p.program.restarted().iter().any(of_world), "lighting {lighting}: the world is given again");
        for k in 0..2 {
            let out = p.frame().unwrap();
            assert!(out[0].words == out[1].words, "lighting {lighting}, frame {k}: not the picture as it is now");
            assert_ne!(before.replace(out[1].words.clone()).filter(|_| k == 0).as_ref(), Some(&out[1].words), "lighting {lighting} changes nothing");
        }
        p.program.finish_preparing().unwrap();
    }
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
    const STEP: &[mr_core::Field] = &[mr_core::Field { name: "step", word: 0, number: mr_core::Number::U32 }];
    Port::of::<Steps>(name).stored(Stored { fields: STEP, ..Stored::new(1, upload, download) }).changes(mr_core::end_to_end)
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

thread_local! {
    /// How many steps a run of `striding` gives: of the caller's part, so on its test's thread.
    static STRIDES: std::cell::Cell<u32> = const { std::cell::Cell::new(1) };
}

/// Gives [`STRIDES`] steps a run.
struct Striding;
impl DynNode for Striding {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Steps(vec![1; STRIDES.get() as usize]));
    }
}

fn striding() -> Component {
    let f = FnDecl { pure: false, ..once("step", &[]) };
    Component { outputs: vec![steps("out")], functions: vec![f], ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(Striding))) }
}

/// The steps its run took, as many 1s as of its input `x` and 2s as of its input `y`, where made
/// with them (their indices); slower than what gives them, so some wait.
struct Relaying([Option<usize>; 2]);
impl DynNode for Relaying {
    fn call(&mut self, _: usize, io: &mut Io) {
        std::thread::sleep(Duration::from_millis(5));
        let of = |(i, k): (&Option<usize>, u32)| vec![k; i.map_or(0, |i| io.input::<Steps>(i).0.len())];
        let all = self.0.iter().zip(1..).flat_map(of).collect();
        io.put(0, Steps(all));
    }
}

/// [`Relaying`], reading asynchronously: `x` where `always`, and `y` with `shine` where `shown`.
fn relaying(always: bool, shown: bool) -> Component {
    let f = FEATURES[0];
    let mut inputs = vec![];
    if always {
        inputs.push(steps("x").asynchronous());
    }
    if shown {
        inputs.extend([steps("y").asynchronous().only_with(f), planted::sight::sight("view", apis().0, apis().1).reads(f.name)]);
    }
    let reads: Vec<usize> = (0..usize::from(always) + usize::from(shown)).collect();
    let new = mr_core::node_maker(move |k| Box::new(Relaying([always.then_some(0), (shown && k.with(f.name)).then_some(usize::from(always))])));
    let run = FnDecl { pure: false, ..once("relay", &reads) };
    Component { inputs, outputs: vec![steps("out")], functions: vec![run], ..Component::new("A planted part.", new) }
}

/// [`relaying`] its `x`, joined to what makes its input `glow` with `shine`.
fn relaying_glowing() -> Component {
    let f = FEATURES[0];
    let mut c = relaying(true, false);
    c.inputs.extend([words("glow").only_with(f), planted::sight::sight("view", apis().0, apis().1).reads(f.name)]);
    c.functions[0].reads.push(Read::Input { input: 1, how: Access::AtAny });
    c
}

/// A planted number, carrying no kind of information: no feature is asked of it.
struct Count(u32);

fn count(name: &'static str) -> Port {
    let upload = |v: &Value| vec![v.downcast_ref::<Count>().expect("a count").0];
    let download = |w: &[u32], _: Option<Value>, _: u32| -> Value { Box::new(Count(w[0])) };
    Port::of::<Count>(name).stored(Stored::new(1, upload, download))
}

/// The first word of its input `x`, as a number.
struct Counts;
impl DynNode for Counts {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Count(first(io, 0)));
    }
}

fn counts() -> Component {
    let new = mr_core::node_maker(|_| Box::new(Counts));
    Component { inputs: vec![words("x")], outputs: vec![count("out").carries("x")], functions: vec![once("number", &[0])], ..Component::new("A planted part.", new) }
}

/// `sums` reading as its `z` the word of `from`, as a number.
fn numbered<'s>(s: &'s Structure, sums: Node<'s>, from: Output<'s>) {
    let n = s.node("counts");
    n.read("x", from);
    sums.read("z", n.out("out"));
}

/// The 1s and the 2s that arrived at `p` since the start, its state, then the number `z`; `c`
/// and `d` are read, so what makes them is of its part.
#[derive(Default)]
struct Summing([u32; 2]);
impl DynNode for Summing {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.input::<Steps>(2).0.iter().for_each(|&k| self.0[k as usize - 1] += 1);
        io.put(0, Words(vec![self.0[0], self.0[1], io.input::<Count>(3).0]));
    }
}

fn summing() -> Component {
    let f = FnDecl { pure: false, ..once("sum", &[0, 1, 2, 3]) };
    let inputs = vec![steps("c"), steps("d"), steps("p").asynchronous(), count("z")];
    Component { inputs, outputs: vec![words("out").carries("p").carries("z")], functions: vec![f], ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(Summing::default()))) }
}

/// How many steps arrived at its input `x`, which it has with `shine`.
struct Looking(bool);
impl DynNode for Looking {
    fn call(&mut self, _: usize, io: &mut Io) {
        let steps = if self.0 { io.input::<Steps>(0).0.len() } else { 0 };
        io.put(0, Words(vec![steps as u32]));
    }
}

fn looking() -> Component {
    let f = FEATURES[0];
    let inputs = vec![steps("x").asynchronous().only_with(f), planted::sight::sight("view", apis().0, apis().1).reads(f.name)];
    let new = mr_core::node_maker(move |k| Box::new(Looking(k.with(f.name))));
    Component { inputs, outputs: vec![words("out")], functions: vec![once("look", &[0])], ..Component::new("A planted part.", new) }
}

/// The steps of its input `x`, read in its own part.
struct Passing;
impl DynNode for Passing {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Steps(io.input::<Steps>(0).0.clone()));
    }
}

fn passing() -> Component {
    let new = mr_core::node_maker(|_| Box::new(Passing));
    Component { inputs: vec![steps("x")], outputs: vec![steps("out")], functions: vec![once("pass", &[0])], ..Component::new("A planted part.", new) }
}

/// Hands on the words of its input `x`.
struct Handing;
impl DynNode for Handing {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Words(io.input::<Words>(0).0.clone()));
    }
}

/// Its input `x` plus its input `last`: a history, where `last` is its own output, late.
struct Trailing;
impl DynNode for Trailing {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Words(vec![first(io, 0) + first(io, 1)]));
    }
}

/// Refuses in its first run.
struct Refusing;
impl DynNode for Refusing {
    fn call(&mut self, _: usize, _: &mut Io) {
        mr_core::refuse("planted refusal");
    }
}

/// Planted open functions giving a number, 0 where none is there.
type Opened = std::sync::Arc<dyn Fn() -> u32 + Send + Sync>;

fn opened(name: &'static str) -> Port {
    let native = || Box::new(std::sync::Arc::new(|| 0u32) as Opened) as Value;
    Port::of::<Opened>(name).empty(mr_core::Empty { native, code: &[], offers: &[] }).category(Category::new("Opened", "A planted function.").carrying(&[LOOK]))
}

/// The first word of its input `x`: its state, which its open functions give.
#[derive(Default)]
struct Storing(u32);
impl DynNode for Storing {
    fn call(&mut self, f: usize, io: &mut Io) {
        let held = self.0;
        match f {
            0 => self.0 = first(io, 0),
            _ => io.put::<Opened>(0, std::sync::Arc::new(move || held)),
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.0]]
    }
    fn words_version(&self) -> u64 {
        self.0.into()
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0 = words[0][0];
    }
}

fn storing() -> Component {
    let store = FnDecl { writes: vec![Write::State], ..once("store", &[0]) };
    let give = FnDecl {
        reads: vec![Read::State],
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: vec![apis().0],
        ..FnDecl::new("give", Domain::Open)
    };
    let new = mr_core::node_maker(|_| Box::<Storing>::default());
    Component { inputs: vec![words("x")], outputs: vec![opened("out")], functions: vec![store, give], ..Component::new("A planted part.", new) }
}

/// Its input `x`, plus what the open functions `glow` give.
struct Asking;
impl DynNode for Asking {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glow = io.input::<Opened>(1)();
        io.put(0, Words(vec![first(io, 0) + glow]));
    }
}

/// How many times `counts_stored` took a value in.
static STORED: AtomicU64 = AtomicU64::new(0);

/// How many steps its input `c` gave so far: its state, which its open functions give; each time it
/// takes them in is counted.
fn counting_stored() -> Component {
    struct Counted(u32);
    impl DynNode for Counted {
        fn call(&mut self, f: usize, io: &mut Io) {
            let held = self.0;
            match f {
                0 => {
                    STORED.fetch_add(1, Ordering::SeqCst);
                    self.0 += io.input::<Steps>(0).0.len() as u32;
                }
                _ => io.put::<Opened>(0, std::sync::Arc::new(move || held)),
            }
        }
    }
    let mut c = storing();
    c.functions[0].reads.push(Read::State);
    Component { inputs: vec![steps("c")], new: mr_core::node_maker(|_| Box::new(Counted(0))), ..c }
}

/// The open functions it reads, given on in another form: 1 more. With an input `last` where
/// `late`, the larger of what they give and that: what it gave the run before, in a ring.
fn adapting(late: bool) -> Component {
    struct Adapting(bool);
    impl DynNode for Adapting {
        fn call(&mut self, _: usize, io: &mut Io) {
            let of = io.input::<Opened>(0).clone();
            match self.0 {
                false => io.put::<Opened>(0, std::sync::Arc::new(move || of() + 1)),
                true => io.put(0, Words(vec![of().max(first(io, 1))])),
            }
        }
    }
    let calls = Read::Input { input: 0, how: Access::Calls };
    let give = Write::Output { port: 0, how: Out::Callable };
    let mut c = Component::new("A planted part.", mr_core::node_maker(move |_| Box::new(Adapting(late))));
    c.inputs = vec![opened("of")];
    if late {
        let mut run = once("ring", &[1]);
        run.reads.push(calls);
        c.inputs.push(words("last"));
        (c.outputs, c.functions) = (vec![words("out")], vec![run]);
    } else {
        c.outputs = vec![opened("out")];
        c.functions = vec![FnDecl { reads: vec![calls], writes: vec![give], apis: vec![apis().0], ..FnDecl::new("adapt", Domain::Open) }];
    }
    c
}

/// [`Asking`], `glow` read asynchronously where `later`.
fn asking(later: bool) -> Component {
    let glow = if later { opened("glow").asynchronous() } else { opened("glow") };
    let mut run = once("ask", &[0]);
    run.reads.push(Read::Input { input: 1, how: Access::Calls });
    let new = mr_core::node_maker(|_| Box::new(Asking));
    Component { inputs: vec![words("x"), glow], outputs: vec![words("out")], functions: vec![run], ..Component::new("A planted part.", new) }
}

/// `new` of the inputs `inputs`, the features of the first carried.
fn handing(inputs: &[&'static str], new: fn() -> Box<dyn DynNode>) -> Component {
    let reads: Vec<usize> = (0..inputs.len()).collect();
    let inputs = inputs.iter().map(|n| words(n)).collect();
    Component { inputs, outputs: vec![words("out").carries("x")], functions: vec![once("hand", &reads)], ..Component::new("A planted part.", mr_core::node_maker(move |_| new())) }
}

/// `c`, its inputs taking asynchronous edges.
fn later(mut c: Component) -> Component {
    c.inputs = c.inputs.into_iter().map(Port::asynchronous).collect();
    c
}

/// How many steps its input `c` gave so far: its state, which it declares; given as words where
/// it reads some beside, else as a number.
struct Adding {
    sum: u32,
    beside: bool,
}
impl DynNode for Adding {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.sum += io.input::<Steps>(0).0.len() as u32;
        match self.beside {
            false => io.put(0, Count(self.sum)),
            true => io.put(0, Words(vec![self.sum])),
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.sum]]
    }
}

/// The number `z` and the first word of `x`: two values given by one node, so of one part.
struct Pairing;
impl DynNode for Pairing {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Words(vec![io.input::<Count>(1).0, first(io, 0)]));
    }
}

fn pairing() -> Component {
    let inputs = vec![words("x"), count("z")];
    let new = mr_core::node_maker(|_| Box::new(Pairing));
    Component { inputs, outputs: vec![words("out").carries("x")], functions: vec![once("pair", &[0, 1])], ..Component::new("A planted part.", new) }
}

/// [`Adding`], reading words `x` too where `beside`.
fn adding(beside: bool) -> Component {
    let mut run = once("add", if beside { &[0, 1] } else { &[0] });
    run.reads.push(Read::State);
    run.writes.push(Write::State);
    let (inputs, output) = match beside {
        true => (vec![steps("c"), words("x")], words("out").carries("x")),
        false => (vec![steps("c")], count("out")),
    };
    Component { inputs, outputs: vec![output], functions: vec![run], ..Component::new("A planted part.", mr_core::node_maker(move |_| Box::new(Adding { sum: 0, beside }))) }
}

/// How many times `keeps` took its steps in.
static KEPT: AtomicU64 = AtomicU64::new(0);

/// How many steps its input `c` gave so far, as words: its state, which it declares; each time it
/// takes them in is counted.
fn keeping() -> Component {
    struct Keeping(u32);
    impl DynNode for Keeping {
        fn call(&mut self, _: usize, io: &mut Io) {
            KEPT.fetch_add(1, Ordering::SeqCst);
            self.0 += io.input::<Steps>(0).0.len() as u32;
            io.put(0, Words(vec![self.0]));
        }
        fn words(&self) -> Vec<Vec<u32>> {
            vec![vec![self.0]]
        }
    }
    let mut run = once("keep", &[0]);
    run.reads.push(Read::State);
    run.writes.push(Write::State);
    Component { inputs: vec![steps("c")], outputs: vec![words("out")], functions: vec![run], ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(Keeping(0)))) }
}

/// Per number `tag` of a planted tally, its calls so far.
static CALLS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// Hands on what it reads, each call counted under its knob `tag`; it reads across parts or not.
fn tallying(later: bool) -> Component {
    struct Tallying(usize);
    impl DynNode for Tallying {
        fn call(&mut self, _: usize, io: &mut Io) {
            CALLS[self.0].fetch_add(1, Ordering::SeqCst);
            io.put(0, Words(io.input::<Words>(0).0.clone()));
        }
    }
    let x = if later { words("x").asynchronous() } else { words("x") };
    let knobs = vec![mr_core::KnobDecl { name: "tag", doc: "which count", ..mr_core::KnobDecl::NONE }];
    let new = mr_core::node_maker(|k| Box::new(Tallying(k.get("tag") as usize)));
    Component { inputs: vec![x], outputs: vec![words("out").carries("x")], knobs, functions: vec![once("tally", &[0])], ..Component::new("A planted part.", new) }
}

/// A planted view of one Rust type whatever features it requests, no form of it saying which.
struct Glance(u32);

fn glance(_: u32) -> Port {
    let upload = |v: &Value| vec![v.downcast_ref::<Glance>().expect("a glance").0];
    let download = |w: &[u32], _: Option<Value>, _: u32| -> Value { Box::new(Glance(w[0])) };
    let parts = Parts { parts: planted::sight::SIGHT_PARTS, variant: mr_core::variant(glance), stated: &["shine", "gleam", "glint"], members: false, input_knobs: &[] };
    Port::of::<Glance>("view").stored(Stored::new(1, upload, download)).parts(parts)
}

/// A planted value of one Rust type whatever it holds, `held` saying it: words, and the part
/// `more` given on demand.
struct Bag {
    held: u32,
    words: Vec<u32>,
}

fn bag_holding(held: u32) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Bag>().expect("a bag").words.clone();
    let download = |w: &[u32], _: Option<Value>, held: u32| -> Value { Box::new(Bag { held, words: w.to_vec() }) };
    let parts = &[TypePart { name: "more", doc: "planted", needs: &[] }];
    let parts = Parts { parts, variant: mr_core::variant(bag_holding), stated: &[], members: false, input_knobs: &[] };
    Port::of::<Bag>("bag").stored(Stored { held, ..Stored::new(1, upload, download) }).parts(parts)
}

fn bag(name: &'static str) -> Port {
    Port { name, ..bag_holding(0) }
}

/// Gives a bag of one word, holding what is asked of it.
struct Bagging(bool);
impl DynNode for Bagging {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Bag { held: u32::from(self.0), words: vec![1] });
    }
}

fn bagging() -> Component {
    let new = mr_core::node_maker(|k| Box::new(Bagging(k.output_holds(0, "more"))));
    Component { outputs: vec![bag("out").gives("more")], functions: vec![once("bag", &[])], ..Component::new("A planted part.", new) }
}

/// What its bag holds, how many words, and whether it was made with `shine`, which it reads the
/// part `more` with: a feature bringing no input.
struct Peeking(bool);
impl DynNode for Peeking {
    fn call(&mut self, _: usize, io: &mut Io) {
        let bag = io.input::<Bag>(0);
        let seen = vec![bag.held, bag.words.len() as u32, u32::from(self.0)];
        io.put(0, Words(seen));
    }
}

fn peeking() -> Component {
    let f = FEATURES[0];
    let new = mr_core::node_maker(move |k| Box::new(Peeking(k.with(f.name))));
    let inputs = vec![bag("x").reads_with("more", f), Port { name: "view", ..glance(0) }.reads(f.name)];
    Component { inputs, outputs: vec![words("out")], functions: vec![once("peek", &[0])], ..Component::new("A planted part.", new) }
}

const FRAME: [u32; 2] = [4, 3];

/// Over the frame 1 where made with `shine`, else 0, by a feature bringing no input.
fn flagging() -> Component {
    const CODE: &str = "$with shine\nmr_parts::planted::asked::{Asked::<1>::asked}\n$else\nmr_parts::planted::asked::{Asked::<0>::asked}\n$end\n";
    let f = FEATURES[0];
    let new = mr_core::node_maker(move |k| Box::new(planted::asked::Asker(u32::from(k.with(f.name)))));
    let inputs = vec![planted::list("size", apis()), bag("x").reads_with("more", f), Port { name: "view", ..glance(0) }.reads(f.name)];
    let run = FnDecl { apis: vec![apis().0], ..planted::over_frame("asked", &[], apis()) };
    let (outputs, code) = (vec![planted::list("out", apis())], vec![(apis().0, CODE)]);
    Component { inputs, outputs, functions: vec![run], code, ..Component::new("A planted part.", new) }
}

/// Over the frame its input `x` plus 5.
fn five_more() -> Component {
    let inputs = ["size", "unread", "x"].map(|n| planted::list(n, apis())).to_vec();
    let run = FnDecl { apis: vec![apis().0], ..planted::over_frame("plain", &[2], apis()) };
    let (outputs, code) = (vec![planted::list("out", apis())], vec![(apis().0, planted::asked::PLAIN)]);
    let new = mr_core::node_maker(|_| Box::new(planted::asked::Plain));
    Component { inputs, outputs, functions: vec![run], code, ..Component::new("A planted part.", new) }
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
        ("size", mr_core::component_maker(|| planted::size(&FRAME, apis()))),
        ("bagging", mr_core::component_maker(bagging)),
        ("peeks", mr_core::component_maker(peeking)),
        ("flags", mr_core::component_maker(flagging)),
        ("five_more", mr_core::component_maker(five_more)),
        ("counting", mr_core::component_maker(counting)),
        ("tallies", mr_core::component_maker(|| tallying(false))),
        ("tallies_later", mr_core::component_maker(|| tallying(true))),
        ("shines_later", mr_core::component_maker(shines_later)),
        ("stepping", mr_core::component_maker(stepping)),
        ("steps_later", mr_core::component_maker(steps_later)),
        ("striding", mr_core::component_maker(striding)),
        ("relays", mr_core::component_maker(|| relaying(true, false))),
        ("relays_on", mr_core::component_maker(|| Component { outputs: vec![steps("out").carries("x")], ..relaying(true, false) })),
        ("relays_more", mr_core::component_maker(|| relaying(true, true))),
        ("relays_shown", mr_core::component_maker(|| relaying(false, true))),
        ("sums", mr_core::component_maker(summing)),
        ("keeps", mr_core::component_maker(keeping)),
        ("counts", mr_core::component_maker(counts)),
        ("passes", mr_core::component_maker(passing)),
        ("relays_glowing", mr_core::component_maker(relaying_glowing)),
        ("looks", mr_core::component_maker(looking)),
        ("hands", mr_core::component_maker(|| handing(&["x"], || Box::new(Handing)))),
        ("trails", mr_core::component_maker(|| handing(&["x", "last"], || Box::new(Trailing)))),
        ("trails_later", mr_core::component_maker(|| later(handing(&["x", "last"], || Box::new(Trailing))))),
        ("adds_later", mr_core::component_maker(|| later(adding(true)))),
        ("adds_by", mr_core::component_maker(|| Component {
            knobs: vec![mr_core::KnobDecl { name: "by", default: Some(0.0), doc: "read by nothing", ..mr_core::KnobDecl::NONE }],
            ..later(adding(true))
        })),
        ("refuses", mr_core::component_maker(|| handing(&["x"], || Box::new(Refusing)))),
        ("pairs", mr_core::component_maker(pairing)),
        ("adds", mr_core::component_maker(|| adding(false))),
        ("adds_beside", mr_core::component_maker(|| adding(true))),
        ("stores", mr_core::component_maker(storing)),
        ("counts_stored", mr_core::component_maker(counting_stored)),
        ("adapts", mr_core::component_maker(|| adapting(false))),
        ("rings", mr_core::component_maker(|| adapting(true))),
        ("asks_beside", mr_core::component_maker(|| asking(false))),
        ("asks_later", mr_core::component_maker(|| asking(true))),
        ("hands_later", mr_core::component_maker(|| Component { inputs: vec![words("x").asynchronous()], ..handing(&["x"], || Box::new(Handing)) })),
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
fn planted_structure(features: usize, on: &[bool], set: &[&str]) -> BuiltStructure {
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

/// What the structure of combination `on` compiled alone gives.
fn alone(lib: &Library, on: &[bool]) -> u32 {
    value(&mut compiled(&planted_structure(3, on, &[]), lib).unwrap())
}

#[test]
fn three_features_compile_one_plus_three_programs_and_switch_at_once() {
    let lib = planted_library();
    let set = ["shine", "gleam", "glint"];
    let mut p = compiled(&planted_structure(3, &[true, false, false], &set), &lib).unwrap();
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

/// `g` compiled, every combination a switch away ready.
fn all_ready(g: &BuiltStructure, lib: &Library, options: Options) -> Program {
    let mut p = Program::compile_with(g, lib, options).unwrap_or_else(|e| panic!("{e:?}"));
    p.finish_preparing().unwrap();
    p
}

/// An input node only a combination two switches away reads is one of the set's all the same: its
/// value set before is kept, and given once both features are on.
#[test]
fn an_input_of_any_combination_is_set_before_it_is_switched_to() {
    let lib = planted_library();
    // `k` lights `inner` with `gleam`, which lights `shines` with `shine`.
    let mut g = planted_structure(2, &[false, false], &["shine", "gleam"]);
    g.inputs.push(mr_testing::input_node("k", "Words", &[]));
    g.nodes.push(mr_testing::node_of("inner", "gleams"));
    mr_testing::edge_mut(&mut g, "ten.out", "shines.glow").from = mr_testing::end("inner.out");
    g.edges.extend([("ten.out", "inner.x"), ("k", "inner.glow"), ("v", "inner.view")].map(|(a, b)| mr_testing::link(a, b)));
    let mut p = all_ready(&g, &lib, options());
    assert_eq!(value(&mut p), 1);
    p.set_input("k", &mr_core::InputElement::of("Words", &[]), vec![5]).unwrap();
    for (feature, want) in [("shine", 11), ("gleam", 116)] {
        p.set_knob("v", feature, 1.0).unwrap();
        p.finish_preparing().unwrap();
        assert_eq!(value(&mut p), want, "{feature} on");
    }
    assert!(p.set_input("nothing", &mr_core::InputElement::of("Words", &[]), vec![5]).is_err());
}

/// The library with one more native API, reaching two devices of its own, `first` and `second`, and
/// a constant in it.
fn on_other_devices() -> Library {
    struct Calls;
    impl mr_core::Backend for Calls {
        fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
            node.call(f, io);
        }
    }
    let api = mr_core::ApiDecl {
        facts: mr_core::ApiFacts { native: true, shader: false, allocates: true, fuses: false, ties: &[], repeats: &[], band: u32::MAX },
        reaches: || ["first", "second"].map(|device| mr_core::Reach { device, host: false }).into(),
        open: mr_core::opener(|_| Ok(Box::new(Calls))),
        cache: mr_core::Cache::None("a test's"),
        forms: &[],
        combines: &[],
    };
    let mut lib = planted_library();
    lib.apis_mut().push(("beside", api));
    let there = || {
        let mut c = constant(10);
        c.functions[0].apis = vec!["beside"];
        c
    };
    lib.components_mut().push(("ten_beside", mr_core::component_maker(there)));
    lib
}

/// Whatever devices the nodes a feature brings run on, a combination compiled before another was
/// switched to is switched to from it: the programs of a set run on the same devices.
#[test]
fn a_combination_kept_from_before_another_device_was_opened_is_switched_to() {
    let lib = on_other_devices();
    let mut g = planted_structure(2, &[false, false], &["shine", "gleam"]);
    for (node, device) in [("ten", "first"), ("hundred", "second")] {
        g.topology.units.push(mr_core::UnitSpec::on(device, &[device]));
        let n = mr_testing::node_mut(&mut g, node);
        (n.component, n.unit) = ("ten_beside".into(), Some(device.into()));
    }
    let mut p = all_ready(&g, &lib, options());
    for (feature, on, want) in [("shine", 1.0, 11), ("gleam", 1.0, 21), ("shine", 0.0, 11), ("gleam", 0.0, 1)] {
        p.set_knob("v", feature, on).unwrap_or_else(|e| panic!("{feature} {on}: {e}"));
        assert_eq!(p.switching().unwrap().waiting, None);
        assert_eq!(value(&mut p), want, "{feature} {on}");
        p.finish_preparing().unwrap();
    }
}

/// A switch computes the outputs asked for as it is made, whatever was asked for as the
/// combination was first compiled: fewer than then, and more.
#[test]
fn a_switch_computes_the_outputs_asked_for_now() {
    let lib = planted_library();
    let mut g = planted_structure(2, &[false, false], &["shine", "gleam"]);
    mr_testing::show(&mut g, "bare", "one.out");
    let mut p = all_ready(&g, &lib, Options { narrow_after: 0, ..options() });
    let mut lit = 0.0;
    for asked in [Some(&["out"][..]), None] {
        p.want_outputs(asked).unwrap();
        p.next_values().unwrap();
        let computes = asked.map(|a| a.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(p.asking().computes, computes, "as asked");
        p.finish_preparing().unwrap();
        lit = 1.0 - lit;
        p.set_knob("v", "shine", lit).unwrap();
        assert_eq!((p.switching().unwrap().waiting, p.asking().computes), (None, computes), "switched, {asked:?} asked");
        assert_eq!(p.next_values().unwrap().len(), asked.map_or(2, <[_]>::len));
        // A knob of a node compiles the neighbours again, for the same outputs.
        p.finish_preparing().unwrap();
    }
}

/// A switch waiting for its combination is made as an edge is observed, not lost: the program that
/// observes is of the combination headed for.
#[test]
fn an_edge_observed_while_a_switch_waits_keeps_the_switch() {
    type Held = std::sync::Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>;
    let held = Held::default();
    let mut lib = planted_library();
    let makes = held.clone();
    let waits = move || {
        let (mut c, held) = (glowing(FEATURES[2]), makes.clone());
        let new = c.new.clone();
        // Where a combination is prepared beside the program, and nowhere else.
        c.new = mr_core::node_maker(move |k| {
            if std::thread::current().name() == Some("a switch prepared") {
                drop(held.1.wait_while(held.0.lock().unwrap(), |held| *held).unwrap());
            }
            new(k)
        });
        c
    };
    lib.components_mut().iter_mut().find(|c| c.0 == "glints").unwrap().1 = mr_core::component_maker(waits);
    let set = |on: bool| {
        *held.0.lock().unwrap() = on;
        held.1.notify_all();
    };
    let mut p = compiled(&planted_structure(3, &[true, false, false], &["shine", "gleam", "glint"]), &lib).unwrap();
    p.finish_preparing().unwrap();
    set(true);
    p.set_knob("v", "shine", 0.0).unwrap();
    p.set_knob("v", "glint", 1.0).unwrap();
    let target = vec![false, false, true];
    let waiting = p.switching().unwrap().waiting;
    let observed = p.observe(0, Some("seen"));
    let present = p.switching().unwrap().present;
    set(false);
    assert_eq!((waiting, observed), (Some(target.clone()), Ok(())));
    assert_eq!(present, target);
    p.finish_preparing().unwrap();
    assert_eq!(p.switching().unwrap().present, target);
    assert_eq!(value(&mut p), alone(&lib, &target));
}

/// What is made, however far back, of something a switch makes otherwise starts over: a history
/// past a node handing on begins anew, over its own late edge and over one from what the switch
/// changes itself.
#[test]
fn a_switch_resets_what_is_made_otherwise() {
    let lib = planted_library();
    for (last, off, on) in [("trails", [1, 2, 3], [11, 22]), ("shines", [1, 2, 2], [11, 22])] {
        let mut g = planted_structure(1, &[false], &["shine"]);
        g.nodes.extend([mr_testing::node_of("hands", "hands"), mr_testing::node_of("trails", "trails")]);
        let mut late = mr_testing::link(&format!("{last}.out"), "trails.last");
        late.late = true;
        g.edges.extend([mr_testing::link("shines.out", "hands.x"), mr_testing::link("hands.out", "trails.x"), late]);
        g.outputs[0].1 = mr_testing::end("trails.out");
        let mut p = compiled(&g, &lib).unwrap();
        for (shine, want) in [(0.0, &off[..]), (1.0, &on), (0.0, &off)] {
            p.finish_preparing().unwrap();
            p.set_knob("v", "shine", shine).unwrap();
            assert_eq!(p.switching().unwrap().waiting, None);
            let got: Vec<u32> = want.iter().map(|_| value(&mut p)).collect();
            assert_eq!(got, want, "`last` from {last}, shine {shine}");
        }
    }
}

/// [`planted_structure`] of `shine`, off, with `nodes` (id, component) and `edges` (from, to, how:
/// `~` asynchronous, `<` late, else neither) behind it, showing `out`.
fn behind_shine(nodes: &[(&str, &str)], edges: &[(&str, &str, char)], out: &str) -> BuiltStructure {
    let mut g = planted_structure(1, &[false], &["shine"]);
    g.nodes.extend(nodes.iter().map(|(id, c)| mr_testing::node_of(id, c)));
    g.edges.extend(edges.iter().map(|&(from, to, how)| {
        let mut e = mr_testing::link(from, to);
        (e.late, e.asynchronous) = (how == '<', how == '~');
        if e.asynchronous {
            e.knobs.push(("waiting".into(), 3.0));
        }
        e
    }));
    g.outputs[0].1 = mr_testing::end(out);
    g
}

/// `g` compiled, its sections kept apart and run in turns, every combination a switch away ready.
fn in_turns(g: &BuiltStructure, lib: &Library) -> Program {
    all_ready(g, lib, Options { deterministic: true, merge: Merge::Off, ..options() })
}

/// The first word of the first output of a run; 0 where none came.
fn first_word(p: &mut Program) -> u32 {
    p.next_values().unwrap()[0].words.first().copied().unwrap_or(0)
}

/// The outputs of 12 runs after `shine` is switched to `on`, runs giving what the one before
/// gave left out.
fn switched_to(p: &mut Program, on: f64) -> Vec<u32> {
    p.finish_preparing().unwrap();
    p.set_knob("v", "shine", on).unwrap();
    assert_eq!(p.switching().unwrap().waiting, None);
    let mut given: Vec<u32> = (0..12).map(|_| first_word(p)).collect();
    given.dedup();
    given
}

/// A switch looks the same however the program is cut into sections: a history in a later one, past
/// any number of them, starts over with the first value made otherwise, and what was made before
/// and waited goes to the history before.
#[test]
fn a_switch_resets_a_history_in_a_later_section() {
    let lib = planted_library();
    for (first, second) in [(' ', ' '), ('~', ' '), (' ', '~'), ('~', '~')] {
        let edges = [("shines.out", "hands.x", first), ("hands.out", "trails.x", second), ("trails.out", "trails.last", '<')];
        let g = behind_shine(&[("hands", "hands_later"), ("trails", "trails_later")], &edges, "trails.out");
        let mut p = in_turns(&g, &lib);
        let cut = format!("cut {first:?} {second:?}");
        let mut last = switched_to(&mut p, 0.0).pop().unwrap();
        for (on, each) in [(1.0, 11), (0.0, 1), (1.0, 11)] {
            let was = if each == 11 { 1 } else { 11 };
            let got = switched_to(&mut p, on);
            let new = got.iter().enumerate().position(|(k, &v)| v == each && got.get(k + 1) == Some(&(2 * each))).unwrap_or_else(|| panic!("{cut}: never started over: {got:?}"));
            assert!(new <= 8, "{cut}: {got:?}");
            let mut before = got[..new].iter().copied().filter(|&v| v != last).zip(1..);
            assert!(before.all(|(v, k)| v == last + k * was), "{cut}: from {last}: {got:?}");
            assert!(got[new..].iter().copied().eq((1..).map(|k| k * each).take(got.len() - new)), "{cut}: {got:?}");
            if (first, second) == (' ', ' ') {
                assert_eq!(new, 0, "{cut}: {got:?}");
            }
            last = *got.last().unwrap();
        }
    }
}

/// Where the switch makes a node of the later section otherwise too, the history there starts over
/// with it, and is given nothing made before: neither what waited on the edge nor what the section
/// before still finishes.
#[test]
fn a_history_started_over_takes_nothing_that_waited() {
    let lib = planted_library();
    let g = behind_shine(
        &[("again", "shines_later"), ("more", "ten"), ("trails", "trails")],
        &[("shines.out", "again.x", '~'), ("more.out", "again.glow", ' '), ("v", "again.view", ' '), ("again.out", "trails.x", ' '), ("trails.out", "trails.last", '<')],
        "trails.out",
    );
    let mut p = in_turns(&g, &lib);
    for _ in 0..2 {
        switched_to(&mut p, 0.0);
        let on = switched_to(&mut p, 1.0);
        let new = on.windows(2).position(|w| w == [21, 42]).unwrap_or_else(|| panic!("never started over: {on:?}"));
        assert!(on[..new].iter().zip(1..).all(|(&v, k)| v == 10 * k), "something that waited was taken: {on:?}");
        assert!(on[new..].iter().zip(1..).all(|(&v, k)| v == 21 * k), "{on:?}");
    }
}

/// A history whose output is not asked for as the switch is made, its section running nothing then,
/// starts over all the same once it is asked for again: with the first value made otherwise, what
/// waited since before going to the history before it (a value an edge), or, where its own section
/// was switched too, to none. A switch made and unmade meanwhile starts it over, and with none made it goes on.
#[test]
fn a_switch_resets_a_history_not_asked_for_meanwhile() {
    let lib = planted_library();
    let trails = [("trails.out", "trails.last", '<'), ("shines.out", "beside.x", '~')];
    let one = (vec![], vec![("shines.out", "trails.x", '~')]);
    let two = (vec![("hands", "hands_later")], vec![("shines.out", "hands.x", '~'), ("hands.out", "trails.x", '~')]);
    let own = (
        vec![("again", "shines_later"), ("more", "ten")],
        vec![("shines.out", "again.x", '~'), ("more.out", "again.glow", ' '), ("v", "again.view", ' '), ("again.out", "trails.x", ' ')],
    );
    for (name, (nodes, edges), waits, lit) in [("one section on", one, 1, 11), ("two sections on", two, 2, 11), ("switched itself", own, 0, 21)] {
        let nodes = [nodes, vec![("trails", "trails_later"), ("beside", "hands_later")]].concat();
        let mut g = behind_shine(&nodes, &[&edges[..], &trails[..]].concat(), "trails.out");
        g.outputs.push(("beside".into(), mr_testing::end("beside.out")));
        let history = g.outputs[0].0.clone();
        for (first, switches) in [(true, &[][..]), (true, &[1.0]), (true, &[1.0, 0.0]), (false, &[]), (false, &[1.0]), (false, &[1.0, 0.0])] {
            let mut g = g.clone();
            if !first {
                g.outputs.reverse();
            }
            let case = format!("{name}, {} output, {switches:?}", if first { "first" } else { "second" });
            let mut p = all_ready(&g, &lib, Options { deterministic: true, merge: Merge::Off, narrow_after: 0, ..options() });
            let run = |p: &mut Program, of: &str| p.next_values().unwrap().iter().find(|o| o.name == of).unwrap().words.first().copied().unwrap_or(0);
            let last = (0..13).map(|_| run(&mut p, &history)).last().unwrap();
            assert!(last >= 3, "{case}: {last}");
            p.want_outputs(Some(&["beside"])).unwrap();
            (0..6).for_each(|_| _ = run(&mut p, "beside"));
            for &on in switches {
                p.finish_preparing().unwrap();
                p.set_knob("v", "shine", on).unwrap();
                assert_eq!(p.switching().unwrap().waiting, None, "{case}");
                let seen = (0..6).map(|_| run(&mut p, "beside")).last().unwrap();
                assert_eq!(seen, if on == 1.0 { 11 } else { 1 }, "{case}: what is asked for follows the switch");
            }
            p.want_outputs(None).unwrap();
            let mut got: Vec<u32> = (0..16).map(|_| run(&mut p, &history)).collect();
            got.dedup();
            assert!(got.len() >= 8, "{case}: from {last}: {got:?}");
            let goes_on = |of: &[u32], from: u32, each: u32| of.iter().zip(1..).all(|(&v, k)| v == from + k * each);
            let Some(&on) = switches.last() else {
                assert!(goes_on(&got, last, 1), "{case}: from {last}: {got:?}");
                continue;
            };
            let each = if on == 1.0 { lit } else { 1 };
            let new = (0..=got.len() - 8).find(|&n| goes_on(&got[n..], 0, each) && got[..n].iter().all(|v| (last..=last + waits).contains(v)));
            assert!(new.is_some(), "{case}: from {last}: {got:?}");
        }
    }
}

/// What a switch makes otherwise reaching a history by two ways of other lengths, or a cycle of
/// sections from inside it or from outside, leaves nothing made before in it, and it goes on.
#[test]
fn a_switch_leaves_nothing_of_before_past_two_ways_or_a_cycle() {
    let lib = planted_library();
    let ways = behind_shine(
        &[("hands", "hands_later"), ("joins", "trails_later"), ("trails", "trails_later")],
        &[("shines.out", "hands.x", '~'), ("shines.out", "joins.x", '~'), ("hands.out", "joins.last", '~'), ("joins.out", "trails.x", '~'), ("trails.out", "trails.last", '<')],
        "trails.out",
    );
    let inside = behind_shine(
        &[("joins", "trails_later"), ("hands", "hands_later")],
        &[("shines.out", "joins.x", ' '), ("hands.out", "joins.last", '~'), ("joins.out", "hands.x", '~')],
        "joins.out",
    );
    let outside = behind_shine(
        &[("joins", "trails_later"), ("hands", "hands_later"), ("shows", "hands_later")],
        &[("shines.out", "joins.x", '~'), ("hands.out", "joins.last", '~'), ("joins.out", "hands.x", '~'), ("hands.out", "shows.x", '~')],
        "shows.out",
    );
    for (name, g) in [("two ways", ways), ("a cycle, inside", inside), ("a cycle, outside", outside)] {
        let mut p = in_turns(&g, &lib);
        for _ in 0..2 {
            let off = switched_to(&mut p, 0.0);
            assert!(off.iter().any(|v| v % 11 != 0), "{name}: {off:?}");
            let on = switched_to(&mut p, 1.0);
            let clean = on.iter().rposition(|v| v % 11 != 0).map_or(0, |k| k + 1);
            assert!(on.len() >= clean + 3, "{name}: something of before is left, or it stands still: {on:?}");
        }
    }
}

/// State a section fills with changes is lost as it starts over: the input node filling it, behind
/// another section that hands them on, is named as the value arrives, and given whole fills it
/// again. State made of nothing the switch changed goes on, and nothing is named twice.
#[test]
fn an_input_behind_another_section_fills_what_a_switch_started_over_there() {
    let lib = planted_library();
    let mut g = behind_shine(
        &[("p", "relays_glowing"), ("adds", "adds_later"), ("q", "relays"), ("stays", "adds_later"), ("both", "trails")],
        &[
            ("k", "p.x", ' '), ("ten.out", "p.glow", ' '), ("v", "p.view", ' '), ("p.out", "adds.c", '~'), ("shines.out", "adds.x", '~'),
            ("k", "q.x", ' '), ("q.out", "stays.c", '~'), ("one.out", "stays.x", '~'), ("adds.out", "both.x", ' '), ("stays.out", "both.last", ' '),
        ],
        "adds.out",
    );
    g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
    g.outputs.push(("stays".into(), mr_testing::end("stays.out")));
    g.outputs.push(("both".into(), mr_testing::end("both.out")));
    let element = mr_core::InputElement::of("Steps", &[]);
    let mut p = in_turns(&g, &lib);
    let run = |p: &mut Program| {
        let out = p.next_values().unwrap();
        ["out", "stays"].map(|n| out.iter().find(|o| o.name == n).unwrap().words[0])
    };
    p.set_input("k", &element, vec![1; 3]).unwrap();
    let before = (0..6).map(|_| run(&mut p)).last().unwrap();
    assert_eq!(before, [3, 3]);
    assert_eq!(p.restarted(), Vec::<String>::new());
    p.set_knob("v", "shine", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().waiting, None);
    let (mut named, mut last) = (vec![], [0; 2]);
    for _ in 0..8 {
        last = run(&mut p);
        named.extend(p.restarted());
    }
    assert_eq!((named, last), (vec!["k".to_string()], [0, 3]));
    p.set_input("k", &element, vec![1; 3]).unwrap();
    let after = (0..6).map(|_| run(&mut p)).last().unwrap();
    assert_eq!(after[0], 3);
}

/// State begun again at the caller's word, by a knob or as such, names the input filling it over
/// asynchronous edges too, read as it is or through a node handing it on, wherever the state is:
/// in the caller's part, also where a producer reads what it gives, or in a producer. Given whole
/// it is full again.
#[test]
fn state_begun_again_names_the_input_filling_it_over_an_asynchronous_edge() {
    let lib = planted_library();
    let element = mr_core::InputElement::of("Steps", &[]);
    for through in [false, true] {
        for shown in ["stays.out", "both.out", "after.out"] {
            let mut edges = vec![("k", "q.x", ' '), (if through { "q.out" } else { "k" }, "stays.c", '~'), ("one.out", "stays.x", '~')];
            edges.push(("stays.out", "after.x", '~'));
            edges.extend([("stays.out", "both.x", ' '), ("after.out", "both.last", ' ')]);
            let mut g = behind_shine(&[("q", "relays"), ("stays", "adds_by"), ("after", "hands_later"), ("both", "trails")], &edges, shown);
            g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
            for by_knob in [true, false] {
                let at = format!("through a node: {through}, shown {shown}, by a knob: {by_knob}");
                let mut p = in_turns(&g, &lib);
                let last = |p: &mut Program| (0..8).map(|_| first_word(p)).last().unwrap();
                p.set_input("k", &element, vec![1; 3]).unwrap();
                let held = last(&mut p);
                assert!(held >= 3, "{at}: {held}");
                assert_eq!(p.restarted(), Vec::<String>::new(), "{at}");
                match by_knob {
                    true => p.set_knob("stays", "by", 1.0).unwrap(),
                    false => p.start_over("stays").unwrap_or_else(|e| panic!("{at}: {e}")),
                }
                assert_eq!(p.restarted(), ["k"], "{at}");
                p.set_input("k", &element, vec![1; 3]).unwrap();
                assert_eq!(last(&mut p), held, "{at}");
            }
        }
    }
}

/// So it does over a late edge, and one through a gate, read as it is or through a node handing it
/// on.
#[test]
fn state_begun_again_names_the_input_filling_it_over_a_late_edge() {
    let lib = planted_library();
    let element = mr_core::InputElement::of("Steps", &[]);
    for (through, late) in [(false, true), (true, true), (false, false), (true, false)] {
        let g = built(|s| {
            let stays = s.node("adds_by").named("stays");
            let k = s.input("Steps").named("k");
            let relays = s.node("relays").named("q");
            relays.read("x", k);
            let from = if through { relays.out("out") } else { k.into() };
            let e = stays.read("c", from);
            _ = if late { e.late() } else { e.gate(Gate::default().knob("latency", 0)) };
            stays.read("x", s.node("one").named("one").out("out"));
            s.output(stays.out("out")).named("out");
        });
        let at = format!("through a node: {through}, late: {late}");
        let mut p = compiled(&g, &lib).unwrap_or_else(|e| panic!("{at}: {e}"));
        p.set_input("k", &element, vec![1; 3]).unwrap();
        assert_eq!((0..4).map(|_| first_word(&mut p)).last(), Some(3), "{at}");
        assert_eq!(p.restarted(), Vec::<String>::new(), "{at}");
        p.set_knob("stays", "by", 1.0).unwrap();
        assert_eq!(p.restarted(), ["k"], "{at}");
        p.set_input("k", &element, vec![1; 3]).unwrap();
        assert_eq!((0..4).map(|_| first_word(&mut p)).last(), Some(3), "{at}");
    }
}

/// State begun again while changes still wait on the edge into its node (late, asynchronous, or a
/// gate's; from the input as it is, or through a node handing it on; the node in the caller's part or
/// in a producer) holds each change once: the input given whole after, it counts as many as a
/// program begun new does.
#[test]
fn state_begun_again_takes_no_change_that_waited_beside_the_input_given_whole() {
    let lib = planted_library();
    let element = mr_core::InputElement::of("Steps", &[]);
    let mut wrong = vec![];
    for (how, through, shown) in [
        ('<', false, "stays.out"), ('<', true, "stays.out"), ('~', false, "stays.out"), ('~', true, "stays.out"),
        ('<', false, "after.out"), ('<', true, "after.out"), ('~', false, "after.out"), ('~', true, "after.out"),
    ] {
        let edges = [("k", "q.x", ' '), (if through { "q.out" } else { "k" }, "stays.c", how), ("one.out", "stays.x", ' '), ("stays.out", "after.x", '~')];
        let mut g = behind_shine(&[("q", "relays"), ("stays", "adds_by"), ("after", "hands_later")], &edges, shown);
        g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
        for runs in 0..4 {
            let mut p = in_turns(&g, &lib);
            let set = |p: &mut Program, steps: usize| p.set_input("k", &element, vec![1; steps]).unwrap();
            let last = |p: &mut Program, runs: usize| (0..runs).map(|_| first_word(p)).last();
            set(&mut p, 3);
            assert_eq!(last(&mut p, 10), Some(3));
            set(&mut p, 2);
            last(&mut p, runs);
            p.set_knob("stays", "by", 1.0).unwrap();
            assert_eq!(p.restarted(), ["k"]);
            set(&mut p, 6);
            let got = last(&mut p, 10);
            if got != Some(6) {
                wrong.push(format!("edge {how}, through a node: {through}, {shown}, set {runs} runs after a change: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "not 6:\n{}", wrong.join("\n"));
}

/// A state that goes on beside the one begun again loses no change that waited for both: it takes
/// them, then what is given whole.
#[test]
fn state_going_on_beside_one_begun_again_takes_every_change_that_waited() {
    let lib = planted_library();
    let element = mr_core::InputElement::of("Steps", &[]);
    for (how, through) in [('<', false), ('<', true), ('~', false), ('~', true)] {
        let from = if through { "q.out" } else { "k" };
        let edges = [
            ("k", "q.x", ' '), (from, "stays.c", how), ("one.out", "stays.x", ' '), (from, "goes.c", how), ("one.out", "goes.x", ' '),
        ];
        let mut g = behind_shine(&[("q", "relays"), ("stays", "adds_by"), ("goes", "adds_by")], &edges, "goes.out");
        g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
        g.outputs.push(("stays".into(), mr_testing::end("stays.out")));
        for runs in 0..4 {
            let at = format!("edge {how}, through a node: {through}, set {runs} runs after a change");
            let mut p = in_turns(&g, &lib);
            let set = |p: &mut Program, steps: usize| p.set_input("k", &element, vec![1; steps]).unwrap();
            set(&mut p, 3);
            assert_eq!((0..10).map(|_| first_word(&mut p)).last(), Some(3), "{at}");
            set(&mut p, 2);
            (0..runs).for_each(|_| _ = first_word(&mut p));
            p.set_knob("stays", "by", 1.0).unwrap();
            assert_eq!(p.restarted(), ["k"], "{at}");
            set(&mut p, 6);
            // Not run between, the input holds what is given whole in place of the change.
            let want = if runs == 0 { 3 + 6 } else { 3 + 2 + 6 };
            assert_eq!((0..10).map(|_| first_word(&mut p)).last(), Some(want), "{at}");
        }
    }
}

/// A producer's node starts over by its name though the caller's part reads what it gives, a node
/// of that name standing there for what arrives.
#[test]
fn a_producers_node_starts_over_where_the_caller_reads_it() {
    let lib = planted_library();
    let edges = [("one.out", "sum.x", '~'), ("sum.out", "sum.last", '<'), ("sum.out", "shows.x", '~')];
    let g = behind_shine(&[("sum", "trails_later"), ("shows", "hands_later")], &edges, "shows.out");
    let mut p = in_turns(&g, &lib);
    let runs = |p: &mut Program| (0..6).map(|_| first_word(p)).collect::<Vec<_>>();
    let before = runs(&mut p);
    p.start_over("sum").unwrap();
    let after = runs(&mut p);
    assert!(after.contains(&1) && after.last() < before.last().map(|b| b + 6).as_ref(), "{before:?}, then {after:?}");
    assert!(p.start_over("v").unwrap_err().contains("the system's own"));
}

/// State made of nothing a switch makes otherwise goes on (what it was given once is not given
/// again); state reading that too starts over, the input filling it named to be given anew. An
/// edge observed, or no longer, makes nothing otherwise: both go on.
#[test]
fn a_switch_keeps_the_rest_and_observing_keeps_all() {
    let lib = planted_library();
    let mut g = planted_structure(1, &[false], &["shine"]);
    g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
    g.nodes.extend([mr_testing::node_of("adds", "adds"), mr_testing::node_of("beside", "adds_beside"), mr_testing::node_of("pairs", "pairs")]);
    g.edges.extend([("k", "adds.c"), ("k", "beside.c"), ("shines.out", "beside.x"), ("adds.out", "pairs.z"), ("beside.out", "pairs.x")].map(|(from, to)| mr_testing::link(from, to)));
    g.outputs[0].1 = mr_testing::end("pairs.out");
    let element = mr_core::InputElement::of("Steps", &[]);
    let given = |p: &mut Program, n: usize| {
        p.set_input("k", &element, vec![1; n]).unwrap();
        let out = p.next_values().unwrap();
        [0, 1].map(|k| out.iter().find(|o| o.name == "out").unwrap().words[k])
    };
    let mut p = compiled(&g, &lib).unwrap();
    assert_eq!([given(&mut p, 3), given(&mut p, 0)], [[3, 3]; 2]);
    let k = g.edges.iter().position(|e| e.to.to_string() == "shines.x").unwrap();
    for name in [Some("seen"), None] {
        p.observe(k, name).unwrap();
        assert_eq!((given(&mut p, 0), p.restarted()), ([3, 3], vec![]), "observed: {name:?}");
    }
    for shine in [1.0, 0.0] {
        p.finish_preparing().unwrap();
        p.set_knob("v", "shine", shine).unwrap();
        assert_eq!(p.switching().unwrap().waiting, None);
        assert_eq!(p.restarted(), ["k"], "shine {shine}");
        assert_eq!(given(&mut p, 0), [3, 0], "shine {shine}");
        assert_eq!(given(&mut p, 2)[1], 2, "shine {shine}");
        // As at first: three given, but to the one that kept them.
        p = compiled(&with_shine(&g, shine), &lib).unwrap();
        given(&mut p, 3);
    }
}

/// A state read only by a feature switched off costs nothing: `keeps`, which `shines` reads with
/// its feature alone, takes no steps in while it is off. Switched on again it starts over, the
/// input filling it named to be given what is held now, and gives what one never left out does.
#[test]
fn a_state_read_by_a_feature_switched_off_is_not_kept_up_and_returns_as_held_now() {
    let lib = planted_library();
    let structure = |set: &[&str]| {
        let mut g = planted_structure(1, &[true], set);
        g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
        g.nodes.retain(|n| n.id != "ten");
        g.nodes.push(mr_testing::node_of("keeps", "keeps"));
        mr_testing::edge_mut(&mut g, "ten.out", "shines.glow").from = mr_testing::end("keeps.out");
        g.edges.push(mr_testing::link("k", "keeps.c"));
        g
    };
    let element = mr_core::InputElement::of("Steps", &[]);
    let given = |p: &mut Program, n: usize| {
        p.set_input("k", &element, vec![1; n]).unwrap();
        value(p)
    };
    // Never left out: 3 steps, 2, none, 1.
    let mut never = compiled(&structure(&[]), &lib).unwrap();
    let whole = [3, 2, 0, 1].map(|n| given(&mut never, n));
    assert_eq!(whole, [4, 6, 6, 7]);
    let mut p = compiled(&structure(&["shine"]), &lib).unwrap();
    p.finish_preparing().unwrap();
    assert_eq!(given(&mut p, 3), whole[0]);
    p.set_knob("v", "shine", 0.0).unwrap();
    assert_eq!(p.switching().unwrap().waiting, None);
    let took = KEPT.load(Ordering::SeqCst);
    assert_eq!([given(&mut p, 2), given(&mut p, 0)], [1, 1]);
    assert_eq!(KEPT.load(Ordering::SeqCst), took, "`keeps` took steps in, nothing reading it");
    p.finish_preparing().unwrap();
    p.set_knob("v", "shine", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().waiting, None);
    // The caller gives what is held now, whole: the five steps so far; then one more.
    assert_eq!(p.restarted(), ["k"]);
    assert_eq!([given(&mut p, 5), given(&mut p, 1)], whole[2..]);
    assert_eq!(KEPT.load(Ordering::SeqCst), took + 2);
}

/// A store read only through nodes nobody reads takes nothing in, however the chain ends: at an
/// adapter of its open functions, at a second one behind it, or at a node reading its own value of
/// the run before. Read again it starts over, the input filling it named to be given what is held
/// now, and gives what one never left out does.
#[test]
fn a_store_behind_nodes_nobody_reads_is_not_kept_up() {
    let lib = planted_library();
    // `asks` reads the last of the chain with the feature `shine` alone.
    let structure = |chain: &str, set: &[&str]| {
        let mut g = built(|s| {
            let stores = s.node("counts_stored").named("stores");
            stores.read("c", s.input("Steps").named("k"));
            let mut last = stores;
            for (k, component) in chain.split(' ').enumerate() {
                let n = s.node(component).named(&format!("n{k}"));
                n.read("of", last.out("out"));
                if component == "rings" {
                    n.read("last", n.out("out")).late();
                }
                last = n;
            }
            let one = s.node("one").named("one").out("out");
            let mut glow = last.out("out");
            if !chain.ends_with("rings") {
                let asks = s.node("asks_beside").named("asks");
                asks.read("x", one.clone());
                asks.read("glow", glow);
                glow = asks.out("out");
            }
            let mut v = s.input("Vec<Sight<0>>").named("v").field("shine", 1);
            for f in set {
                v = v.field(&format!("switchable.{f}"), 1);
            }
            let shines = s.node("shines").named("shines");
            shines.read("x", one);
            shines.read("glow", glow);
            shines.read("view", v);
            s.output(shines.out("out")).named("out");
        });
        // Beside it, the same end read by nobody.
        let end = g.nodes.iter().find(|n| n.id == format!("n{}", chain.split(' ').count() - 1)).unwrap().clone();
        let more: Vec<_> = g.edges.iter().filter(|e| e.to.node == end.id).cloned().collect();
        g.nodes.push(mr_core::structure::NodeSpec { id: "unread".into(), ..end.clone() });
        for mut e in more {
            e.to.node = "unread".into();
            if e.from.node == end.id {
                e.from.node = "unread".into();
            }
            g.edges.push(e);
        }
        g
    };
    let element = mr_core::InputElement::of("Steps", &[]);
    let given = |p: &mut Program, n: usize| {
        p.set_input("k", &element, vec![1; n]).unwrap();
        value(p)
    };
    for chain in ["adapts", "adapts adapts", "rings", "adapts rings"] {
        let mut never = compiled(&structure(chain, &[]), &lib).unwrap();
        let whole = [3, 2, 0, 1].map(|n| given(&mut never, n));
        assert_eq!(whole.map(|w| w - whole[0]), [0, 2, 2, 3], "{chain}");
        let mut p = compiled(&structure(chain, &["shine"]), &lib).unwrap();
        p.finish_preparing().unwrap();
        assert_eq!(given(&mut p, 3), whole[0], "{chain}");
        p.set_knob("v", "shine", 0.0).unwrap();
        assert_eq!(p.switching().unwrap().waiting, None);
        let took = STORED.load(Ordering::SeqCst);
        assert_eq!([given(&mut p, 2), given(&mut p, 0)], [1, 1], "{chain}");
        assert_eq!(STORED.load(Ordering::SeqCst), took, "{chain}: the store took steps in, nobody reading what is made of it");
        p.finish_preparing().unwrap();
        p.set_knob("v", "shine", 1.0).unwrap();
        assert_eq!(p.switching().unwrap().waiting, None);
        assert_eq!(p.restarted(), ["k"], "{chain}");
        assert_eq!([given(&mut p, 5), given(&mut p, 1)], whole[2..], "{chain}");
        assert_eq!(STORED.load(Ordering::SeqCst), took + 2, "{chain}");
    }
}

/// A count stored, read through open functions by `beside`, itself read by `shines` with the
/// feature `shine` alone, which is off; and by `there`, asynchronously. `shines` is an output, or
/// (`apart`) read asynchronously too, so that no output is made where the store is.
fn stored_for_two(apart: bool) -> BuiltStructure {
    built(|s| {
        let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0);
        let one = s.node("one").named("one").out("out");
        let stores = s.node("stores").named("stores");
        stores.read("x", s.node("counting").named("counting").out("out"));
        let (beside, there) = (s.node("asks_beside").named("beside"), s.node("asks_later").named("there"));
        beside.read("x", one.clone());
        beside.read("glow", stores.out("out"));
        let shines = s.node("shines").named("shines");
        shines.read("x", one);
        shines.read("glow", beside.out("out"));
        shines.read("view", v);
        there.read("x", s.node("ten").named("ten").out("out"));
        there.read("glow", stores.out("out")).asynchronous();
        s.output(there.out("out")).named("there");
        let mut shown = shines.out("out");
        if apart {
            let later = s.node("hands_later").named("later");
            later.read("x", shown).asynchronous();
            shown = later.out("out");
        }
        s.output(shown).named("shown");
    })
}

/// What a worker started by this test serves: `frame` or `apart` ([`stored_for_two`]).
const CHILD: &str = "MR_SWITCHING_CHILD";

fn storing_program(what: &str) -> Result<Program, Vec<mr_core::Invalid>> {
    Program::compile_with(&stored_for_two(what == "apart"), &planted_library(), options())
}

/// Run as a worker when `CHILD` is set (otherwise does nothing).
#[test]
fn child() {
    let Ok(what) = std::env::var(CHILD) else { return };
    mr_core::worker::serve(move |_| storing_program(&what)).unwrap();
}

/// A state whose reader beside it is switched off, and which another section reads too at its own
/// pace, goes on being kept up: what is given there goes on rising with the count stored (in a run in which
/// nothing arrived, the empty value). On a
/// thread and in a worker process, the store in the frame's section and in one of its own.
#[test]
fn a_state_read_by_another_section_is_kept_up_while_its_reader_beside_is_off() {
    use mr_core::{Isolated, Renderer, Worker};
    for what in ["frame", "apart"] {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", mr_testing::test_name(module_path!(), "child").as_str(), "--nocapture", "--test-threads=1"])
            .env(CHILD, what)
            .stdout(std::process::Stdio::null());
        let renderers: [(&str, Box<dyn Isolated>); 2] = [
            ("a thread", Box::new(Renderer::start(what, move || storing_program(what)))),
            ("a worker", Box::new(Worker::start(what, command, ""))),
        ];
        for (on, r) in renderers {
            let (start, mut seen) = (Instant::now(), vec![0]);
            while seen.len() < 5 {
                assert!(start.elapsed() < Duration::from_secs(20), "{what}, {on}: {seen:?}");
                let shot = r.shoot(vec![], true).wait().unwrap_or_else(|f| panic!("{what}, {on}: {f}"));
                let outputs = shot.outputs.unwrap_or_else(|f| panic!("{what}, {on}: {f}"));
                let there = outputs.iter().find(|o| o.name == "there").unwrap().words.first().copied().unwrap_or(0);
                if there > *seen.last().unwrap() {
                    seen.push(there);
                }
            }
        }
    }
}

/// `g`, `shine` requested as `shine` says.
fn with_shine(g: &BuiltStructure, shine: f64) -> BuiltStructure {
    let mut g = g.clone();
    set_field(&mut g, "v", "shine", Some(shine));
    g
}

/// A feature bringing a node no input, its ports' Rust types the same with it and without, is
/// switched as any other, in code called apart and fused: each run gives what the combination
/// compiled alone gives.
#[test]
fn a_feature_bringing_no_input_is_switched() {
    let lib = planted_library();
    let g = |on: i32, set: bool| {
        built(|s| {
            let mut v = s.input("Glance").named("v").field("shine", on);
            if set {
                v = v.field("switchable.shine", 1);
            }
            let size = s.node("size").named("size");
            let bag = s.node("bagging").named("bag").out("out");
            let flags = s.node("flags").named("flags");
            flags.read("size", size.out("size"));
            flags.read("x", bag);
            flags.read("view", v);
            let more = s.node("five_more").named("more");
            more.read("size", size.out("size"));
            more.read("unread", size.out("size"));
            more.read("x", flags.out("out")).fuse();
            s.output(more.out("out")).named("out");
        })
    };
    let made = |g: &BuiltStructure, fuse| Program::compile_with(g, &lib, Options { fuse, ..options() }).unwrap_or_else(|e| panic!("{}", mr_core::compile::said(&e)));
    let all = |p: &mut Program| p.next_values().unwrap()[0].words.to_vec();
    for fuse in [false, true] {
        let mut p = made(&g(0, true), fuse);
        p.finish_preparing().unwrap();
        for on in [0, 1, 0] {
            p.set_knob("v", "shine", f64::from(on)).unwrap();
            assert_eq!(p.switching().unwrap().present, vec![on == 1]);
            let alone = all(&mut made(&g(on, false), fuse));
            assert_eq!(alone, vec![5 + on as u32; 12]);
            for _ in 0..2 {
                assert_eq!(all(&mut p), alone, "fused: {fuse}, shine: {on}");
            }
            p.finish_preparing().unwrap();
        }
    }
}

/// A value kept from before a switch that changed the parts it holds, its Rust type the same, is
/// none any more: its late reader is given the empty one, holding what its port says.
#[test]
fn a_value_holding_other_parts_is_not_kept_over_a_switch() {
    let lib = planted_library();
    let g = built(|s| {
        let v = s.input("Glance").named("v").field("shine", 0).field("switchable.shine", 1);
        let n = s.node("peeks").named("peeks");
        n.read("x", s.node("bagging").named("bag").out("out")).late();
        n.read("view", v);
        s.output(n.out("out")).named("out");
    });
    let mut p = compiled(&g, &lib).unwrap();
    p.finish_preparing().unwrap();
    let seen = |p: &mut Program| p.next_values().unwrap()[0].words.to_vec();
    assert_eq!([seen(&mut p), seen(&mut p)], [[0, 0, 0], [0, 1, 0]]);
    p.set_knob("v", "shine", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().present, vec![true]);
    assert_eq!([seen(&mut p), seen(&mut p)], [[1, 0, 1], [1, 1, 1]]);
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
    // Switched, the count goes on from where it was: the producer and its state taken over. A
    // run in which no count arrived reads the empty value, the glow alone.
    let (start, mut now) = (std::time::Instant::now(), value(&mut p));
    while now == 10 {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "no count arrived after the switch");
        std::thread::yield_now();
        now = value(&mut p);
    }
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

/// A program the caller's part of which gives its producers steps, and how many it gave.
struct Giving {
    p: Program,
    given: u32,
}

impl Giving {
    /// Of `g`, nothing merged, every combination a switch away ready.
    fn new(g: &BuiltStructure) -> Giving {
        let options = Options { merge: Merge::Off, narrow_after: 0, ..options() };
        let mut p = Program::compile_with(g, &planted_library(), options).unwrap_or_else(|e| panic!("{}", mr_core::compile::said(&e)));
        p.finish_preparing().unwrap();
        Giving { p, given: 0 }
    }

    /// The sums a run gives, its outputs the ones named.
    fn run(&mut self, outputs: &[&str]) -> Vec<u32> {
        let all = self.p.next_values().unwrap_or_else(|e| panic!("{} steps given: {e}", self.given));
        assert_eq!(all.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), outputs, "the outputs");
        self.given += STRIDES.get();
        all[0].words.to_vec()
    }

    /// Runs faster than a producer takes what they give, so some of it waits.
    fn ahead(&mut self, outputs: &[&str]) {
        (0..4).for_each(|_| drop(self.run(outputs)));
    }

    /// Runs ahead, then gives no more and runs until each step given arrived, none twice: as 1s
    /// all where `ones`, as 2s those after the first `twos` where given.
    fn all_arrive(&mut self, outputs: &[&str], ones: bool, twos: Option<u32>) -> Vec<u32> {
        self.ahead(outputs);
        STRIDES.set(0);
        let given = [ones.then_some(self.given), twos.map(|from| self.given - from)];
        let start = Instant::now();
        let mut more = 3;
        loop {
            let got = self.run(outputs);
            let of: Vec<(u32, u32)> = got.iter().zip(given).filter_map(|(got, given)| Some((*got, given?))).collect();
            assert!(of.iter().all(|(got, given)| got <= given), "{got:?} arrived of {given:?}");
            if of.iter().all(|(got, given)| got == given) {
                more -= 1;
                if more == 0 {
                    STRIDES.set(1);
                    return got;
                }
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{got:?} arrived, not all of {given:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Runs ahead, then gives no more and runs until as many steps as given from now on arrived
    /// past the `before` there were.
    fn arrive_since(&mut self, outputs: &[&str], before: u32) {
        let from = self.given;
        self.ahead(outputs);
        STRIDES.set(0);
        let (least, start) = (before + self.given - from, Instant::now());
        loop {
            let got = self.run(outputs)[0];
            assert!(got <= self.given, "{got} steps arrived of {}", self.given);
            if got >= least {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{got} steps arrived, not {least}");
            std::thread::sleep(Duration::from_millis(10));
        }
        STRIDES.set(1);
    }

    fn switch(&mut self, feature: &str, on: bool) {
        self.p.set_knob("v", feature, f64::from(u8::from(on))).unwrap();
        self.p.finish_preparing().unwrap();
        assert_eq!(self.p.switching().unwrap().waiting, None);
        assert_eq!(self.p.switching().unwrap().refused, vec![]);
    }
}

/// `sums` reading what `relay`, a producer, takes of the steps `c` (with `shine`) and `d` (where
/// it always reads some) of the caller's part; `shine`, on or not, and `gleam`, off, switchable.
fn given_steps(relay: &str, on: bool) -> BuiltStructure {
    built(|s| {
        let v = s.input("Vec<Sight<0>>").named("v").field("shine", i32::from(on)).field("switchable.shine", 1);
        let v = v.field("gleam", 0).field("switchable.gleam", 1);
        let (c, d) = (s.node("striding").named("c"), s.node("striding").named("d"));
        let p = s.node(relay).named("p");
        if relay == "relays_more" {
            p.read("x", d.out("out")).asynchronous();
        }
        p.read("y", c.out("out")).asynchronous();
        p.read("view", v);
        let z = s.node("gleams").named("z");
        z.read("x", s.node("one").named("one").out("out"));
        z.read("glow", s.node("hundred").named("hundred").out("out"));
        z.read("view", v);
        let sums = s.node("sums").named("sums");
        sums.read("c", c.out("out"));
        sums.read("d", d.out("out"));
        sums.read("p", p.out("out")).asynchronous();
        numbered(s, sums, z.out("out"));
        s.output(sums.out("out")).named("out");
        s.output(d.out("out")).named("steps");
    })
}

const BOTH: [&str; 2] = ["out", "steps"];

/// What the caller's part gives a producer only once switched to arrives there, and is no
/// output; what it gave before goes on, each once.
#[test]
fn a_switch_gives_a_producer_more_of_the_callers_part() {
    let mut g = Giving::new(&given_steps("relays_more", false));
    g.all_arrive(&BOTH, true, None);
    g.ahead(&BOTH);
    g.switch("shine", true);
    let from = g.given;
    let got = g.all_arrive(&BOTH, true, Some(from));
    assert_eq!(got[2], 1);
}

/// What the caller's part gives a producer no longer once switched is asked of it no more.
#[test]
fn a_switch_gives_a_producer_less_of_the_callers_part() {
    let mut g = Giving::new(&given_steps("relays_more", true));
    g.all_arrive(&BOTH, true, Some(0));
    g.ahead(&BOTH);
    g.switch("shine", false);
    g.all_arrive(&BOTH, true, None);
}

/// A producer reading the caller's part goes on taking its own values, each once, as another
/// read before it is none any more, and is one again.
#[test]
fn a_switch_takes_a_producer_away_before_another() {
    let mut g = Giving::new(&built(|s| {
        let v = s.input("Vec<Sight<0>>").named("v").field("shine", 1).field("switchable.shine", 1);
        let (c, d) = (s.node("striding").named("c"), s.node("striding").named("d"));
        let relay = |id: &str| {
            let r = s.node("relays").named(id);
            r.read("x", d.out("out")).asynchronous();
            r
        };
        let looks = s.node("looks").named("looks");
        looks.read("x", relay("before").out("out")).asynchronous();
        looks.read("view", v);
        let sums = s.node("sums").named("sums");
        sums.read("c", c.out("out"));
        sums.read("d", d.out("out"));
        sums.read("p", relay("p").out("out")).asynchronous();
        numbered(s, sums, looks.out("out"));
        s.output(sums.out("out")).named("out");
        s.output(d.out("out")).named("steps");
    }));
    g.all_arrive(&BOTH, true, None);
    for on in [false, true] {
        g.ahead(&BOTH);
        g.switch("shine", on);
        g.all_arrive(&BOTH, true, None);
    }
}

/// A producer read by another one only once switched to gives it what it finishes, each once, and
/// no more once switched back, by an output it gave the caller or by one it did not (`passes`
/// after it in its part gives the caller's); and the edges are said as compiled for each.
#[test]
fn a_switch_changes_what_reads_a_producer() {
    for passes in [false, true] {
        let structure = |on: bool| built(|s| {
            let v = s.input("Vec<Sight<0>>").named("v").field("shine", i32::from(on)).field("switchable.shine", 1);
            let (c, d) = (s.node("striding").named("c"), s.node("striding").named("d"));
            let (q, between, looks) = (s.node("relays").named("q"), s.node("relays_shown").named("between"), s.node("looks").named("looks"));
            between.read("y", q.out("out")).asynchronous();
            between.read("view", v);
            looks.read("x", between.out("out")).asynchronous();
            looks.read("view", v);
            q.read("x", d.out("out")).asynchronous();
            let last = if passes { s.node("passes").named("passes") } else { q };
            if passes {
                last.read("x", q.out("out"));
            }
            let sums = s.node("sums").named("sums");
            sums.read("c", c.out("out"));
            sums.read("d", d.out("out"));
            sums.read("p", last.out("out")).asynchronous();
            numbered(s, sums, looks.out("out"));
            s.output(sums.out("out")).named("out");
            s.output(d.out("out")).named("steps");
        });
        let said = |g: &Giving| g.p.edges().iter().map(|e| (e.edge.clone(), e.how.clone())).collect::<Vec<_>>();
        let mut g = Giving::new(&structure(false));
        for _ in 0..2 {
            g.all_arrive(&BOTH, true, None);
            g.switch("shine", true);
            assert_eq!(said(&g), said(&Giving::new(&structure(true))), "passes {passes}");
            let (from, start, mut through) = (g.given, Instant::now(), 0);
            (0..4).for_each(|_| through += g.run(&BOTH)[2]);
            STRIDES.set(0);
            while through < g.given - from {
                assert!(start.elapsed() < Duration::from_secs(20), "passes {passes}: {through} steps through of {}", g.given - from);
                std::thread::sleep(Duration::from_millis(10));
                through += g.run(&BOTH)[2];
            }
            assert_eq!(through, g.given - from, "passes {passes}");
            STRIDES.set(1);
            g.switch("shine", false);
            assert_eq!(said(&g), said(&Giving::new(&structure(false))), "passes {passes}");
        }
        g.all_arrive(&BOTH, true, None);
    }
}

/// `sums` reading what a producer takes of the steps `d`, whose own nodes are `p` and, with
/// `shine`, `extra`.
fn growing(extra: &str) -> BuiltStructure {
    built(|s| {
        let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
        let (c, d) = (s.node("striding").named("c"), s.node("striding").named("d"));
        let p = s.node("relays_glowing").named("p");
        p.read("x", d.out("out")).asynchronous();
        p.read("glow", s.node("ten").named(extra).out("out"));
        p.read("view", v);
        let sums = s.node("sums").named("sums");
        sums.read("c", c.out("out"));
        sums.read("d", d.out("out"));
        sums.read("p", p.out("out")).asynchronous();
        numbered(s, sums, s.node("one").named("one").out("out"));
        s.output(sums.out("out")).named("out");
        s.output(d.out("out")).named("steps");
    })
}

/// `structure` with a producer `q` between the steps `d` and the producer `p`, and another, `r`,
/// between `p` and `sums`.
fn chained(structure: &mut BuiltStructure) {
    for (id, component) in [("q", "relays"), ("r", "relays_on")] {
        structure.nodes.push(mr_testing::node_of(id, component));
    }
    for (from, to, by) in [("d.out", "p.x", "q"), ("p.out", "sums.p", "r")] {
        let e = mr_testing::edge_mut(structure, from, to);
        let mut first = e.clone();
        e.from = mr_testing::end(&format!("{by}.out"));
        first.to = mr_testing::end(&format!("{by}.x"));
        structure.edges.push(first);
    }
}

/// A producer started in place of one with other nodes of its own gives the caller's part what
/// it finishes: each step given from the switch on arrives once, whatever its nodes are named.
#[test]
fn a_switch_changes_the_nodes_of_a_producer() {
    for extra in ["a", "z"] {
        let mut g = Giving::new(&growing(extra));
        g.all_arrive(&BOTH, true, None);
        for on in [true, false, true] {
            g.switch("shine", on);
            g.all_arrive(&BOTH, true, None);
        }
    }
}

/// A producer with other nodes of its own after a switch starts fresh, whatever its nodes are
/// named: the steps waiting for it and those it finished are lost, and exactly those given since
/// arrive.
#[test]
fn a_section_with_other_nodes_starts_fresh() {
    for extra in ["a", "z"] {
        let mut g = Giving::new(&growing(extra));
        for on in [true, false, true] {
            g.ahead(&BOTH);
            let before = g.run(&BOTH)[0];
            assert!(before < g.given, "{extra}: none of the {before} steps waited");
            g.switch("shine", on);
            g.given = before;
            g.all_arrive(&BOTH, true, None);
        }
    }
}

/// The parts beside one that starts fresh go on with it: `q`, which it reads, gives it what it
/// finishes from then on, and `r`, which reads it, takes what it does.
#[test]
fn the_parts_beside_a_section_with_other_nodes_go_on_with_it() {
    for extra in ["a", "z"] {
        let mut structure = growing(extra);
        chained(&mut structure);
        let mut g = Giving::new(&structure);
        for on in [true, false, true] {
            g.ahead(&BOTH);
            let before = g.run(&BOTH)[0];
            g.switch("shine", on);
            g.arrive_since(&BOTH, before);
        }
    }
}

/// So they do where the outputs asked for change its nodes: `extra`, after `p` in its part, is
/// read by the output `more` alone.
#[test]
fn the_parts_beside_a_section_narrowed_go_on_with_it() {
    const ALL: [&str; 3] = ["out", "steps", "more"];
    for extra in ["a", "z"] {
        let mut structure = built(|s| {
            let (c, d) = (s.node("striding").named("c"), s.node("striding").named("d"));
            let (p, e) = (s.node("relays").named("p"), s.node("passes").named(extra));
            p.read("x", d.out("out")).asynchronous();
            e.read("x", p.out("out"));
            let one = s.node("one").named("one");
            let sums = |id: &str, from: &mr_core::structure::Node| {
                let sums = s.node("sums").named(id);
                sums.read("c", c.out("out"));
                sums.read("d", d.out("out"));
                sums.read("p", from.out("out")).asynchronous();
                numbered(s, sums, one.out("out"));
                sums
            };
            s.output(sums("sums", &p).out("out")).named("out");
            s.output(d.out("out")).named("steps");
            s.output(sums("more", &e).out("out")).named("more");
        });
        chained(&mut structure);
        let mut g = Giving::new(&structure);
        g.ahead(&ALL);
        for (asked, outputs) in [(Some(&BOTH[..]), &BOTH[..]), (None, &ALL[..]), (Some(&BOTH[..]), &BOTH[..])] {
            let (switches, start) = (g.p.asking().switches, Instant::now());
            g.p.want_outputs(asked).unwrap();
            let mut before = g.run(outputs)[0];
            while g.p.asking().switches == switches {
                assert!(start.elapsed() < Duration::from_secs(20), "{extra}: never compiled for {outputs:?}");
                std::thread::sleep(Duration::from_millis(1));
                before = g.run(outputs)[0];
            }
            g.arrive_since(outputs, before);
        }
    }
}

/// An input node read asynchronously gives a section started fresh what is set from then on.
#[test]
fn an_input_gives_a_section_started_fresh_what_is_set_since() {
    for extra in ["a", "z"] {
        let mut structure = growing(extra);
        structure.inputs.push(mr_testing::input_node("k", "Steps", &[]));
        mr_testing::edge_mut(&mut structure, "d.out", "p.x").from = mr_testing::end("k");
        let mut g = Giving::new(&structure);
        let element = mr_core::InputElement::of("Steps", &[]);
        let mut expected = 0;
        for on in [true, false, true] {
            let mut set = |g: &mut Giving| (0..5).map(|_| {
                g.p.set_input("k", &element, vec![1]).unwrap();
                expected += 1;
                g.p.next_values().unwrap()[0].words[0]
            }).last().unwrap();
            let before = set(&mut g);
            assert!(before < expected, "{extra}: none of the {before} steps waited");
            g.switch("shine", on);
            expected = before;
            let mut set = |g: &mut Giving| (0..5).for_each(|_| {
                g.p.set_input("k", &element, vec![1]).unwrap();
                expected += 1;
                g.p.next_values().unwrap();
            });
            set(&mut g);
            let (start, mut more) = (Instant::now(), 3);
            while more > 0 {
                let got = g.p.next_values().unwrap()[0].words[0];
                assert!(got <= expected, "{extra}: {got} steps arrived of {expected}");
                assert!(start.elapsed() < Duration::from_secs(20), "{extra}: {got} steps arrived, not all of {expected}");
                more -= i32::from(got == expected);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// An input node whose edge is made asynchronous while the program runs is a section of its own,
/// started with the value the structure's text gives it: that value arrives, once.
#[test]
fn an_input_made_a_section_as_the_program_runs_gives_its_stated_value_once() {
    for extra in ["a", "z"] {
        let mut structure = growing(extra);
        structure.inputs.push(mr_testing::input_node("k", "Steps", &[("step", 1.0)]));
        let edge = mr_testing::edge_mut(&mut structure, "d.out", "p.x");
        (edge.from, edge.asynchronous) = (mr_testing::end("k"), false);
        let mut g = Giving::new(&structure);
        // What arrived once `least` did, some runs later.
        let settled = |g: &mut Giving, least: u32| {
            let (start, mut more) = (Instant::now(), 5);
            loop {
                let got = g.p.next_values().unwrap()[0].words[0];
                more -= i32::from(got >= least);
                if more == 0 {
                    return got;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "{extra}: {got} steps arrived, not {least}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        assert_eq!(settled(&mut g, 1), 1, "{extra}");
        mr_testing::edge_mut(&mut structure, "k", "p.x").asynchronous = true;
        assert_eq!(hand(&mut g.p, &structure), Ok(()), "{extra}");
        assert_eq!(settled(&mut g, 2), 2, "{extra}");
    }
}

/// A program kept from before the caller's part gave anything takes over what it gives by now.
#[test]
fn a_switch_back_goes_on_with_what_the_callers_part_gave_since() {
    let mut g = Giving::new(&given_steps("relays_shown", false));
    g.run(&BOTH);
    g.switch("gleam", true);
    g.run(&BOTH);
    g.switch("shine", true);
    let from = g.given;
    assert_eq!(g.all_arrive(&BOTH, false, Some(from))[2], 101);
    g.ahead(&BOTH);
    g.switch("gleam", false);
    assert_eq!(g.all_arrive(&BOTH, false, Some(from))[2], 1);
}

/// The steps waiting for a producer arrive each once as an edge is observed, as it is no longer,
/// and as fewer outputs are asked for, then all.
#[test]
fn what_waits_for_a_producer_goes_on_as_observed_and_narrowed() {
    let structure = given_steps("relays_more", true);
    let edge = structure.edges.iter().position(|e| e.from.node == "one").expect("the edge from `one`");
    let mut g = Giving::new(&structure);
    g.all_arrive(&BOTH, true, Some(0));
    for (name, outputs) in [(Some("seen"), &["out", "steps", "seen"][..]), (None, &BOTH[..])] {
        g.ahead(if name.is_some() { &BOTH } else { &["out", "steps", "seen"] });
        g.p.observe(edge, name).unwrap();
        g.all_arrive(outputs, true, Some(0));
    }
    for (asked, outputs) in [(Some(&["out"][..]), &["out"][..]), (None, &BOTH[..])] {
        let switches = g.p.asking().switches;
        g.ahead(if asked.is_some() { &BOTH } else { &["out"] });
        g.p.want_outputs(asked).unwrap();
        g.all_arrive(outputs, true, Some(0));
        assert_eq!(g.p.asking().switches, switches + 1);
    }
}

#[test]
fn the_set_refuses_what_cannot_be_switched_by_name() {
    let lib = planted_library();
    // Two of the three features' nodes: `glint` is supported by nothing.
    let e = compiled(&planted_structure(2, &[true, false, false], &["gleam", "glint"]), &lib).err().expect("refused");
    assert!(e.contains("`glint` of the switchable set cannot be switched on"), "{e}");
    assert!(!e.contains("`gleam` of the switchable set"), "{e}");
    let e = compiled(&planted_structure(3, &[true, false, false], &["sparkle"]), &lib).err().expect("refused");
    assert!(e.contains("knob `switchable.sparkle`: its type `Vec<Sight<0>>` states no feature `sparkle`"), "{e}");
    let mut g = planted_structure(3, &[true, false, false], &[]);
    set_field(&mut g, "v", "switchable.shine", Some(2.0));
    let e = compiled(&g, &lib).err().expect("refused");
    assert!(e.contains("knob `switchable.shine` is 1 (switchable) or 0, not 2"), "{e}");
    let mut p = compiled(&planted_structure(3, &[true, false, false], &["shine"]), &lib).unwrap();
    let e = p.set_knob("v", "shine", 0.5).expect_err("refused");
    assert!(e.contains("1 (on) or 0, not 0.5"), "{e}");
}

#[test]
fn no_set_prepares_nothing() {
    let lib = planted_library();
    let mut p = compiled(&planted_structure(3, &[true, false, false], &[]), &lib).unwrap();
    assert_eq!(p.switching(), None);
    p.finish_preparing().unwrap();
    assert_eq!(value(&mut p), 11);
    // Not in a set, a feature's knob switches nothing at run time, as before.
    let mut g = planted_structure(3, &[true, false, false], &["shine"]);
    set_field(&mut g, "v", "switchable.shine", Some(0.0));
    assert_eq!(compiled(&g, &lib).unwrap().switching(), None);
}

// ---- A feature of the system itself.

/// The feature switched.
const SKIP: &str = mr_core::compile::SKIP_UNCHANGED.name;

/// A view read by nothing; a constant tallied twice over, read late and tallied again; a constant
/// tallied in a producer's part and read asynchronously; a producer's count read so: its tallies
/// counted from `tag` on.
fn tallied(tag: usize) -> BuiltStructure {
    built(|s| {
        s.input("Vec<Sight<0>>").named("v");
        let tally = |name: &str, k: usize| s.node(name).knob("tag", (tag + k) as f64);
        let (first, here) = (tally("tallies", 0).named("first"), tally("tallies", 0).named("here"));
        let (late, there) = (tally("tallies", 0).named("late"), tally("tallies", 1).named("there"));
        first.read("x", s.node("ten").named("ten").out("out"));
        here.read("x", first.out("out"));
        late.read("x", here.out("out")).late();
        s.output(late.out("out")).named("late");
        there.read("x", s.node("one").named("one").out("out"));
        for (name, from) in [("made", there.out("out")), ("counted", s.node("counting").named("counting").out("out"))] {
            let n = tally("tallies_later", 2).named(name);
            n.read("x", from).asynchronous();
            s.output(n.out("out")).named(&format!("{name}_there"));
        }
    })
}

/// Skipping what did not change, switched off and on while the program runs: each run gives what
/// that run of a program never switched gives (late values, a producer's state and what waits
/// for the caller's part among it). Off, every function of the caller's part and of a producer
/// runs in every run of its part; on, once more, and then only where something changed.
#[test]
fn a_feature_of_the_system_is_switched_in_every_part_and_changes_no_value() {
    let lib = planted_library();
    let options = Options { deterministic: true, merge: Merge::Off, ..options() };
    let made = |tag| Program::compile_with(&tallied(tag), &lib, options).unwrap_or_else(|e| panic!("{}", mr_core::compile::said(&e)));
    let (mut still, mut switched) = (made(0), made(3));
    let calls = |k: usize| CALLS[3 + k].load(Ordering::SeqCst);
    let runs = |still: &mut Program, switched: &mut Program, n: u64| {
        let before = [calls(0), calls(1)];
        for _ in 0..n {
            assert_eq!(switched.next_values().unwrap(), still.next_values().unwrap());
        }
        [calls(0) - before[0], calls(1) - before[1]]
    };
    runs(&mut still, &mut switched, 4);
    let on = runs(&mut still, &mut switched, 6);
    assert_eq!(on, [12, 0], "on: the late value's writer and reader alone, which the counts do not reach");
    switched.set_knob("v", SKIP, 0.0).unwrap();
    assert_eq!(runs(&mut still, &mut switched, 6), [18, 6], "off: each function in each run of its part");
    assert_eq!(switched.ran().len(), switched.calls().len());
    switched.set_knob("v", SKIP, 1.0).unwrap();
    assert_eq!(runs(&mut still, &mut switched, 1), [3, 1], "on: the first run runs everything");
    assert_eq!(runs(&mut still, &mut switched, 6), on);
}

/// Set off, it stays off over a switch of the set and an observation, and on again reaches the
/// program they made; no knob of it makes a program.
#[test]
fn a_feature_of_the_system_stays_as_set_over_a_switch() {
    let lib = planted_library();
    let mut p = compiled(&planted_structure(3, &[true, false, false], &["gleam"]), &lib).unwrap();
    p.finish_preparing().unwrap();
    let steady = |p: &mut Program| {
        value(p);
        value(p);
        (p.ran().len(), p.calls().len())
    };
    assert_eq!(steady(&mut p).0, 0);
    p.set_knob("v", SKIP, 0.0).unwrap();
    assert_eq!(p.switching().unwrap().compiled, 2, "nothing compiled for it");
    let (ran, calls) = steady(&mut p);
    assert_eq!(ran, calls);
    p.set_knob("v", "gleam", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().waiting, None);
    let (ran, calls) = steady(&mut p);
    assert_eq!(ran, calls);
    p.observe(0, Some("seen")).unwrap();
    let (ran, calls) = steady(&mut p);
    assert_eq!(ran, calls);
    p.set_knob("v", SKIP, 1.0).unwrap();
    assert_eq!(steady(&mut p).0, 0);
}

// ---- Another structure handed to a running program.

/// `from` into a history over its own output, node `id` ([`Trailing`]): the sum so far.
fn trailing(g: &mut BuiltStructure, id: &str, from: &str) {
    g.nodes.push(mr_testing::node_of(id, "trails"));
    let mut late = mr_testing::link(&format!("{id}.out"), &format!("{id}.last"));
    late.late = true;
    g.edges.extend([mr_testing::link(from, &format!("{id}.x")), late]);
}

/// Hands `p` `g`, which takes over at once.
fn hand(p: &mut Program, g: &BuiltStructure) -> Result<(), String> {
    p.take_structure(g);
    p.took_structure().expect("builds are waited for")
}

/// The first word of each output of the next run, by name.
fn shown(p: &mut Program) -> Vec<(String, u32)> {
    p.next_values().unwrap().into_iter().map(|o| (o.name.clone(), o.words[0])).collect()
}

/// The sum of the words of nodes `a` and `b`, shown as `all`: what makes them is of one part.
fn joined(g: &mut BuiltStructure, a: &str, b: &str) {
    g.nodes.push(mr_testing::node_of("all", "trails"));
    g.edges.extend([mr_testing::link(a, "all.x"), mr_testing::link(b, "all.last")]);
    mr_testing::show(g, "all", "all.out");
}

/// `one` summed over the runs, shown as `out`.
fn summed() -> BuiltStructure {
    let mut g = mr_testing::wired(&[("one", "one")], &[], |g| mr_testing::show(g, "out", "sum.out"));
    trailing(&mut g, "sum", "one.out");
    g
}

/// [`summed`], its sum refined by a node of its own history, which takes the output's name; the
/// sum itself shown as `bare`.
fn refined() -> BuiltStructure {
    let mut g = summed();
    trailing(&mut g, "after", "sum.out");
    g.outputs = vec![("out".into(), mr_testing::end("after.out")), ("bare".into(), mr_testing::end("sum.out"))];
    g
}

/// A node added behind a running history, taking its output's name, and taken away again: the
/// history's next value is that of an undisturbed run each time, where a program made anew of the
/// structure begins at the first.
#[test]
fn a_structure_handed_goes_on_with_the_histories_running() {
    let lib = planted_library();
    let of = |named: &[(&str, u32)]| named.iter().map(|(n, v)| (n.to_string(), *v)).collect::<Vec<_>>();
    for builds in [Builds::Wait, Builds::Background] {
        let mut p = Program::compile_with(&summed(), &lib, Options { builds, ..options() }).unwrap_or_else(|e| panic!("{e:?}"));
        let mut run = 0;
        let mut taken = |p: &mut Program, g: &BuiltStructure| {
            p.take_structure(g);
            loop {
                let now = shown(p);
                run += 1;
                match p.took_structure() {
                    Some(took) => return (took.map(|()| now).unwrap(), run),
                    // It runs on as it was until the other is ready.
                    None => assert_eq!(now.iter().map(|o| &o.0[..]).collect::<Vec<_>>(), if g.nodes.len() == 3 { vec!["out"] } else { vec!["out", "bare"] }),
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let (now, k) = taken(&mut p, &refined());
        assert_eq!(now, of(&[("out", k), ("bare", k)]), "{builds:?}: the first run of the node added");
        assert_eq!(p.restarted(), Vec::<String>::new());
        assert!(!p.switched(), "nothing was made otherwise");
        let (now, k) = taken(&mut p, &summed());
        assert_eq!(now, of(&[("out", k)]), "{builds:?}: the node taken away");
    }
    assert_eq!(shown(&mut compiled(&refined(), &lib).unwrap()), of(&[("out", 1), ("bare", 1)]));
}

/// Open functions of a planted number.
type Asked = std::sync::Arc<dyn Fn(u32) -> u32 + Send + Sync>;

/// How often it ran, its state, made natively: its open function adds that to a number.
#[derive(Default)]
struct Ticking(u32);
impl DynNode for Ticking {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.0 += 1;
            return;
        }
        let n = self.0;
        io.put::<Asked>(0, std::sync::Arc::new(move |x: u32| x + n));
    }
    fn words_version(&self) -> u64 {
        self.0.into()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.0]]
    }
}

/// The sum of its two lists' first numbers; `beside` is read, so what makes it is of its part.
struct Piling;
impl DynNode for Piling {
    fn call(&mut self, _: usize, io: &mut Io) {
        let of = |i: usize| io.input::<Vec<u32>>(i).first().copied().unwrap_or(0);
        let sum = of(0) + of(1);
        io.put(0, vec![sum]);
    }
}

/// The planted library with [`Ticking`], its type's empty value giving 7 for every number; what calls
/// it for 0, in code holding words alone; and [`Piling`].
fn ticked() -> Library {
    static CODE: std::sync::OnceLock<[(&'static str, &'static str); 1]> = std::sync::OnceLock::new();
    fn port(name: &'static str) -> Port {
        let code = CODE.get_or_init(|| [(apis().1, "fn $self.value.f(x: u32) -> u32 { return 7u; }\n")]);
        Port::of::<Asked>(name).empty(mr_core::Empty { native: || Box::new(std::sync::Arc::new(|_: u32| 7u32) as Asked), code, offers: &[] })
    }
    let ticks = || {
        let tick = FnDecl { reads: vec![Read::State], writes: vec![Write::State], pure: false, ..once("tick", &[]) };
        let open = FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec![apis().0, apis().1],
            ..FnDecl::new("f", Domain::Open)
        };
        let code = "@group(0) @binding($bind.0) var<storage, read_write> $self.count: array<u32>;\n\
             fn $self.f.f(x: u32) -> u32 { return x + $self.count[0]; }\n";
        let new = mr_core::node_maker(|_| Box::new(Ticking::default()));
        Component { outputs: vec![port("f")], functions: vec![tick, open], code: vec![(apis().1, code)], ..Component::new("A planted part.", new) }
    };
    let asks = || {
        let run = FnDecl { reads: vec![Read::Input { input: 0, how: Access::Calls }], apis: vec![apis().1], ..once("run", &[]) };
        let new = mr_core::node_maker(|_| Box::new(Constant(0)));
        let code = vec![(apis().1, "fn $self.run() -> u32 { return $f.f(0u); }\n")];
        Component { inputs: vec![port("f")], outputs: vec![planted::list("out", apis())], functions: vec![run], code, ..Component::new("A planted part.", new) }
    };
    let piles = || {
        let inputs = vec![planted::list("x", apis()), planted::list("last", apis()), words("beside")];
        let new = mr_core::node_maker(|_| Box::new(Piling));
        Component { inputs, outputs: vec![planted::list("out", apis())], functions: vec![once("pile", &[0, 1, 2])], ..Component::new("A planted part.", new) }
    };
    let mut lib = planted_library();
    lib.components_mut().extend([
        ("ticks", mr_core::component_maker(ticks)),
        ("asks", mr_core::component_maker(asks)),
        ("piles", mr_core::component_maker(piles)),
    ]);
    lib
}

/// A node a structure handed brings holds nothing yet: a late edge of its open functions gives the
/// type's empty value in the first run, as where the structure is compiled alone, not what the
/// functions are over the state the node was made with; a history of it goes on right.
#[test]
fn a_node_a_structure_handed_brings_reads_the_empty_value_late_at_first() {
    let lib = ticked();
    let mut g = summed();
    let gpu = mr_core::UnitSpec::on("gpu", &["gpu"]);
    g.topology.units.push(gpu);
    let before = g.clone();
    g.nodes.extend([("ticks", "ticks"), ("asks", "asks"), ("pile", "piles")].map(|(id, c)| mr_testing::node_of(id, c)));
    mr_testing::node_mut(&mut g, "asks").unit = Some("gpu".into());
    let edges = [("ticks.f", "asks.f"), ("asks.out", "pile.x"), ("pile.out", "pile.last"), ("sum.out", "pile.beside")];
    let mut edges = edges.map(|(a, b)| mr_testing::link(a, b));
    (edges[0].late, edges[2].late) = (true, true);
    g.edges.extend(edges);
    mr_testing::show(&mut g, "piled", "pile.out");
    let Some(mut fresh) = mr_testing::made(&g, &lib, options()) else {
        eprintln!("no device: skipped");
        return;
    };
    let mut p = compiled(&before, &lib).unwrap();
    shown(&mut p);
    hand(&mut p, &g).unwrap();
    let piled = |p: &mut Program| -> Vec<u32> { (0..3).map(|_| shown(p).into_iter().find(|o| o.0 == "piled").unwrap().1).collect() };
    let alone = piled(&mut fresh);
    assert_eq!(alone, [7, 7 + 1, 7 + 1 + 2]);
    assert_eq!(piled(&mut p), alone);
}

/// Only the outputs asked for of the structure handed are computed and given, one it alone has
/// among them, asked for once it is handed.
#[test]
fn the_outputs_asked_for_are_those_of_the_structure_handed() {
    let lib = planted_library();
    let mut p = Program::compile_with(&summed(), &lib, Options { builds: Builds::Background, ..options() }).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(p.want_outputs(Some(&["bare"])).is_err());
    p.want_outputs(Some(&["out"])).unwrap();
    shown(&mut p);
    p.take_structure(&refined());
    p.want_outputs(Some(&["bare"])).unwrap();
    let mut runs = 1;
    loop {
        let now = shown(&mut p);
        runs += 1;
        if let Some(bare) = now.iter().find(|o| o.0 == "bare") {
            assert_eq!((bare.1, now.len()), (runs, 1));
            break;
        }
        assert!(runs < 100_000);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(p.took_structure(), Some(Ok(())));
}

/// What the structure handed makes otherwise starts over, with all made of it, and nothing else:
/// a node of another component, an edge from elsewhere, a knob said otherwise (its node's state
/// alone). State made of what stays goes on; the input filling state that begins is named.
#[test]
fn a_structure_handed_starts_over_what_it_makes_otherwise() {
    let lib = planted_library();
    let mut g = summed();
    g.nodes.push(mr_testing::node_of("hundred", "hundred"));
    trailing(&mut g, "beside", "hundred.out");
    trailing(&mut g, "behind", "sum.out");
    mr_testing::show(&mut g, "beside", "beside.out");
    mr_testing::show(&mut g, "behind", "behind.out");
    joined(&mut g, "beside.out", "behind.out");
    let values = |p: &mut Program| shown(p).into_iter().filter(|o| o.0 != "all").map(|o| o.1).collect::<Vec<_>>();
    let mut p = compiled(&g, &lib).unwrap();
    assert_eq!([values(&mut p), values(&mut p)], [[1, 100, 1], [2, 200, 3]]);
    // Another component under the name.
    mr_testing::node_mut(&mut g, "one").component = "ten".into();
    hand(&mut p, &g).unwrap();
    assert!(p.switched());
    assert_eq!([values(&mut p), values(&mut p)], [[10, 300, 10], [20, 400, 30]]);
    // Another edge into a node: what is before it goes on.
    mr_testing::edge_mut(&mut g, "sum.out", "behind.x").from = mr_testing::end("one.out");
    hand(&mut p, &g).unwrap();
    assert!(p.switched());
    assert_eq!([values(&mut p), values(&mut p)], [[30, 500, 10], [40, 600, 20]]);
    // The same again.
    hand(&mut p, &g).unwrap();
    assert!(!p.switched());
    assert_eq!(values(&mut p), [50, 700, 30]);

    // State filled by an input: the node there goes on, one added begins and is given it anew.
    let nodes = [("one", "one"), ("adds", "adds"), ("pairs", "pairs")];
    let mut g = mr_testing::wired(&nodes, &[("k", "adds.c"), ("adds.out", "pairs.z"), ("one.out", "pairs.x")], |g| {
        g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
        mr_testing::show(g, "out", "pairs.out");
    });
    let values = |p: &mut Program| p.next_values().unwrap()[0].words.to_vec();
    let give = |p: &mut Program, n: usize| p.set_input("k", &mr_core::InputElement::of("Steps", &[]), vec![1; n]).unwrap();
    let mut p = compiled(&g, &lib).unwrap();
    give(&mut p, 3);
    assert_eq!(values(&mut p), [3, 1]);
    g.nodes.push(mr_testing::node_of("more", "adds_beside"));
    g.edges.extend([mr_testing::link("k", "more.c"), mr_testing::link("one.out", "more.x")]);
    mr_testing::edge_mut(&mut g, "one.out", "pairs.x").from = mr_testing::end("more.out");
    hand(&mut p, &g).unwrap();
    assert_eq!(p.restarted(), ["k"]);
    give(&mut p, 2);
    assert_eq!(values(&mut p), [5, 2]);
}

/// A producer's part goes on with its state where the structure handed leaves its nodes as they
/// were, and with another component there it is that one's values that arrive.
#[test]
fn a_structure_handed_reaches_a_producers_part() {
    let lib = planted_library();
    let mut g = built(|s| {
        let n = s.node("tallies_later").named("read").knob("tag", 2);
        n.read("x", s.node("counting").named("made").out("out")).asynchronous();
        s.output(n.out("out")).named("out");
    });
    let mut p = compiled(&g, &lib).unwrap();
    let until = |p: &mut Program, name: &str, enough: &dyn Fn(u32) -> bool| {
        for _ in 0..100_000 {
            let out = p.next_values().unwrap();
            // Empty in a run in which none arrived.
            if let Some(&v) = out.iter().find(|o| o.name == name).and_then(|o| o.words.first()) && enough(v) {
                return v;
            }
        }
        panic!("`{name}`: no such value came")
    };
    let counted = until(&mut p, "out", &|v| v >= 5);
    trailing(&mut g, "after", "read.out");
    mr_testing::show(&mut g, "after", "after.out");
    hand(&mut p, &g).unwrap();
    let next = until(&mut p, "out", &|_| true);
    assert!(next > counted, "{next}: the producer began anew, at {counted} before");
    mr_testing::node_mut(&mut g, "made").component = "thousand".into();
    hand(&mut p, &g).unwrap();
    assert_eq!(until(&mut p, "out", &|v| v == 1000), 1000);
}

/// What is set stays set over the structure handed: a knob, a feature switched, an input's value;
/// an input nothing was set at holds what the structure says now.
#[test]
fn what_is_set_stays_set_over_a_structure_handed() {
    let lib = planted_library();
    let mut g = planted_structure(2, &[true, false], &["shine"]);
    let mut p = compiled(&g, &lib).unwrap();
    p.finish_preparing().unwrap();
    assert_eq!(value(&mut p), 11);
    p.set_knob("v", "shine", 0.0).unwrap();
    assert_eq!(value(&mut p), 1);
    // The structure still says `shine` is on, and `gleam` is now switchable too.
    set_field(&mut g, "v", "switchable.gleam", Some(1.0));
    hand(&mut p, &g).unwrap();
    assert_eq!(value(&mut p), 1);
    p.finish_preparing().unwrap();
    p.set_knob("v", "gleam", 1.0).unwrap();
    assert_eq!((p.switching().unwrap().waiting, value(&mut p)), (None, 101));

    let lib = mr_parts::library();
    let (mut g, options) = (mr_testing::structure("spine prim=jittered_rays"), options());
    let mut cam = Program::compile_with(&g, &lib, options).unwrap_or_else(|e| panic!("{e:?}"));
    let size = |p: &mut Program| p.next_values().unwrap()[0].extent.unwrap();
    assert_eq!(size(&mut cam), [320, 200]);
    set_field(&mut g, "view", "w", Some(48.0));
    hand(&mut cam, &g).unwrap();
    assert_eq!(size(&mut cam), [48, 200], "as the structure says now");
    cam.set_input_field("view", "h", 20.0).unwrap();
    cam.set_knob("prim", "grid", 1.0).unwrap();
    let before = cam.next_values().unwrap();
    set_field(&mut g, "view", "h", Some(30.0));
    set_field(&mut g, "view", "w", Some(40.0));
    hand(&mut cam, &g).unwrap();
    assert_eq!(size(&mut cam), [40, 20], "the height as set");
    set_field(&mut g, "view", "w", Some(48.0));
    hand(&mut cam, &g).unwrap();
    assert!(cam.next_values().unwrap() == before, "the knob as set");
}

/// A knob set at a node the structure handed has not is forgotten with it: handed one of that name
/// later, it is as that structure says, on a program and in what a renderer restarted sets again.
#[test]
fn what_was_set_at_a_node_gone_is_forgotten() {
    let lib = planted_library();
    let mut g = built(|s| {
        s.output(s.node("counting").named("one").out("out")).named("out");
    });
    let without = g.clone();
    let tagged = |tag: f64| {
        let mut n = mr_testing::node_of("read", "tallies_later");
        n.knobs.push(("tag".into(), tag));
        n
    };
    g.nodes.push(tagged(2.0));
    g.edges.push(mr_testing::link("one.out", "read.x"));
    mr_testing::show(&mut g, "read", "read.out");
    let set = |p: &Program| p.knobs_set().to_vec();
    let mut p = compiled(&g, &lib).unwrap();
    p.set_knob("read", "tag", 3.0).unwrap();
    hand(&mut p, &g).unwrap();
    assert_eq!(set(&p), [("read".to_string(), "tag".to_string(), 3.0)], "kept while the node is there");
    hand(&mut p, &without).unwrap();
    hand(&mut p, &g).unwrap();
    assert_eq!(set(&p), []);

    use mr_core::{Isolated, Renderer};
    let (first, own) = (g.clone(), lib.clone());
    let mut r = Renderer::start("forgets", move || Program::compile_with(&first, &own, options()));
    r.shoot(vec![("read".into(), "tag".into(), 3.0)], true).wait().unwrap();
    r.take_structure(&without).wait().unwrap().unwrap();
    assert_eq!(r.shoot(vec![], true).wait().unwrap().took, Some(Ok(())));
    assert_eq!(r.restart().wait().unwrap().refused, Vec::<String>::new());
}

/// What cannot take over is refused by [`Program::took_structure`], and the program runs on as it
/// was: a structure refused itself, one of other units.
#[test]
fn a_structure_that_cannot_take_over_leaves_the_program_running() {
    let lib = planted_library();
    let mut p = compiled(&summed(), &lib).unwrap();
    assert_eq!(value(&mut p), 1);
    let mut g = summed();
    mr_testing::node_mut(&mut g, "one").component = "nothing".into();
    let e = hand(&mut p, &g).unwrap_err();
    assert!(e.contains("no component `nothing`"), "{e}");
    let mut g = summed();
    g.topology.units.push(mr_core::UnitSpec { name: "other".into(), ..Default::default() });
    let e = hand(&mut p, &g).unwrap_err();
    assert!(e.contains("other units"), "{e}");
    let mut g = refined();
    set_switchable_of_nothing(&mut g);
    let e = hand(&mut p, &g).unwrap_err();
    assert!(e.contains("states no feature `nothing`"), "{e}");
    assert_eq!(shown(&mut p), [("out".to_string(), 2)]);
    hand(&mut p, &refined()).unwrap();
    assert_eq!(value(&mut p), 3);
}

/// A program that has failed takes no structure, not even one that would run: it says why it
/// failed, which stays its failure.
#[test]
fn a_program_that_has_failed_takes_no_structure() {
    let mut g = summed();
    mr_testing::node_mut(&mut g, "sum").component = "refuses".into();
    g.edges.retain(|e| !e.late);
    let mut p = compiled(&g, &planted_library()).unwrap();
    let failure = p.next_values().expect_err("the node refuses").to_string();
    assert!(failure.contains("planted refusal"), "{failure}");
    assert_eq!(hand(&mut p, &summed()), Err(format!("the program failed: {failure}")));
    assert_eq!(p.failure().map(|f| f.to_string()), Some(failure));
}

/// A view stating as switchable what its type does not.
fn set_switchable_of_nothing(g: &mut BuiltStructure) {
    g.inputs.push(mr_testing::input_node("v", "Vec<Sight<0>>", &[("switchable.nothing", 1.0)]));
}

/// One history started over begins as at the first run, and another, made of it, goes on; a
/// state of its own begins too, its input named; an input node and no node are refused.
#[test]
fn a_node_started_over_leaves_the_others_alone() {
    let lib = planted_library();
    let mut g = refined();
    g.inputs.push(mr_testing::input_node("k", "Steps", &[]));
    for id in ["adds", "more"] {
        g.nodes.push(mr_testing::node_of(id, "adds_beside"));
        g.edges.extend([mr_testing::link("k", &format!("{id}.c")), mr_testing::link("one.out", &format!("{id}.x"))]);
        mr_testing::show(&mut g, id, &format!("{id}.out"));
    }
    let mut p = compiled(&g, &lib).unwrap();
    let given = |p: &mut Program, n: usize| {
        p.set_input("k", &mr_core::InputElement::of("Steps", &[]), vec![1; n]).unwrap();
        shown(p).into_iter().map(|o| o.1).collect::<Vec<_>>()
    };
    assert_eq!([given(&mut p, 3), given(&mut p, 0)], [[1, 1, 3, 3], [3, 2, 3, 3]]);
    p.start_over("sum").unwrap();
    assert_eq!(given(&mut p, 0), [4, 1, 3, 3], "`sum` from 1, what is made of it on from 3");
    p.start_over("after").unwrap();
    assert_eq!(given(&mut p, 0), [2, 2, 3, 3]);
    assert_eq!(p.restarted(), Vec::<String>::new());
    p.start_over("adds").unwrap();
    assert_eq!(p.restarted(), ["k"]);
    assert_eq!(given(&mut p, 1), [5, 3, 1, 4]);
    for (node, why) in [("k", "the system's own"), ("nobody", "no node")] {
        let e = p.start_over(node).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
}

/// A history of the spine's picture is put behind it while it runs, on a device it did not run on
/// before where one opens: the world is not given again. Started over, its next frame is the
/// picture as it is.
#[test]
fn a_history_of_the_picture_is_put_behind_a_running_spine() {
    let lib = mr_parts::library();
    for gpu in [false, true] {
        let mut g = spine(1.0, false);
        // Another picture each frame, so a history kept shows in it.
        mr_testing::node_mut(&mut g, "prim").component = "jittered_rays".into();
        if gpu {
            // The unit is there, nothing on it.
            mr_testing::on_gpu(&mut g, |n| n.id == "shade");
            mr_testing::node_mut(&mut g, "shade").unit = None;
        }
        let mut p = fed(&g, &lib);
        let mut plain = fed(&g, &lib);
        for _ in 0..2 {
            assert!(p.frame().unwrap() == plain.frame().unwrap());
        }
        let from = g.outputs[0].1.to_string();
        let mut history = mr_testing::node_of("history", "temporal_accumulate");
        history.knobs.push(("weight".into(), 0.25));
        history.unit = gpu.then(|| g.topology.units[0].name.clone());
        g.nodes.push(history);
        let mut last = mr_testing::link("history.colour", "history.last");
        last.late = true;
        g.edges.extend([mr_testing::link(&from, "history.colour"), mr_testing::link("view", "history.view"), last]);
        g.outputs = vec![("image".into(), mr_testing::end("history.colour")), ("bare".into(), mr_testing::end(&from))];
        p.program.take_structure(&g);
        match p.program.took_structure().unwrap() {
            Err(e) if gpu && Program::compile_with(&g, &lib, options()).is_err_and(|e| mr_testing::unopened(&e)) => {
                eprintln!("SKIPPED: {e}");
                continue;
            }
            took => took.unwrap(),
        }
        assert_eq!(p.program.restarted(), Vec::<String>::new(), "the world is given again");
        for (k, over) in [false, false, true, false].into_iter().enumerate() {
            if over {
                p.program.start_over("history").unwrap();
                assert_eq!(p.program.restarted(), Vec::<String>::new());
            }
            let (out, bare) = (p.frame().unwrap(), plain.frame().unwrap());
            assert!(out[1].words == bare[0].words, "gpu {gpu}, frame {k}: the spine did not go on");
            assert_eq!(out[0].words == bare[0].words, k == 0 || over, "gpu {gpu}, frame {k}: the history");
        }
    }
}

/// A node with no code where it stands is refused only while something reads what it makes: lit,
/// everything on the GPU, the bounced light, which has code on the CPU alone, stands in the way of
/// nothing while bounces are off, nor with bounces and no lighting: the shading reads it with both.
/// Asked for as the program runs, or as a member of its switchable set, they are refused naming the
/// node and the two features, and the program runs on as it did.
#[test]
fn a_node_that_cannot_run_where_it_stands_is_refused_only_with_the_feature_using_it() {
    let lib = mr_parts::library();
    let mut g = mr_testing::structure("spine-lit");
    set_field(&mut g, "view", "lighting", Some(1.0));
    mr_testing::on_gpu(&mut g, |_| true);
    let mut off = g.clone();
    // The same, the node nothing reads where it could run.
    mr_testing::node_mut(&mut off, "arriving").unit = None;
    let made = |g: &BuiltStructure| mr_testing::made(g, &lib, options());
    let (Some(program), Some(plain)) = (made(&g), made(&off)) else {
        eprintln!("SKIPPED: no GPU opens");
        return;
    };
    let [mut p, mut plain] = [program, plain].map(|p| {
        let mut fed = mr_testing::fed(p);
        mr_parts::set_size(&mut fed.program, SIZE).unwrap();
        fed
    });
    let named = |e: &str| {
        assert!(e.contains("arriving") && e.contains("it runs for the features `bounces` and `lighting` alone"), "{e}");
        assert!(!e.contains("openness"), "{e}");
    };
    assert!(frames(&mut p, 2) == frames(&mut plain, 2), "bounces off");
    let mut on = g.clone();
    set_field(&mut on, "view", "bounces", Some(1.0));
    named(&hand(&mut p.program, &on).unwrap_err());
    assert!(frames(&mut p, 2) == frames(&mut plain, 2), "after the refusal");
    let mut unlit = on.clone();
    set_field(&mut unlit, "view", "lighting", None);
    assert!(made(&unlit).is_some(), "bounces without lighting");
    set_field(&mut g, "view", "switchable.bounces", Some(1.0));
    let e = compiled(&g, &lib).err().expect("refused");
    assert!(e.contains("`bounces` of the switchable set cannot be switched on"), "{e}");
    named(&e);
}
