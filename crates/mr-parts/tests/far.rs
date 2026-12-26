//! A unit on a far machine: the same program's worker process serving it over loopback (this
//! test binary run again, its address taken by the system), the edge from its node to the
//! reader here a gate with a real far end, and one from a node here to a node there. The values it
//! gives are the one-machine program's, exactly, whichever way they cross (late, through a gate,
//! from the program's own input, from one far machine to another, shown by an output, with parts,
//! as members, as a group, a colour above full white); what would have the far machine run twice
//! in a run is refused, said so; a type with no stored form between machines is refused before anything runs, naming
//! the edge and both machines; a wrong key is refused; the far process killed is reported, named.
//! Started again, it is connected to anew by what is compiled from then on, and no running program
//! goes on with it, its state gone. A machine that never answers holds up what names it alone.
//! A type with parts crosses holding what its readers here read: the far side gives exactly that.
//! A switch and an edit here leave the far side's nodes running, their state kept; an edit of
//! what runs there is refused, naming the machine and what differs, compiled anew or handed to
//! the program running, which runs on. A work group whose units
//! are on the far machine runs there, its split and join with it. A far side whose components
//! run other code (as a build of an older source would) is refused before the first value,
//! naming the part of code that differs; other code of a component it does not run refuses
//! nothing. An edge of a type of members leaving the far machine crosses member by member, each
//! named alike at both ends. A far side built from a renderer's source through its host states
//! what the components the source defines run as the build derived it, and the features its
//! library was built with: one built of a changed source is refused naming the source's part, a
//! caller whose library has other features is refused naming them. A component whose code is
//! not known (made in the process) is refused from standing there, here and there alike; a far
//! side given other settings (another component, a knob) is refused naming that node, both
//! values said. The planted components here have their code stated as a build would derive it
//! of this file. Open functions cross as the state they are made over, either way and between two
//! far machines, in a part read at its own pace too; over an edge with a mark they are refused.
//! Nodes there that only asynchronous edges join are sections, each run apart: a slow one holds
//! up no other, and an asynchronous edge between two of them hands over as here. A grid read late
//! that changed size since is emptied whichever of its ends is on a far machine; one fitted to a
//! size made there, its writer stating none, is refused. An edge between two nodes there is
//! observed as here, a node there starts over, and a knob set there outlives a switch. (What an
//! input node holds, as the editor asks it, is held beside a work group to what the compiled
//! program holds.)
//! A machine naming a fallback here is run without where it does not answer, as the program is
//! compiled (said nothing by, for as long as is set) or lost between two runs or in one, by what a
//! run needs or what is read at its own pace: its nodes start fresh here, everything else goes on, the
//! caller sees no failure, and the machine is tried again by a restart alone. A node there with no
//! code for the fallback is refused though the machine answers.
use std::{
    env,
    io::{BufRead, BufReader},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
};

use mr_core::structure::Structure;
use mr_core::{Category, Component, Domain, DynNode, FnDecl, Io, Isolated as _, Library, Options, Out, Parts, Port, Program, Read, Access, Stored, TypePart, Write};
use mr_core::far::{self, Key};
use mr_parts::planted::bare;

#[path = "sources/far_own.rs"]
mod far_own;

/// What a far side started by this test serves: the machine its program names.
const CHILD: &str = "MR_FAR_CHILD";
/// The environment variable holding the far side's key.
const KEY: &str = "MR_FAR_KEY";
/// The components the far side's program is built of: its source and its reader.
const BUILT: &str = "MR_FAR_BUILT";
/// The part of code the far side's build is to differ in, as an older source's would.
const OLDER: &str = "MR_FAR_OLDER";

type Numbers = Arc<Vec<u32>>;

fn numbers(name: &'static str) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Numbers>().expect("numbers").to_vec();
    let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Arc::new(w.to_vec()) as Numbers) as mr_core::Value;
    // Split by their stored form where a work group runs over them.
    Port::of::<Numbers>(name).stored(Stored::new(1, up, down)).splits_as_stored(mr_core::Across::Anywhere)
}

/// Gives other numbers each run: the run's number, twice it, seven.
#[derive(Default)]
struct Counter(u32);

impl DynNode for Counter {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        io.put_value(0, Box::new(Arc::new(vec![self.0, 2 * self.0, 7]) as Numbers));
    }
}

/// [`Counter`], the far side it runs on ended as it is to give its third number.
struct Ending(Counter);

impl DynNode for Ending {
    fn call(&mut self, f: usize, io: &mut Io) {
        ends_at(self.0.0 + 1);
        self.0.call(f, io);
    }
}

/// [`Counter`], which panics on a far side as it is to give its third number.
struct Failing(Counter);

impl DynNode for Failing {
    fn call(&mut self, f: usize, io: &mut Io) {
        assert!(self.0.0 < 2 || env::var(CHILD).is_err(), "planted: no third number");
        self.0.call(f, io);
    }
}

/// [`Counter`], which cannot be made but by a far side: what no compile judges before.
fn elsewhere() -> Counter {
    assert!(env::var(CHILD).is_ok(), "made only on a far machine");
    Counter::default()
}

/// Ends the process where it serves as a far machine and `run` is the third.
fn ends_at(run: u32) {
    if run == 3 && env::var(CHILD).is_ok() {
        std::process::exit(1);
    }
}

/// Pairs: numbers, and on demand the part `twice` (each number doubled, beside it).
struct Narrow(Vec<u32>);
struct Wide(Vec<u32>);

const PAIR_PARTS: &[TypePart] = &[TypePart { name: "twice", doc: "each number doubled", needs: &[] }];

fn pair_variant(held: u32) -> Port {
    let port = match held {
        0 => {
            let up = |v: &mr_core::Value| v.downcast_ref::<Arc<Narrow>>().expect("narrow").0.clone();
            let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Arc::new(Narrow(w.to_vec()))) as mr_core::Value;
            Port::of::<Arc<Narrow>>("").stored(Stored::new(1, up, down))
        }
        _ => {
            let up = |v: &mr_core::Value| v.downcast_ref::<Arc<Wide>>().expect("wide").0.clone();
            let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Arc::new(Wide(w.to_vec()))) as mr_core::Value;
            Port::of::<Arc<Wide>>("").stored(Stored::new(2, up, down))
        }
    };
    port.parts(Parts { parts: PAIR_PARTS, variant: mr_core::variant(pair_variant), stated: &[], members: false, input_knobs: &[] })
}

fn pairs(name: &'static str) -> Port {
    Port { name, ..pair_variant(0) }
}

/// Gives the counter's numbers as pairs, each doubled beside it where `twice` is held.
struct Pairs(u32, bool);

impl DynNode for Pairs {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        let n = vec![self.0, 2 * self.0, 7];
        if self.1 {
            io.put_value(0, Box::new(Arc::new(Wide(n.iter().flat_map(|&v| [v, 2 * v]).collect()))));
        } else {
            io.put_value(0, Box::new(Arc::new(Narrow(n))));
        }
    }
}

/// The pairs' numbers plus 1000, and where it reads `twice`, the doubled ones after them.
struct PlusPairs(bool);

impl DynNode for PlusPairs {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = io.value(0).expect("connected");
        let more: Vec<u32> = if self.0 {
            let w = &given.downcast_ref::<Arc<Wide>>().expect("held as read: wide").0;
            w.iter().step_by(2).map(|n| n + 1000).chain(w.iter().skip(1).step_by(2).copied()).collect()
        } else {
            given.downcast_ref::<Arc<Narrow>>().expect("held as read: narrow").0.iter().map(|n| n + 1000).collect()
        };
        io.put_value(0, Box::new(Arc::new(more) as Numbers));
    }
}

const SHINE: mr_core::Feature = mr_core::Feature { name: "shine", doc: "planted", concerns: &[] };

/// Each number plus 1000, and the first of `glow` where made with `shine`.
struct Shining(bool);

impl DynNode for Shining {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glow = if self.0 { io.value(1).expect("connected").downcast_ref::<Numbers>().expect("numbers")[0] } else { 0 };
        let given = io.value(0).expect("connected").downcast_ref::<Numbers>().expect("numbers");
        io.put_value(0, Box::new(Arc::new(given.iter().map(|n| n + 1000 + glow).collect::<Vec<u32>>()) as Numbers));
    }
}

/// A kind of information, and a feature concerning it: asked of what is of a type carrying it.
const LIGHT: mr_core::Kind = mr_core::Kind { name: "light", doc: "planted" };
const GLINT: mr_core::Feature = mr_core::Feature { name: "glint", doc: "planted", concerns: &[LIGHT] };

/// Numbers of a type carrying [`LIGHT`].
struct Lit(Vec<u32>);

fn lit(name: &'static str) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Lit>().expect("lit").0.clone();
    let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Lit(w.to_vec())) as mr_core::Value;
    Port::of::<Lit>(name).stored(Stored::new(1, up, down)).category(Category::new("lit numbers", "numbers of light").carrying(&[LIGHT]))
}

/// Each number and the `precision` its view brings, as lit numbers.
struct Dull(u32);

impl DynNode for Dull {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = io.value(0).expect("connected").downcast_ref::<Numbers>().expect("numbers");
        io.put_value(0, Box::new(Lit(given.iter().map(|n| n + self.0).collect())));
    }
}

/// Each lit number plus 1000, and the first of `glints` where made with `glint`.
struct Glinting(bool);

impl DynNode for Glinting {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glint = if self.0 { io.value(1).expect("connected").downcast_ref::<Numbers>().expect("numbers")[0] } else { 0 };
        let given = &io.value(0).expect("connected").downcast_ref::<Lit>().expect("lit").0;
        io.put_value(0, Box::new(Lit(given.iter().map(|n| n + 1000 + glint).collect())));
    }
}

/// The native API and one holding words, of the library.
fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

/// Two members: `a` numbers, `b` those numbers doubled.
struct Duo;

/// The value of a duo's member `K`.
struct Member<const K: usize>(Vec<u32>);

fn member<const K: usize>(category: Category) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Member<K>>().expect("a member").0.clone();
    let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Member::<K>(w.to_vec())) as mr_core::Value;
    Port::of::<Member<K>>("").stored(Stored::new(1, up, down)).category(category)
}

const DUO: &[TypePart] = &[
    TypePart { name: "a", doc: "numbers", needs: &[] },
    TypePart { name: "b", doc: "the numbers doubled", needs: &[] },
];

fn duo_variant(held: u32) -> Port {
    match held {
        1 => member::<0>(Category::new("duo a", "numbers")),
        2 => member::<1>(Category::new("duo b", "the numbers doubled")),
        _ => Port::of::<Duo>("").category(Category::new("duo", "two members")),
    }
}

fn duo(name: &'static str) -> Port {
    Port { name, ..duo_variant(0) }.parts(Parts { parts: DUO, variant: mr_core::variant(duo_variant), stated: &[], members: true, input_knobs: &[] })
}

/// Gives a duo each run, each member where it is held: the counter's numbers, and doubled.
#[derive(Default)]
struct Dueted(u32, Option<usize>, Option<usize>);

impl DynNode for Dueted {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        let a = vec![self.0, 2 * self.0, 7];
        if let Some(b) = self.2 {
            io.put_value(b, Box::new(Member::<1>(a.iter().map(|n| 2 * n).collect())));
        }
        if let Some(at) = self.1 {
            io.put_value(at, Box::new(Member::<0>(a)));
        }
    }
}

/// Per number of its duo's `a`, it plus its `b` plus 1000.
struct Duet(Option<usize>, Option<usize>);

impl DynNode for Duet {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = |at: Option<usize>| io.value(at.expect("held")).expect("given");
        let a = given(self.0).downcast_ref::<Member<0>>().expect("its a").0.clone();
        let b = given(self.1).downcast_ref::<Member<1>>().expect("its b").0.clone();
        io.put_value(0, Box::new(Arc::new(a.iter().zip(b.iter()).map(|(a, b)| a + b + 1000).collect::<Vec<u32>>()) as Numbers));
    }
}

/// Gives member `K` of a duo: the run's number, twice it, seven, each times `K + 1`.
struct Half<const K: usize>(u32);

impl<const K: usize> DynNode for Half<K> {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        let times = K as u32 + 1;
        io.put_value(0, Box::new(Member::<K>(vec![times * self.0, times * 2 * self.0, times * 7])));
    }
}

/// The numbers `now`, then those before, which start as them.
struct Since;

impl DynNode for Since {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = |k: usize| io.value(k).expect("connected").downcast_ref::<Numbers>().expect("numbers").to_vec();
        io.put_value(0, Box::new(Arc::new([given(0), given(1)].concat()) as Numbers));
    }
}

/// The words of what it reads.
struct Seen(Stored);

impl DynNode for Seen {
    fn call(&mut self, _: usize, io: &mut Io) {
        let words = (self.0.upload)(io.value(0).expect("connected"));
        io.put_value(0, Box::new(Arc::new(words) as Numbers));
    }
}

/// Per number, the sum of those it read since it started, each times its knob `scale`.
struct Summed(u32, Vec<u32>);

impl DynNode for Summed {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = io.value(0).expect("connected").downcast_ref::<Numbers>().expect("numbers");
        self.1.resize(given.len(), 0);
        self.1.iter_mut().zip(given.iter()).for_each(|(s, n)| *s = s.wrapping_add(n.wrapping_mul(self.0)));
        io.put_value(0, Box::new(Arc::new(self.1.clone()) as Numbers));
    }

    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.1.clone()]
    }
}

/// Each number plus 1000.
struct Plus;

impl DynNode for Plus {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = io.value(0).expect("connected").downcast_ref::<Numbers>().expect("numbers");
        io.put_value(0, Box::new(Arc::new(given.iter().map(|n| n + 1000).collect::<Vec<u32>>()) as Numbers));
    }
}

/// A planted type of open functions (a function of a number), its empty value giving 0.
type Opened = Arc<dyn Fn(u32) -> u32 + Send + Sync>;

fn opened(name: &'static str) -> Port {
    Port::of::<Opened>(name).empty(mr_core::Empty { native: || Box::new(Arc::new(|_: u32| 0u32) as Opened), code: &[], offers: &[] })
}

/// The count of its runs as its state, in words; its open functions add it.
struct Opens(u32);

impl DynNode for Opens {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.0 += 1;
            return;
        }
        let count = self.0;
        io.put::<Opened>(0, Arc::new(move |x: u32| x + count));
    }
    fn words_version(&self) -> u64 {
        self.0 as u64
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.0]]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0 = words[0][0];
    }
}

/// No input; output `out` of open functions adding the count of its runs.
fn opens_node() -> Component {
    Component {
        outputs: vec![opened("out")],
        functions: vec![
            FnDecl { reads: vec![Read::State], writes: vec![Write::State], apis: vec!["scalar"], pure: false, ..FnDecl::new("tick", Domain::Once) },
            FnDecl { reads: vec![Read::State], writes: vec![Write::Output { port: 0, how: Out::Callable }], apis: vec!["scalar"], ..FnDecl::new("f", Domain::Open) },
        ],
        ..Component::new("Counts its runs; its open functions add the count.", mr_core::node_maker(|_| Box::new(Opens(0))))
    }
}

/// Gives what the open functions it takes give for 7.
struct Asks;

impl DynNode for Asks {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.input::<Opened>(0)(7);
        io.put_value(0, Box::new(Arc::new(vec![v]) as Numbers));
    }
}

/// Input `in` taking open functions, output `out` what they give for 7.
fn asks_node() -> Component {
    Component {
        inputs: vec![opened("in")],
        outputs: vec![numbers("out")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            pure: false,
            ..FnDecl::new("run", Domain::Once)
        }],
        ..Component::new("Asks the open functions it takes.", mr_core::node_maker(|_| Box::new(Asks)))
    }
}

/// One row, as wide as the first of the numbers stating it.
static ROW: mr_core::Shape = mr_core::Shape::new(|w| [w.first().copied().unwrap_or(0), 1]);

/// One row, as wide as the knob `width`.
static WIDTH: mr_core::KnobShape = mr_core::KnobShape::new(|k| [k.get("width") as u32, 1]);

/// Sevens, as many as the grid it writes whole has places.
struct Sevens;

impl DynNode for Sevens {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put_value(0, Box::new(Arc::new(vec![7u32; io.extent[0] as usize]) as Numbers));
    }
}

/// As many numbers as the first of those it reads, each a hundred times that and its place.
struct Row;

impl DynNode for Row {
    fn call(&mut self, _: usize, io: &mut Io) {
        let n = io.input::<Numbers>(0)[0];
        io.put_value(0, Box::new(Arc::new((0..n).map(|k| 100 * n + k).collect::<Vec<u32>>()) as Numbers));
    }
}

/// Each number of its grid plus 1000.
struct Cells;

impl DynNode for Cells {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = io.input::<Numbers>(1);
        io.put_value(0, Box::new(Arc::new(io.indices().map(|k| given[k as usize] + 1000).collect::<Vec<u32>>()) as Numbers));
    }
}

/// A number more each run, each taking a second.
struct Slow(u32);

impl DynNode for Slow {
    fn call(&mut self, _: usize, io: &mut Io) {
        std::thread::sleep(std::time::Duration::from_secs(1));
        self.0 += 1;
        io.put_value(0, Box::new(Arc::new(vec![self.0]) as Numbers));
    }
}

fn library() -> Library {
    let mut lib = bare::library();
    let f = |reads, pure| FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], pure, apis: vec!["scalar"], ..FnDecl::new("f", Domain::Once) };
    let input = || vec![Read::Input { input: 0, how: Access::AtAny }];
    let counter = Component {
        outputs: vec![numbers("numbers")],
        functions: vec![f(vec![], false)],
        ..Component::new("Other numbers each run.", mr_core::node_maker(|_| Box::new(Counter::default())))
    };
    let plus = Component {
        inputs: vec![numbers("numbers")],
        outputs: vec![numbers("more")],
        functions: vec![f(input(), true)],
        ..Component::new("Each number plus 1000.", mr_core::node_maker(|_| Box::new(Plus)))
    };
    let slow = Component {
        outputs: vec![numbers("numbers")],
        functions: vec![f(vec![], false)],
        ..Component::new("A number more each run, a second a run.", mr_core::node_maker(|_| Box::new(Slow(0))))
    };
    let ending = Component { new: mr_core::node_maker(|_| Box::new(Ending(Counter::default()))), ..counter.clone() };
    let failing = Component {
        knobs: vec![mr_core::KnobDecl { name: "made", default: Some(1.0), doc: "0: a panic on a far side", ..Default::default() }],
        new: mr_core::node_maker(|k| {
            assert!(k.get("made") > 0.0 || env::var(CHILD).is_err(), "planted: not made");
            Box::new(Failing(Counter::default()))
        }),
        ..counter.clone()
    };
    let elsewhere = Component { new: mr_core::node_maker(|_| Box::new(elsewhere())), ..counter.clone() };
    // A type with no stored form.
    let loose = Component { outputs: vec![Port::of::<Vec<f32>>("loose")], ..counter.clone() };
    let tight = Component { inputs: vec![Port::of::<Vec<f32>>("loose")], ..plus.clone() };
    // The counter said pure: skipped where what did not change is.
    let still = Component { functions: vec![f(vec![], true)], ..counter.clone() };
    let paired = Component {
        outputs: vec![pairs("pairs").gives("twice")],
        ..Component::new("Pairs, other each run.", mr_core::node_maker(|k| Box::new(Pairs(0, k.output_holds(0, "twice")))))
    };
    let narrow = Component {
        inputs: vec![pairs("pairs")],
        ..Component::new("The pairs' numbers plus 1000.", mr_core::node_maker(|_| Box::new(PlusPairs(false))))
    };
    let wide = Component {
        inputs: vec![pairs("pairs").reads("twice")],
        ..Component::new("The pairs' numbers plus 1000, then doubled.", mr_core::node_maker(|_| Box::new(PlusPairs(true))))
    };
    let (paired, narrow, wide) = (Component { functions: counter.functions.clone(), ..paired }, Component { outputs: plus.outputs.clone(), functions: plus.functions.clone(), ..narrow }, Component { outputs: plus.outputs.clone(), functions: plus.functions.clone(), ..wide });
    let view = mr_parts::planted::sight::sight("view", apis().0, apis().1);
    let dull = Component {
        inputs: vec![numbers("numbers"), view.clone()],
        outputs: vec![lit("lit")],
        functions: vec![f(input(), true)],
        ..Component::new("Each number and its view's precision.", mr_core::node_maker(|k| Box::new(Dull(k.recompiled("precision").unwrap_or(0.0) as u32))))
    };
    let glinting = Component {
        inputs: vec![lit("lit"), numbers("glints").only_with(GLINT), view.clone().reads(GLINT.name)],
        outputs: vec![lit("more")],
        functions: vec![f(vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }], true)],
        ..Component::new("Each number plus 1000, and with glint its glints.", mr_core::node_maker(|k| Box::new(Glinting(k.with(GLINT.name)))))
    };
    let shining = Component {
        inputs: vec![numbers("numbers"), numbers("glow").only_with(SHINE), view.reads(SHINE.name)],
        outputs: plus.outputs.clone(),
        functions: vec![f(vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }], true)],
        ..Component::new("Each number plus 1000, and with shine its glow.", mr_core::node_maker(|k| Box::new(Shining(k.with(SHINE.name)))))
    };
    // Plus over the items of a piece, on a work group.
    let items = FnDecl { domain: Domain::Items { input: 0 }, ..f(vec![Read::Input { input: 0, how: Access::AtOwn }], true) };
    let piecewise = Component { functions: vec![items], ..plus.clone() };
    // Each number plus 1000, reading the frame's number of camera data (and nothing of it).
    let camera = mr_core::input::stored_type(&lib, "camera data").expect("camera data");
    let frame = mr_parts::frame_numbers().into_iter().find(|f| f.ty == camera.ty).expect("its frame's number").part;
    let framed = Component {
        inputs: vec![numbers("numbers"), Port { name: "camera", ..camera }.reads(frame)],
        functions: vec![f(vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }], true)],
        ..plus.clone()
    };
    let passing = Component { inputs: vec![numbers("numbers").asynchronous()], ..plus.clone() };
    let half_a = Component {
        outputs: vec![Port { name: "half", ..duo_variant(1) }],
        new: mr_core::node_maker(|_| Box::new(Half::<0>(0))),
        ..counter.clone()
    };
    let half_b = Component {
        outputs: vec![Port { name: "half", ..duo_variant(2) }],
        new: mr_core::node_maker(|_| Box::new(Half::<1>(0))),
        ..counter.clone()
    };
    let since = Component {
        inputs: vec![numbers("now"), numbers("before").starts_as("now")],
        functions: vec![f(vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }], true)],
        new: mr_core::node_maker(|_| Box::new(Since)),
        ..plus.clone()
    };
    // The words of the camera data it reads.
    let camera = mr_core::input::stored_type(&lib, "camera data").expect("camera data");
    let stored = camera.stored.expect("a stored form");
    let seen = Component {
        inputs: vec![Port { name: "camera", ..camera }],
        new: mr_core::node_maker(move |_| Box::new(Seen(stored))),
        ..plus.clone()
    };
    let sums = vec![Read::Input { input: 0, how: Access::AtAny }, Read::State];
    let summed = Component {
        functions: vec![FnDecl { writes: vec![Write::State, Write::Output { port: 0, how: Out::One }], apis: vec!["scalar", apis().1], ..f(sums, false) }],
        // Never run here: it gives its nodes the knobs of a node on a device.
        code: vec![(apis().1, "fn $self.f() {}")],
        knobs: vec![mr_core::KnobDecl { name: "scale", default: Some(1.0), ..Default::default() }],
        new: mr_core::node_maker(|k| Box::new(Summed(k.get("scale") as u32, vec![]))),
        ..plus.clone()
    };
    let dueted = Component {
        outputs: vec![duo("duo").gives("a").gives("b")],
        ..Component::new("A duo, other each run.", mr_core::node_maker(|k| Box::new(Dueted(0, k.member_out(0, "a"), k.member_out(0, "b")))))
    };
    let dueted = Component { functions: counter.functions.clone(), ..dueted };
    let duet = Component {
        inputs: vec![duo("duo").reads("a").reads("b")],
        outputs: plus.outputs.clone(),
        functions: plus.functions.clone(),
        ..Component::new("Its duo's members added, plus 1000.", mr_core::node_maker(|k| Box::new(Duet(k.member_in(0, "a"), k.member_in(0, "b")))))
    };
    // A row as wide as `size` says: its writer states the grid, or states none; and read at each
    // place of the grid `size` states.
    let across = mr_core::GridSize::Extent { input: 0, shape: &ROW };
    let rowed = Component {
        inputs: vec![numbers("size")],
        functions: vec![FnDecl { writes: vec![Write::Output { port: 0, how: Out::Whole(across) }], ..f(input(), true) }],
        ..Component::new("A row as wide as its size.", mr_core::node_maker(|_| Box::new(Row)))
    };
    let rowed = Component { outputs: plus.outputs.clone(), ..rowed };
    let sevens = Component {
        inputs: vec![],
        functions: vec![FnDecl { writes: vec![Write::Output { port: 0, how: Out::Whole(mr_core::GridSize::Knobs(&WIDTH)) }], ..f(vec![], true) }],
        knobs: vec![mr_core::KnobDecl { name: "width", default: Some(1.0), ..Default::default() }],
        new: mr_core::node_maker(|_| Box::new(Sevens)),
        ..rowed.clone()
    };
    let spread = Component { functions: vec![f(input(), true)], ..rowed.clone() };
    let cells = Component {
        inputs: vec![numbers("size"), numbers("numbers")],
        functions: vec![FnDecl { domain: Domain::Grid(across), ..f(vec![Read::Input { input: 1, how: Access::AtOwn }], true) }],
        new: mr_core::node_maker(|_| Box::new(Cells)),
        ..plus.clone()
    };
    lib.components_mut().extend([
        ("sevens", mr_core::component_maker(move || sevens.clone())),
        ("rowed", mr_core::component_maker(move || rowed.clone())),
        ("spread", mr_core::component_maker(move || spread.clone())),
        ("cells", mr_core::component_maker(move || cells.clone())),
        ("dueted", mr_core::component_maker(move || dueted.clone())),
        ("passing", mr_core::component_maker(move || passing.clone())),
        ("summed", mr_core::component_maker(move || summed.clone())),
        ("duet", mr_core::component_maker(move || duet.clone())),
        ("half_a", mr_core::component_maker(move || half_a.clone())),
        ("half_b", mr_core::component_maker(move || half_b.clone())),
        ("since", mr_core::component_maker(move || since.clone())),
        ("dull", mr_core::component_maker(move || dull.clone())),
        ("glinting", mr_core::component_maker(move || glinting.clone())),
        ("seen", mr_core::component_maker(move || seen.clone())),
        ("framed", mr_core::component_maker(move || framed.clone())),
        ("piecewise", mr_core::component_maker(move || piecewise.clone())),
        ("shining", mr_core::component_maker(move || shining.clone())),
        ("paired", mr_core::component_maker(move || paired.clone())),
        ("narrow", mr_core::component_maker(move || narrow.clone())),
        ("wide", mr_core::component_maker(move || wide.clone())),
        ("counter", mr_core::component_maker(move || counter.clone())),
        ("still", mr_core::component_maker(move || still.clone())),
        ("ending", mr_core::component_maker(move || ending.clone())),
        ("failing", mr_core::component_maker(move || failing.clone())),
        ("plus", mr_core::component_maker(move || plus.clone())),
        ("loose", mr_core::component_maker(move || loose.clone())),
        ("tight", mr_core::component_maker(move || tight.clone())),
        ("far_view", mr_core::component_maker(far_view)),
        ("slow", mr_core::component_maker(move || slow.clone())),
        ("opens", mr_core::component_maker(opens_node)),
        ("asks", mr_core::component_maker(asks_node)),
        ("rays_kept", mr_core::component_maker(rays_kept)),
        ("rays_ending", mr_core::component_maker(rays_ending)),
        ("elsewhere", mr_core::component_maker(move || elsewhere.clone())),
    ]);
    let planted = ["sevens", "rowed", "spread", "cells", "passing", "summed", "dueted", "duet", "half_a", "half_b", "since", "seen", "dull", "glinting", "framed", "piecewise", "shining", "paired", "narrow", "wide", "counter", "still", "ending", "failing", "plus", "loose", "tight", "far_view", "rays_kept", "rays_ending", "elsewhere", "opens", "asks", "slow", bare::ABOVE, bare::HALVED];
    derived(lib, &planted)
}

/// `lib` with the code of its components `names`, planted in this file, as a build would derive
/// it of the file: each its own part, the file's and the core: a component whose code is not
/// known stands on no far machine.
fn derived(mut lib: Library, names: &[&str]) -> Library {
    let code = lib.code_mut();
    code.parts.push(("tests/far.rs".into(), "0".into()));
    for (k, name) in names.iter().enumerate() {
        let part = format!("tests/far.rs {name}");
        code.parts.push((part.clone(), (k + 1).to_string()));
        code.runs.push((name.to_string(), vec![part, "mr-core".into(), "tests/far.rs".into()]));
    }
    lib
}

/// Gives the rays it reads, through their stored form.
struct RaysKept(Stored);

impl DynNode for RaysKept {
    fn call(&mut self, _: usize, io: &mut Io) {
        let words = (self.0.upload)(io.value(0).expect("rays"));
        io.put_value(0, (self.0.download)(&words, None, self.0.held));
    }
}

/// [`RaysKept`], the far side it runs on ended as it is to give its third.
struct RaysEnding(RaysKept, u32);

impl DynNode for RaysEnding {
    fn call(&mut self, f: usize, io: &mut Io) {
        self.1 += 1;
        ends_at(self.1);
        self.0.call(f, io);
    }
}

fn rays_ending() -> Component {
    let stored = rays().stored.expect("a stored form");
    Component { new: mr_core::node_maker(move |_| Box::new(RaysEnding(RaysKept(stored), 0))), ..rays_kept() }
}

/// The port of the rays the library's camera probe gives.
fn rays() -> Port {
    let probe = mr_parts::library().component("ray_probe").expect("the camera probe");
    Port { name: "rays", ..probe.outputs[0].clone() }
}

fn rays_kept() -> Component {
    let stored = rays().stored.expect("a stored form");
    let reads = vec![Read::Input { input: 0, how: Access::AtAny }];
    Component {
        inputs: vec![rays()],
        outputs: vec![rays()],
        functions: vec![FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], apis: vec!["scalar"], ..FnDecl::new("f", Domain::Once) }],
        ..Component::new("The rays it reads.", mr_core::node_maker(move |_| Box::new(RaysKept(stored))))
    }
}

/// A view made on machine `machine` (`None`: this one), the camera of the library's `cam` over
/// it and its rays probed there, read here; `settings` given.
fn rays_program(machine: Option<&str>, settings: &[&str]) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let mut there = s.unit(&["cpu"]).named("there");
    if let Some(m) = machine {
        there = there.on_machine(m);
    }
    let view = s.node("far_view").named("given").within(there);
    let cam = s.node("pinhole_camera").named("cam").within(there);
    cam.read("view", view.out("view"));
    let probe = s.node("ray_probe").named("probe").within(there);
    probe.read("camera", cam.out("camera"));
    probe.read("view", view.out("view"));
    let kept = s.node("rays_kept").named("kept");
    kept.read("rays", probe.out("rays"));
    s.output(kept.out("rays")).named("o");
    let mut a = s.assembled(library()).unwrap_or_else(|e| panic!("{e}"));
    let settings = mr_core::structure::Settings::parse(settings.iter().copied()).unwrap();
    mr_parts::set(&mut a, &settings).unwrap_or_else(|e| panic!("{e}"));
    a
}

/// The counter on a unit of machine `machine` (`None`: this one), read by `plus` here, whose
/// numbers are the output; `source` and `reader` the components.
fn program(machine: Option<&str>, source: &str, reader: &str) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let mut there = s.unit(&["cpu"]).named("there");
    if let Some(m) = machine {
        there = there.on_machine(m);
    }
    let counted = s.node(source).named("counted").within(there);
    let port = match source {
        "loose" => "loose",
        "paired" => "pairs",
        "dueted" => "duo",
        _ => "numbers",
    };
    let more = s.node(reader).named("more");
    more.read(port, counted.out(port));
    s.output(more.out("more")).named("o");
    // What a program requests of the system is asked by a view, read by nothing.
    s.input("Vec<Sight<0>>").named("asks");
    s.assembled(library()).unwrap_or_else(|e| panic!("{e}"))
}

/// A program by name with a node on machine `machine`, which names a unit here its fallback
/// (`None`: all of it here); one output. `counter`, `ending` and `elsewhere`: that component there, what it gives
/// plus 1000, then summed here, then a counter here and the numbers that gave the run before.
/// `slow`: a counter here, then that there read at its own pace; `both`: that counter there too.
/// `mixed`: a counter here and one there, joined, read at its own pace. `input`: the words of an
/// input given there, read at its own pace. `rays`: a camera's rays made on a device here, passed
/// on there.
fn resting(case: &str, machine: Option<&str>) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let mut there = s.unit(&["cpu"]).named("there");
    let spare = s.unit(&["cpu"]).named("spare");
    if let Some(m) = machine {
        let m = m.trim_end_matches("-b");
        there = there.on_machine(m);
        s.fallback(m, spare);
    }
    let paced = |out: mr_core::structure::Output| {
        let lazy = s.node("passing").named("lazy");
        lazy.read("numbers", out).asynchronous();
        lazy.out("more")
    };
    // The numbers of the one, then those of the other.
    let joined = |name: &str, one: mr_core::structure::Output, other: mr_core::structure::Output| {
        let both = s.node("since").named(name);
        both.read("now", one);
        both.read("before", other);
        both.out("more")
    };
    let shown = match case {
        "counter" | "ending" | "elsewhere" => {
            let counted = s.node(case).named("counted").within(there).out("numbers");
            let read = |component: &str| {
                let read = s.node(component).named(component);
                read.read("numbers", counted.clone());
                read.out("more")
            };
            let own = s.node("counter").named("own").out("numbers");
            let held = s.node("since").named("held");
            held.read("now", own.clone());
            held.read("before", own).late();
            joined("all", joined("made", read("plus"), read("summed")), held.out("more"))
        }
        "slow" | "both" => {
            let own = s.node("counter").named("own");
            let own = if case == "both" { own.within(there) } else { own };
            joined("both", own.out("numbers"), paced(s.node("slow").named("slow").within(there).out("numbers")))
        }
        "mixed" => {
            let own = s.node("counter").named("own").out("numbers");
            paced(joined("both", own, s.node("counter").named("counted").within(there).out("numbers")))
        }
        // A counter there summed on another machine, naming the same fallback.
        "two" => {
            let mut other = s.unit(&["cpu"]).named("other");
            if let Some(m) = machine {
                let m = format!("{}-b", m.trim_end_matches("-b"));
                other = other.on_machine(&m);
                s.fallback(&m, spare);
            }
            let summed = s.node("summed").named("summed").within(other);
            summed.read("numbers", s.node("counter").named("counted").within(there).out("numbers"));
            let more = s.node("plus").named("more");
            more.read("numbers", summed.out("more"));
            more.out("more")
        }
        "input" => {
            let seen = s.node("seen").named("seen").within(there);
            seen.read("camera", s.input("camera data").named("cam").field("x", 2.0));
            paced(seen.out("more"))
        }
        "rays" => {
            let device = s.unit(&["gpu"]).named("device");
            let view = s.node("far_view").named("given");
            let cam = s.node("pinhole_camera").named("cam").within(device);
            cam.read("view", view.out("view"));
            let probe = s.node("ray_probe").named("probe").within(device);
            probe.read("camera", cam.out("camera"));
            probe.read("view", view.out("view"));
            let passed = s.node("rays_ending").named("passed").within(there);
            passed.read("rays", probe.out("rays"));
            let kept = s.node("rays_kept").named("kept");
            kept.read("rays", passed.out("rays"));
            kept.out("rays")
        }
        _ => panic!("no program `{case}`"),
    };
    s.output(shown).named("o");
    s.assembled(library()).unwrap_or_else(|e| panic!("{e}"))
}

/// The counter on a unit of machine `machine`, as node `far`, read here with the glow of another
/// counter where the view `v` requests `shine` (off, and switchable).
fn switched(machine: &str, far: &str) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let there = s.unit(&["cpu"]).named("there").on_machine(machine);
    let counted = s.node("counter").named(far).within(there);
    let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
    let more = s.node("shining").named("more");
    more.read("numbers", counted.out("numbers"));
    more.read("glow", s.node("counter").named("glowing").out("numbers"));
    more.read("view", v);
    s.output(more.out("more")).named("o");
    s.assembled(library()).unwrap_or_else(|e| panic!("{e}"))
}

/// The counter, `split`, plus over the pieces on a work group of two units, `join`, all on
/// machine `machine` (`None`: this one), read by `plus` here.
fn grouped(machine: Option<&str>) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let unit = |name: &str| {
        let u = s.unit(&["cpu"]).named(name);
        machine.map_or(u, |m| u.on_machine(m))
    };
    let (there, a, b) = (unit("there"), unit("a").cores(1), unit("b").cores(1));
    let all = s.work_group(&[a, b]).named("all");
    let counted = s.node("counter").named("counted").within(there);
    let cut = s.node("split").named("cut").within(there);
    cut.read("whole", counted.out("numbers"));
    let pieces = s.node("piecewise").named("pieces").within(all);
    pieces.read("numbers", cut.out("pieces"));
    let joined = s.node("join").named("joined").within(there);
    joined.read("pieces", pieces.out("more"));
    let more = s.node("plus").named("more");
    more.read("numbers", joined.out("whole"));
    s.output(more.out("more")).named("o");
    s.assembled(library()).unwrap_or_else(|e| panic!("{e}"))
}

/// A program by name, some of its nodes on machines `far-CASE-a` and `far-CASE-b` where `far`,
/// else all on units here.
fn crossing(case: &str, far: bool) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let unit = |name: &str| {
        let u = s.unit(&["cpu"]).named(name);
        if far { u.on_machine(&format!("far-{case}-{name}")) } else { u }
    };
    let a = unit("a");
    let counted = || s.node("counter").named("counted").out("numbers");
    let plus = |name: &str| s.node("plus").named(name);
    // What `there` gives, read here, by a node of a name.
    let read_here_as = |name: &str, out: mr_core::structure::Output| {
        let more = plus(name);
        more.read("numbers", out);
        s.output(more.out("more")).named("o");
    };
    let read_here = |out: mr_core::structure::Output| read_here_as("more", out);
    // `out`, then the numbers of a counter there.
    let beside = |out: mr_core::structure::Output| {
        let both = s.node("since").named("both");
        both.read("now", out);
        both.read("before", s.node("counter").named("beside").within(a).out("numbers"));
        s.output(both.out("more")).named("o");
    };
    match case {
        "value" | "late" | "gated" => {
            let there = plus("there").within(a);
            let edge = there.read("numbers", counted());
            match case {
                "late" => _ = edge.late(),
                "gated" => _ = edge.gate(mr_core::structure::Gate::default().knob("latency", 1.0)),
                _ => {}
            }
            read_here(there.out("more"));
        }
        // One output read there twice, once late: two values in one run.
        "both" => {
            let counted = counted();
            for (name, late) in [("now", false), ("before", true)] {
                let there = plus(name).within(a);
                let edge = there.read("numbers", counted.clone());
                if late {
                    edge.late();
                }
                s.output(there.out("more")).named(name);
            }
        }
        "input" => {
            let there = s.node("seen").named("there").within(a);
            there.read("camera", s.input("camera data").named("cam").field("x", 2.0));
            read_here(there.out("more"));
        }
        "parts" => {
            let there = s.node("wide").named("there").within(a);
            there.read("pairs", s.node("paired").named("counted").out("pairs"));
            read_here(there.out("more"));
        }
        "members" => {
            let there = s.node("duet").named("there").within(a);
            there.read("duo", s.node("dueted").named("counted").out("duo"));
            read_here(there.out("more"));
        }
        // A group read whole there: of values made here, or one of them made there too.
        "group" | "mixed" => {
            let (one, other) = (s.node("half_a").named("one"), s.node("half_b").named("other"));
            let one = if case == "mixed" { one.within(a) } else { one };
            let both = s.group("duo").named("both").member("a", one.out("half")).member("b", other.out("half"));
            let there = s.node("duet").named("there").within(a);
            there.read("duo", both);
            read_here(there.out("more"));
        }
        // A late value that starts as another input: one entering too, or one made there.
        "started" | "started_there" => {
            let now = s.node("counter").named("now");
            let now = if case == "started_there" { now.within(a) } else { now };
            let there = s.node("since").named("there").within(a);
            there.read("now", now.out("numbers"));
            there.read("before", counted()).late();
            read_here(there.out("more"));
        }
        // One machine's value read by two nodes of another, each an output of the program.
        "between" => {
            let counted = s.node("counter").named("counted").within(a).out("numbers");
            let b = unit("b");
            for name in ["left", "right"] {
                let there = plus(name).within(b);
                there.read("numbers", counted.clone());
                s.output(there.out("more")).named(name);
            }
        }
        "output" => {
            let counted = s.node("counter").named("counted").within(a).out("numbers");
            s.output(counted.clone()).named("counts");
            read_here(counted);
        }
        "loose" => {
            let there = s.node("tight").named("there").within(a);
            there.read("loose", s.node("loose").named("counted").out("loose"));
            read_here(there.out("more"));
        }
        // A feature requested here of a node there, off until switched.
        "requested" => {
            let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
            let there = s.node("shining").named("there").within(a);
            there.read("numbers", counted());
            there.read("glow", s.node("counter").named("glowing").out("numbers"));
            there.read("view", v);
            read_here(there.out("more"));
        }
        // The glow made there too, asked of it only while the feature is on.
        "asked" => {
            let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
            let more = s.node("shining").named("more");
            more.read("numbers", s.node("counter").named("counted").within(a).out("numbers"));
            more.read("glow", s.node("counter").named("glowing").within(a).out("numbers"));
            more.read("view", v);
            s.output(more.out("more")).named("o");
        }
        // Sums of what the feature changes, of values made here and summed there (beside a
        // counter there), or made there and summed here.
        "summed_there" | "summed_here" | "knob_kept" => {
            let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
            let (made, kept) = (s.node("shining").named("made"), s.node("summed").named("kept"));
            let (made, kept) = if case != "summed_here" { (made, kept.within(a)) } else { (made.within(a), kept) };
            made.read("numbers", counted());
            made.read("glow", s.node("counter").named("glowing").out("numbers"));
            made.read("view", v);
            kept.read("numbers", made.out("more"));
            match case {
                "summed_here" => _ = s.output(kept.out("more")).named("o"),
                _ => beside(kept.out("more")),
            }
        }
        // Sums there of what the feature changes, made here in a section of its own.
        "summed_later" => {
            let v = s.input("Vec<Sight<0>>").named("v").field("shine", 0).field("switchable.shine", 1);
            let (made, counted) = (s.node("shining").named("made"), counted());
            made.read("numbers", counted.clone());
            made.read("glow", counted);
            made.read("view", v);
            let passed = s.node("passing").named("passed");
            passed.read("numbers", made.out("more")).asynchronous();
            let kept = s.node("summed").named("kept").within(a);
            kept.read("numbers", passed.out("more"));
            beside(kept.out("more"));
        }
        // Sums there of a counter here, read as it is or late.
        "entering" | "entering_late" | "started_over" => {
            let kept = s.node("summed").named("kept").within(a);
            let edge = kept.read("numbers", counted());
            if case == "entering_late" {
                edge.late();
            }
            beside(kept.out("more"));
        }
        // Sums there of an input's words, through a node there or here.
        "knob" | "knob_through" => {
            let seen = s.node("seen").named("seen");
            let seen = if case == "knob" { seen.within(a) } else { seen };
            seen.read("camera", s.input("camera data").named("cam").field("x", 2.0));
            let kept = s.node("summed").named("kept").within(a);
            kept.read("numbers", seen.out("more"));
            beside(kept.out("more"));
        }
        // What is made there read at its own pace.
        "knob_paced" => {
            let more = s.node("passing").named("more");
            let kept = s.node("summed").named("kept").within(a);
            kept.read("numbers", counted());
            more.read("numbers", kept.out("more")).asynchronous();
            s.output(more.out("more")).named("o");
        }
        // A feature the reader here brings, which the node there, fed by the same view, has not.
        "brought" => {
            let v = s.input("Vec<Sight<0>>").named("v").field("glint", 1).field("precision", 12);
            let there = s.node("dull").named("there").within(a);
            there.read("numbers", counted());
            there.read("view", v);
            let more = s.node("glinting").named("more");
            more.read("lit", there.out("lit"));
            more.read("glints", s.node("counter").named("glints").out("numbers"));
            more.read("view", v);
            s.output(more.out("more")).named("o");
        }
        // A colour far above full white made here, halved there, its view asking headroom 2.
        "bright" => {
            let f = bare::found();
            let view = s.input(&f.input).named("view").field("w", 8).field("h", 4).field(f.knob, 2);
            let made = s.node(bare::ABOVE).named("made");
            made.read("view", view);
            let there = s.node(bare::HALVED).named("there").within(a);
            there.read("view", view);
            there.read("colour", made.out("colour"));
            s.output(there.out("colour")).named("o");
        }
        // Back in the run it was made in.
        // Open functions made here called there, made there called here, made on one far machine
        // called on another; and over a late edge.
        "opens_here" | "opens_there" | "opens_across" | "opens_late" => {
            let (opens, asks) = (s.node("opens").named("opens"), s.node("asks").named("asks"));
            let (opens, asks) = match case {
                "opens_there" => (opens.within(a), asks),
                "opens_across" => (opens.within(a), asks.within(unit("b"))),
                _ => (opens, asks.within(a)),
            };
            let edge = asks.read("in", opens.out("out"));
            if case == "opens_late" {
                edge.late();
            }
            s.output(asks.out("out")).named("o");
        }
        // Open functions entering or leaving a far run that is part of a producer: what is made
        // of them read at its own pace.
        "opens_here_paced" | "opens_there_paced" => {
            let (opens, asks) = (s.node("opens").named("opens"), s.node("asks").named("asks"));
            let (opens, asks) = if case == "opens_here_paced" { (opens, asks.within(a)) } else { (opens.within(a), asks) };
            asks.read("in", opens.out("out"));
            let more = s.node("passing").named("more");
            more.read("numbers", asks.out("out")).asynchronous();
            s.output(more.out("more")).named("o");
        }
        // One node there reading another there at its own pace: two sections of one machine.
        "apart" => {
            let there = s.node("passing").named("there").within(a);
            there.read("numbers", s.node("counter").named("counted").within(a).out("numbers")).asynchronous();
            read_here(there.out("more"));
        }
        // A row another width each run, read late there at each place of the grid the same width
        // states: its writer here states no grid, or that one; or read so on another machine
        // than it is made on; or the width made there, the writer stating none.
        "grid_in" | "grid_in_stated" | "grid_between" | "grid_in_sized_there" => {
            let size = s.node("counter").named("size");
            let size = if case == "grid_in_sized_there" { size.within(a) } else { size };
            let row = s.node(if matches!(case, "grid_in" | "grid_in_sized_there") { "spread" } else { "rowed" }).named("row");
            let row = if case == "grid_between" { row.within(unit("b")) } else { row };
            row.read("size", if case == "grid_in_sized_there" { counted() } else { size.out("numbers") });
            let there = s.node("cells").named("there").within(a);
            there.read("size", size.out("numbers"));
            there.read("numbers", row.out("more")).late();
            read_here(there.out("more"));
        }
        // The row made there and read late here, its width made here or there.
        // Or as wide as a knob of its node there says.
        "grid_out_by_knob" => {
            let more = plus("more");
            more.read("numbers", s.node("sevens").named("row").within(a).out("more")).late();
            s.output(more.out("more")).named("o");
        }
        // Or what is made of it there again.
        "grid_out" | "grid_out_sized_there" | "grid_out_waited_for" => {
            let size = s.node("counter").named("size");
            let size = if case == "grid_out" { size } else { size.within(a) };
            let row = s.node("rowed").named("row").within(a);
            row.read("size", size.out("numbers"));
            let more = plus("more");
            more.read("numbers", row.out("more")).late();
            if case != "grid_out_waited_for" {
                s.output(more.out("more")).named("o");
            } else {
                let back = s.node("since").named("back").within(a);
                back.read("now", more.out("more"));
                back.read("before", size.out("numbers"));
                read_here_as("last", back.out("more"));
            }
        }
        // An edge between two nodes there, observed; and late too.
        "observed" | "observed_late" => {
            let mid = plus("mid").within(a);
            mid.read("numbers", counted());
            let there = plus("there").within(a);
            let edge = there.read("numbers", mid.out("more")).observe("seen");
            if case == "observed_late" {
                edge.late();
            }
            read_here(there.out("more"));
        }
        // A quick node there read in every run, beside a slow one there read at its own pace.
        "paced" => {
            read_here(s.node("counter").named("quick").within(a).out("numbers"));
            let lazy = s.node("passing").named("lazy");
            lazy.read("numbers", s.node("slow").named("slow").within(a).out("numbers")).asynchronous();
            s.output(lazy.out("more")).named("late");
        }
        // What a node there gives, read here, and what is made of it read there again: by a node
        // reading the first one too, so of its section, or by one apart from it.
        "again" | "again_late" | "again_apart" => {
            let there = plus("there").within(a);
            there.read("numbers", counted());
            let here = plus("here");
            here.read("numbers", there.out("more"));
            let back = if case == "again_apart" { plus("back") } else { s.node("since").named("back") }.within(a);
            let edge = back.read(if case == "again_apart" { "numbers" } else { "now" }, here.out("more"));
            if case == "again_late" {
                edge.late();
            }
            if case != "again_apart" {
                back.read("before", there.out("more"));
            }
            read_here(back.out("more"));
        }
        _ => panic!("no program `{case}`"),
    }
    s.assembled(library()).unwrap_or_else(|e| panic!("{e}"))
}

/// [`crossing`] `case` with its nodes on `machines` (`a`, `b`), each served by a process of its
/// own, gives in each of `runs` runs what it gives with all of them here: every output's words,
/// per run, `set` done to both before each; and names every
/// input to be given again that that names.
fn alike(case: &str, machines: &[&str], runs: u32, mut set: impl FnMut(u32, &mut Program)) -> Vec<Vec<(String, Vec<u32>)>> {
    let mut one = waited(&crossing(case, false)).unwrap();
    let sides: Vec<FarSide> = machines.iter().map(|m| {
        let machine = format!("far-{case}-{m}");
        let side = start_built(&machine, "k", &format!("crossing {case}"));
        far::reach(&machine, side.1, key("k"));
        side
    }).collect();
    let mut two = waited(&crossing(case, true)).unwrap_or_else(|e| panic!("{case}: {e}"));
    let next = |p: &mut Program| -> Vec<(String, Vec<u32>)> {
        let given = p.next_stored().unwrap_or_else(|f| panic!("{case}: {f}"));
        given.into_iter().map(|(name, words, _)| (name, words.to_vec())).collect()
    };
    let all = (1..=runs).map(|run| {
        [&mut one, &mut two].into_iter().for_each(|p| set(run, p));
        let (a, b) = (next(&mut one), next(&mut two));
        assert_eq!(a, b, "{case}, run {run}");
        // An input entering the machine may be named beside those filling what started over.
        let (a_again, b_again) = (one.restarted(), two.restarted());
        assert!(a_again.iter().all(|i| b_again.contains(i)), "{case}, run {run}: to be given again {a_again:?}, not {b_again:?}");
        a
    });
    let all = all.collect();
    drop(sides);
    all
}

/// [`compile`], every build waited for, so that what is handed takes over at once, and what is
/// read at its own pace run after each run, so that two alike give alike.
fn waited(a: &mr_core::structure::Assembled) -> Result<Program, String> {
    let options = Options { builds: mr_core::Builds::Wait, deterministic: true, ..Options::default() };
    Program::compile_with(&a.structure, &a.library, options).map_err(|e| format!("{e:?}"))
}

fn compile(a: &mr_core::structure::Assembled) -> Result<Program, String> {
    Program::compile_with(&a.structure, &a.library, Options::default()).map_err(|e| format!("{e:?}"))
}

/// Serves as the far machine named by [`CHILD`], when this test binary is run again as one.
#[test]
fn child() {
    let Ok(machine) = env::var(CHILD) else { return };
    let key = Key::from_env(KEY).unwrap();
    let built = env::var(BUILT).unwrap_or_else(|_| "counter plus".into());
    let older = env::var(OLDER).ok();
    let build = move || {
        let mut built = match built.split_once(' ').filter(|_| !built.starts_with("rays")) {
            Some(("crossing", case)) => crossing(case, true),
            Some(("resting", case)) => resting(case, Some(&machine)),
            Some((source, reader)) => program(Some(&machine), source, reader),
            None if built == "grouped" => grouped(Some(&machine)),
            None if built.starts_with("rays") => {
                let settings: Vec<&str> = built.split(',').skip(1).collect();
                rays_program(Some(&machine), &settings)
            }
            None => switched(&machine, "counted"),
        };
        // Built of an older source: that part's code another.
        let code = built.library.code_mut();
        code.parts.iter_mut().filter(|(p, _)| older.as_deref() == Some(p.as_str())).for_each(|(_, d)| *d = "older".into());
        Ok(built)
    };
    far::serve(None, key, build, compile).unwrap();
}

/// A far side started, serving machine `machine` with the key `key`; ended when dropped.
struct FarSide(Child, SocketAddr);

impl Drop for FarSide {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(machine: &str, key: &str) -> FarSide {
    start_built(machine, key, "counter plus")
}

/// A far side serving a program of the components `built` names (a source, a space, a reader;
/// one word: [`switched`]).
fn start_built(machine: &str, key: &str, built: &str) -> FarSide {
    start_older(machine, key, built, None)
}

/// [`start_built`], its build differing in the code of part `older` where one is named.
fn start_older(machine: &str, key: &str, built: &str, older: Option<&str>) -> FarSide {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", mr_testing::test_name(module_path!(), "child").as_str(), "--nocapture", "--test-threads=1"]);
    command.env(CHILD, machine).env(KEY, key).env(BUILT, built).stdout(Stdio::piped());
    if let Some(older) = older {
        command.env(OLDER, older);
    }
    listening(command.spawn().unwrap())
}

/// The far side `child`, once it says where it listens.
fn listening(mut child: Child) -> FarSide {
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    // The harness may say the test's name first, on the same line.
    let said = lines.map_while(Result::ok).find_map(|l| Some(l.split_once("far machine listening on ")?.1.to_string()));
    let address = said.expect("the far side says where it listens").parse().unwrap();
    FarSide(child, address)
}

fn key(text: &str) -> Key {
    // A file of its own per call: tests running at once each write, read and remove theirs.
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = env::temp_dir().join(format!("mr-far-key-{}-{call}-{text}", std::process::id()));
    std::fs::write(&path, format!("{text}\n")).unwrap();
    let key = Key::from_file(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    key
}

fn values(p: &mut Program) -> Result<Vec<u32>, String> {
    Ok(p.next_stored().map_err(|f| f.to_string())?.remove(0).1.to_vec())
}

#[test]
fn a_node_on_a_far_machine_gives_what_it_gives_here_and_its_death_is_reported() {
    let here = program(None, "counter", "plus");
    let mut one = compile(&here).unwrap();
    let side = start("far-values", "the key of far-values");
    far::reach("far-values", side.1, key("the key of far-values"));
    let mut two = compile(&program(Some("far-values"), "counter", "plus")).unwrap();
    let shown = two.edges().iter().find(|e| e.edge == "counted.numbers -> more.numbers").expect("shown").clone();
    assert_eq!(shown.gates, ["far end on machine `far-values`"], "{shown:?}");
    for run in 1..=3 {
        let (a, b) = (values(&mut one).unwrap(), values(&mut two).unwrap());
        assert_eq!(a, [1000 + run, 1000 + 2 * run, 1007]);
        assert_eq!(a, b, "run {run}");
    }
    drop(side);
    let lost = values(&mut two).expect_err("the far side is gone");
    assert!(lost.contains("machine `far-values` at ") && lost.contains("the connection failed"), "{lost}");
    let lost = two.failure().and_then(|f| f.lost.as_deref().cloned()).expect("said as a machine lost");
    assert_eq!((lost.machine.as_str(), lost.fallback), ("far-values", None));
}

#[test]
fn a_far_node_reads_a_value_made_here() {
    let given = alike("value", &["a"], 3, |_, _| {});
    for (run, given) in (1..).zip(given) {
        assert_eq!(given, [("o".to_string(), vec![2000 + run, 2000 + 2 * run, 2007])]);
    }
}

#[test]
fn a_far_node_reads_a_late_value_and_one_through_a_gate() {
    let given = alike("late", &["a"], 3, |_, _| {});
    assert!(given[0][0].1.is_empty(), "no value before the first run");
    assert_eq!(given[2][0].1, [2002, 2004, 2007], "the run before's");
    alike("gated", &["a"], 2, |_, _| {});
    let given = alike("both", &["a"], 3, |_, _| {});
    assert_eq!(given[2].iter().map(|g| &g.1[..]).collect::<Vec<_>>(), [&[1003, 1006, 1007][..], &[1002, 1004, 1007]]);
}

/// The program's own input node read there, set between runs: each run's value is the one set.
#[test]
fn a_far_node_reads_the_programs_own_input_as_it_is_set() {
    let given = alike("input", &["a"], 3, |run, p| {
        if run != 2 {
            p.set_input_field("cam", "x", f64::from(run)).unwrap();
        }
    });
    let x: Vec<u32> = given.iter().map(|g| g[0].1[0] - 1000).collect();
    assert_eq!(x, [1.0f32.to_bits(), 1.0f32.to_bits(), 3.0f32.to_bits()]);
}

#[test]
fn a_value_with_parts_and_one_of_members_enter_a_far_machine_as_held() {
    assert_eq!(alike("parts", &["a"], 2, |_, _| {})[1][0].1, [2002, 2004, 2007, 1004, 1008, 1014]);
    assert_eq!(alike("members", &["a"], 2, |_, _| {})[1][0].1, [2006, 2012, 2021]);
}

#[test]
fn a_value_of_one_far_machine_is_read_on_another_and_an_output_shows_a_far_node() {
    let given = alike("between", &["a", "b"], 3, |_, _| {});
    assert_eq!(given[2].iter().map(|g| &g.1[..]).collect::<Vec<_>>(), [&[1003, 1006, 1007][..]; 2]);
    let given = alike("output", &["a"], 2, |_, _| {});
    assert_eq!(given[1].iter().map(|g| &g.1[..]).collect::<Vec<_>>(), [&[2, 4, 7][..], &[1002, 1004, 1007]]);
}

#[test]
fn a_group_and_a_late_value_starting_as_another_enter_a_far_machine() {
    assert_eq!(alike("group", &["a"], 2, |_, _| {})[1][0].1, [2006, 2012, 2021]);
    let given = alike("started", &["a"], 2, |_, _| {});
    assert_eq!(given[0][0].1, [1001, 1002, 1007, 1001, 1002, 1007], "it starts as this run's");
}

/// What `case` is refused for, nothing connected.
fn refused(case: &str) -> String {
    let a = crossing(case, true);
    let said: Vec<String> = Program::refused(&a.structure, &a.library, Options::default()).iter().map(|e| e.to_string()).collect();
    let [said] = &said[..] else { panic!("{case}: one refusal: {said:?}") };
    said.clone()
}

#[test]
fn what_is_not_built_of_values_entering_a_far_machine_is_refused_by_name() {
    let said = refused("mixed");
    assert!(said.contains("a group of values made on machine `far-mixed-a` and of others, read whole there: not built"), "{said}");
    let said = refused("started_there");
    assert!(said.starts_with("there.before: over a late edge it starts as `there.now`"), "{said}");
    assert!(said.contains("machine `far-started_there-a`") && said.contains("not built"), "{said}");
    let said = refused("grid_in_sized_there");
    assert!(said.starts_with("there.numbers: over a late edge it is fitted to a grid of the size stated by `there.size`, no value"), "{said}");
    assert!(said.contains("machine `far-grid_in_sized_there-a`") && said.contains("not built"), "{said}");
    let said = refused("grid_out_waited_for");
    assert!(said.starts_with("more.numbers: over a late edge it reads `row.more`, a grid of the size stated by `row.size` on"), "{said}");
    assert!(said.contains("machine `far-grid_out_waited_for-a`") && said.contains("not built"), "{said}");
}

/// Open functions run where their caller runs: the state they are made over crosses, once a run,
/// and the caller's side makes their nodes again. Either way and between two far machines the
/// caller gets what it gets on one machine.
#[test]
fn open_functions_cross_between_machines_as_the_state_they_are_made_over() {
    for (case, machines) in [("opens_here", &["a"][..]), ("opens_there", &["a"]), ("opens_across", &["a", "b"])] {
        let given = alike(case, machines, 3, |_, _| {});
        for (run, given) in (1..).zip(given) {
            assert_eq!(given, [("o".to_string(), vec![7 + run])], "{case}");
        }
    }
    let said = refused("opens_late");
    assert!(said.starts_with("opens.out -> asks.in: open functions between machines over an edge that is late"), "{said}");
    assert!(said.contains("not built") && said.contains("to machine `far-opens_late-a`"), "{said}");
}

/// Open functions enter and leave a far run that is part of a producer, read at its own pace, as
/// they do one here.
#[test]
fn open_functions_cross_to_a_far_machine_in_a_part_read_at_its_own_pace() {
    for case in ["opens_here_paced", "opens_there_paced"] {
        let given = alike(case, &["a"], 4, |_, _| {});
        let last = &given[3][0].1;
        assert!(last.first().is_some_and(|n| *n > 1008), "{case}: a later run's arrived: {given:?}");
    }
}

/// An asynchronous edge between two nodes of one far machine hands over there what it does here.
#[test]
fn an_asynchronous_edge_between_two_sections_of_a_far_machine_hands_over_as_here() {
    let given = alike("apart", &["a"], 4, |_, _| {});
    assert!(given[3][0].1.first().is_some_and(|n| *n > 2001), "a later run's arrived: {given:?}");
}

/// [`alike`] for a row another width each run read late: `empty` at each place of the width it
/// has now, never what it held at another.
fn emptied(case: &str, machines: &[&str], empty: u32) {
    let given = alike(case, machines, 3, |_, _| {});
    for (run, given) in (1..).zip(given) {
        assert_eq!(given[0].1, vec![empty; run], "{case}, run {run}");
    }
}

/// A grid read late that changed size since holds empty elements of the size it has now, read on
/// a far machine as read here: the size its reader states, or its writer.
#[test]
fn a_grid_changing_size_read_late_on_a_far_machine_is_emptied() {
    emptied("grid_in", &["a"], 2000);
    emptied("grid_in_stated", &["a"], 2000);
}

/// So does one written on a far machine and read late here, its size made here or there.
#[test]
fn a_grid_changing_size_written_on_a_far_machine_is_emptied_where_it_is_read_late() {
    emptied("grid_out", &["a"], 1000);
}

#[test]
fn a_grid_whose_size_is_made_on_its_far_machine_is_emptied_where_it_is_read_late() {
    emptied("grid_out_sized_there", &["a"], 1000);
    let given = alike("grid_out_by_knob", &["a"], 4, |run, p| {
        if run == 3 {
            p.set_knob("row", "width", 3.0).unwrap();
        }
    });
    assert_eq!([1, 2, 3].map(|k| &given[k][0].1[..]), [&[1007][..], &[1000; 3], &[1007; 3]]);
}

/// So does one written on one far machine and read late on another.
#[test]
fn a_grid_changing_size_between_two_far_machines_is_emptied_where_it_is_read_late() {
    emptied("grid_between", &["a", "b"], 2000);
}

/// The features and the knobs of its code a view requests here are requested of a node there as of
/// one here, set as it runs too.
#[test]
fn a_far_node_is_made_with_what_a_view_here_requests() {
    let given = alike("requested", &["a"], 3, shone);
    let first: Vec<u32> = given.iter().map(|g| g[0].1[0]).collect();
    assert_eq!(first, [2001, 2002 + 2, 2003 + 3], "with the glow from the second run on");
}

/// The feature `shine` on from the second run on, its program ready.
fn shone(run: u32, p: &mut Program) {
    p.finish_preparing().unwrap();
    if run == 2 {
        p.set_knob("v", "shine", 1.0).unwrap();
    }
}

/// A switch here that asks another value of the far side makes nothing there start over: its
/// counter counts on.
#[test]
fn a_switch_changing_what_is_asked_of_a_far_machine_keeps_its_state() {
    let given = alike("asked", &["a"], 3, shone);
    let first: Vec<u32> = given.iter().map(|g| g[0].1[0] % 1000).collect();
    assert!(first[2] > first[1] && first[1] > 2, "counted on, with the glow: {first:?}");
}

/// What is made of something a switch makes otherwise starts over, the machine between them or
/// not, and nothing else does.
#[test]
fn a_switch_starts_over_what_is_made_of_it_across_the_machines() {
    let given = alike("summed_there", &["a"], 3, shone);
    assert_eq!(given[1][0].1[0], 1004, "the sum of the second run alone");
    assert_eq!(given[1][0].1[3], 2, "the counter beside it counts on");
    assert_eq!(alike("summed_here", &["a"], 3, shone)[1][0].1[0], 1004);
    // Made in another section: as the first value made with the feature arrives, a run later.
    let given = alike("summed_later", &["a"], 4, shone);
    assert_eq!([1, 2, 3].map(|run| given[run][0].1[0]), [2001, 2004, 2004 + 2006]);
    assert_eq!(given[2][0].1[3], 3, "the counter beside it counts on");
}

/// A knob of a node there is set as one of a node here, shown by the next run, the node's state
/// made anew and the others' kept, the inputs filling it named; one it has not, or of no node, is
/// refused as here, the program going on.
#[test]
fn a_knob_of_a_far_node_is_set_there_and_a_wrong_one_refused_by_the_far_side() {
    for case in ["knob", "knob_through"] {
        let given = alike(case, &["a"], 4, |run, p| match run {
            2 => p.set_knob("kept", "scale", 3.0).unwrap(),
            3 => {
                let said = p.set_knob("kept", "size", 3.0).expect_err("no such knob");
                assert!(said.contains("`kept` has no knob `size`"), "{said}");
                assert!(p.set_knob("nothing", "size", 3.0).is_err());
                // The system's own knob of the node: set where the node runs, its state going on.
                p.set_knob("kept", "time_limit", 50.0).unwrap();
                let said = p.set_knob("kept", "time_limit", -1.0).expect_err("no time");
                assert!(said.contains("knob `time_limit` of `kept` is a number of milliseconds"), "{said}");
                assert_eq!(p.knob_value("kept", "scale", "5"), Ok(5.0));
                assert!(p.knob_value("kept", "scale", "wide").is_err());
            }
            _ => {}
        });
        let first = |run: usize| given[run][0].1[0];
        assert_eq!(first(1), first(0).wrapping_mul(3), "{case}: started over, at the new scale");
        let last = &given[3][0].1;
        assert_eq!(last[last.len() - 3], 4, "{case}: the counter beside it counts on");
    }
}

/// So is one of a node read at its own pace.
#[test]
fn a_knob_of_a_far_node_read_at_its_own_pace_is_set_there() {
    let side = start_built("far-knob_paced-a", "k", "crossing knob_paced");
    far::reach("far-knob_paced-a", side.1, key("k"));
    let mut p = compile(&crossing("knob_paced", true)).unwrap();
    let start = std::time::Instant::now();
    let until = |p: &mut Program, seen: &dyn Fn(&[u32]) -> bool| loop {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "never shown");
        let v = values(p).unwrap();
        if v.first().is_some_and(|_| seen(&v)) {
            break;
        }
    };
    until(&mut p, &|_| true);
    p.set_knob("kept", "scale", 0.0).unwrap();
    until(&mut p, &|v| v == [1000, 1000, 1000]);
    let said = p.set_knob("kept", "size", 3.0).expect_err("no such knob");
    assert!(said.contains("machine `far-knob_paced-a` at ") && said.contains("`kept` has no knob `size`"), "{said}");
}

/// An edge between two nodes of one far machine is observed as one here: the value its source
/// gives. One late is refused by name.
#[test]
fn an_edge_between_two_nodes_of_a_far_machine_is_observed_as_here() {
    let given = alike("observed", &["a"], 2, |_, _| {});
    for (run, given) in (1..).zip(given) {
        let seen = given.iter().find(|g| g.0 == "seen").expect("the observation");
        assert_eq!(seen.1, [1000 + run, 1000 + 2 * run, 1007]);
    }
    let said = refused("observed_late");
    assert!(said.starts_with("mid.more -> there.numbers: observed on machine `far-observed_late-a`, both its ends there, and late"), "{said}");
    assert!(said.contains("not built"), "{said}");
}

/// A node on a far machine starts over there as one here does, the others counting on.
#[test]
fn a_node_of_a_far_machine_starts_over_there() {
    let given = alike("started_over", &["a"], 3, |run, p| {
        if run == 3 {
            p.start_over("beside").unwrap();
        }
    });
    assert_eq!((given[1][0].1[3], given[2][0].1[3]), (2, 1), "counted to two, then started over");
    assert!(given[2][0].1[0] > given[1][0].1[0], "the sums beside it go on");
}

/// A knob set on a node of a far machine keeps its value as a switch here has the far side
/// compile anew.
#[test]
fn a_knob_of_a_far_node_keeps_its_value_across_a_switch() {
    let given = alike("knob_kept", &["a"], 4, |run, p| {
        p.finish_preparing().unwrap();
        match run {
            2 => p.set_knob("kept", "scale", 3.0).unwrap(),
            3 => p.set_knob("v", "shine", 1.0).unwrap(),
            _ => {}
        }
    });
    let first = |run: usize| given[run][0].1[0];
    assert!(first(2) % 3 == 0 && first(3) % 3 == 0, "at the scale set, after the switch too: {} {}", first(2), first(3));
}

/// Nodes of a far machine that only asynchronous edges join run apart there too: one read at its
/// own pace, a second a run, holds up no run of the rest, which reads another node there.
#[test]
fn a_far_node_read_at_its_own_pace_holds_up_no_run_of_the_rest() {
    let side = start_built("far-paced-a", "k", "crossing paced");
    far::reach("far-paced-a", side.1, key("k"));
    let mut p = compile(&crossing("paced", true)).unwrap();
    let start = std::time::Instant::now();
    let shown = |p: &mut Program, name: &str| {
        let given = p.next_stored().unwrap_or_else(|f| panic!("{f}"));
        given.into_iter().find(|g| g.0 == name).expect("an output").1.to_vec()
    };
    // The two outputs are made apart, each at its pace: the quick one's fourth value.
    while shown(&mut p, "o").first().is_none_or(|n| *n < 1004) {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "never shown");
    }
    let took = start.elapsed();
    assert!(took < std::time::Duration::from_secs(2), "four runs of the quick node took {took:?}: they waited for the slow one");
    // The slow one's numbers arrive, at its pace.
    while shown(&mut p, "late").is_empty() {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "never shown");
    }
    drop(p);
    drop(side);
}

/// Support is asked of an output by the input reading it: a node there that has not a feature its
/// view requests is refused no more than here where its reader brings the feature itself.
#[test]
fn a_far_node_lacking_a_feature_its_reader_here_brings_is_no_refusal() {
    let given = alike("brought", &["a"], 2, |_, _| {});
    assert_eq!(given[1][0].1, [2 + 12 + 1000 + 2, 4 + 12 + 1000 + 2, 7 + 12 + 1000 + 2]);
}

/// A colour above full white crosses to a node there and back as it was written, on both ways.
#[test]
fn a_colour_above_full_white_crosses_to_a_far_machine_and_back_as_written() {
    let given = alike("bright", &["a"], 2, |_, _| {});
    let first = [0, 1, 2].map(|k| f32::from_bits(given[1][0].1[k]));
    assert_eq!(first, [-0.5, 0.25, 2.0], "half of the colour saturated at the headroom's top, 4");
}

/// A value going there, back here and there again in one run is a gap, said so before anything
/// connects; across a run it is none.
#[test]
fn a_far_machine_running_twice_in_a_run_is_refused_and_by_a_late_edge_it_runs_once() {
    let said = refused("again");
    assert!(said.starts_with("here.more -> back.now: machine `far-again-a` would have to run twice in one run"), "{said}");
    assert!(said.contains("not built; mark an edge late or asynchronous"), "{said}");
    let given = alike("again_late", &["a"], 3, |_, _| {});
    assert_eq!(given[2][0].1, [3002, 3004, 3007, 2003, 2006, 2007]);
    // Two nodes there that no edge there joins run apart: the one, what is here, then the other.
    let given = alike("again_apart", &["a"], 3, |_, _| {});
    assert_eq!(given[2][0].1, [4003, 4006, 4007]);
}

#[test]
fn a_type_with_parts_crosses_holding_what_is_read_here() {
    for reader in ["narrow", "wide"] {
        let machine = format!("far-{reader}");
        let mut one = compile(&program(None, "paired", reader)).unwrap();
        let side = start_built(&machine, "k", &format!("paired {reader}"));
        far::reach(&machine, side.1, key("k"));
        let mut two = compile(&program(Some(&machine), "paired", reader)).unwrap();
        for run in 1..=2 {
            let (a, b) = (values(&mut one).unwrap(), values(&mut two));
            assert_eq!(Ok(a), b, "{reader}, run {run}");
        }
    }
}

#[test]
fn a_wrong_key_is_refused() {
    let side = start("far-key", "the right key");
    far::reach("far-key", side.1, key("a wrong key"));
    let refused = compile(&program(Some("far-key"), "counter", "plus")).err().expect("refused");
    assert!(refused.contains("refused the connection: the key shown is not the one it was started with"), "{refused}");
}

#[test]
fn a_type_with_no_stored_form_between_machines_is_refused_before_anything_runs() {
    let said = refused("loose");
    assert!(said.starts_with("counted.loose -> there.loose") && said.contains("no stored form"), "{said}");
    assert!(said.contains("from this machine to machine `far-loose-a`"), "{said}");
    // No far side is started, nor reached: refused before anything connects.
    let a = program(Some("far-loose"), "loose", "tight");
    let said: Vec<String> = Program::refused(&a.structure, &a.library, Options::default()).iter().map(|e| e.to_string()).collect();
    let said = said.join("\n");
    assert!(said.contains("counted.loose -> more.loose"), "{said}");
    assert!(said.contains("no stored form") && said.contains("from machine `far-loose` to this machine"), "{said}");
}

#[test]
fn a_work_group_on_a_far_machine_runs_there() {
    let mut one = compile(&grouped(None)).unwrap();
    let side = start_built("far-group", "k", "grouped");
    far::reach("far-group", side.1, key("k"));
    let mut two = compile(&grouped(Some("far-group"))).unwrap();
    let shown = two.edges().iter().find(|e| e.edge == "joined.whole -> more.numbers").expect("shown").clone();
    assert_eq!(shown.gates, ["far end on machine `far-group`"], "{shown:?}");
    for run in 1..=3 {
        let (a, b) = (values(&mut one).unwrap(), values(&mut two));
        assert_eq!(a, [2000 + run, 2000 + 2 * run, 2007]);
        assert_eq!(Ok(a), b, "run {run}");
    }
}

/// What an input node holds, as the editor asks it, is what the compiled program holds, also
/// where a work group's split and join are among its parts.
#[test]
fn an_input_holds_what_the_compiled_program_holds_beside_a_work_group() {
    let s = Structure::default();
    let all = s.work_group(&[s.unit(&["cpu"]).cores(1).named("a"), s.unit(&["cpu"]).cores(1).named("b")]).named("all");
    let cut = s.node("split").named("cut");
    cut.read("whole", s.node("counter").named("counted").out("numbers"));
    let pieces = s.node("piecewise").named("pieces").within(all);
    pieces.read("numbers", cut.out("pieces"));
    let joined = s.node("join").named("joined");
    joined.read("pieces", pieces.out("more"));
    let more = s.node("framed").named("more");
    more.read("numbers", joined.out("whole"));
    more.read("camera", s.input("camera data").named("cam"));
    s.output(more.out("more")).named("o");
    let a = s.assembled(library()).unwrap_or_else(|e| panic!("{e}"));
    let p = compile(&a).unwrap();
    let held = p.input_element("cam").unwrap();
    assert!(!held.parts.is_empty(), "the camera holds no part: the test shows nothing");
    assert_eq!(&mr_parts::input_held(&a.structure, &a.library, "cam").unwrap().0, held);
}

/// The numbers' count this run: the far counter's (the second number less the first).
/// A far side that ended and runs again is connected to anew by whatever is compiled from then on,
/// also while a program still holds the connection lost; not running, the compile is refused,
/// naming the machine.
#[test]
fn a_connection_lost_is_handed_to_no_program_compiled_after() {
    let there = program(Some("far-again"), "counter", "plus");
    let serve = || {
        let side = start("far-again", "k");
        far::reach("far-again", side.1, key("k"));
        side
    };
    let side = serve();
    let (mut one, mut two) = (compile(&there).unwrap(), compile(&there).unwrap());
    assert_eq!((values(&mut one).unwrap()[0], values(&mut two).unwrap()[0]), (1001, 1002));
    drop(side);
    // Found by nobody yet: no run was made since.
    let refused = compile(&there).err().expect("nothing serves the machine");
    assert!(refused.contains("machine `far-again` at ") && !refused.contains("the connection failed"), "{refused}");
    let side = serve();
    assert_eq!(values(&mut compile(&there).unwrap()).unwrap()[0], 1001);
    // Found by a run of one, both holding it: one made again runs, the other's stays lost.
    let lost = values(&mut one).expect_err("its far side is gone");
    assert!(lost.contains("machine `far-again` at ") && lost.contains("the connection failed"), "{lost}");
    drop(one);
    let mut one = compile(&there).unwrap();
    assert_eq!(values(&mut one).unwrap()[0], 1001);
    values(&mut two).expect_err("its far side is gone");
    drop(side);
}

/// A connection whose program over there failed, the machine answering still, is handed to no
/// program compiled from then on, also while another program holds it: each runs one of its own,
/// begun afresh. The one that held it fails by the same failure, no machine lost.
#[test]
fn a_far_program_that_failed_is_handed_to_no_program_compiled_after() {
    let there = program(Some("far-failed"), "failing", "plus");
    let side = start_built("far-failed", "k", "failing plus");
    far::reach("far-failed", side.1, key("k"));
    let (mut one, mut two) = (compile(&there).unwrap(), compile(&there).unwrap());
    assert_eq!((values(&mut one).unwrap()[0], values(&mut two).unwrap()[0]), (1001, 1002));
    let failed = values(&mut one).expect_err("the third number");
    assert!(failed.contains("machine `far-failed` at ") && failed.contains("planted: no third number"), "{failed}");
    assert!(one.failure().unwrap().lost.is_none(), "{failed}");
    drop(one);
    let mut one = compile(&there).unwrap();
    assert_eq!(values(&mut one).unwrap()[0], 1001);
    let failed = values(&mut two).expect_err("its far program failed");
    assert!(failed.contains("planted: no third number"), "{failed}");
    // Those compiled since share the one begun since; a knob failing it is a failure too, one
    // refused is none.
    let mut three = compile(&there).unwrap();
    assert_eq!(values(&mut three).unwrap()[0], 1002);
    three.set_knob("counted", "none", 0.0).expect_err("no such knob");
    assert_eq!(values(&mut one).unwrap_err().matches("planted: no third number").count(), 1);
    let (mut one, mut two) = (compile(&there).unwrap(), compile(&there).unwrap());
    assert_eq!(values(&mut one).unwrap()[0], 1001);
    one.set_knob("counted", "none", 0.0).expect_err("no such knob");
    assert_eq!(values(&mut two).unwrap()[0], 1002);
    let failed = one.set_knob("counted", "made", 0.0).expect_err("it is not made");
    assert!(failed.contains("planted: not made"), "{failed}");
    assert_eq!(values(&mut compile(&there).unwrap()).unwrap()[0], 1001);
}

/// A structure handed to a program whose far side ended and runs again is refused, naming the
/// machine: the state there is lost, which is that program's failure, found by its next run.
#[test]
fn a_structure_handed_goes_on_with_no_far_side_begun_again() {
    let serve = || {
        let side = start_built("far-begun", "k", "switched");
        far::reach("far-begun", side.1, key("k"));
        side
    };
    let side = serve();
    let there = switched("far-begun", "counted");
    let mut p = waited(&there).unwrap();
    assert_eq!((count(&mut p), count(&mut p)), (1, 2));
    drop(side);
    let _side = serve();
    let mut g = there.structure.clone();
    g.inputs.iter_mut().find(|i| i.name == "v").expect("the view").fields.retain(|(k, _)| k != "switchable.shine");
    p.take_structure(&g);
    let refused = p.took_structure().expect("builds are waited for").expect_err("the count there is lost");
    assert!(refused.contains("machine `far-begun` at "), "{refused}");
    let lost = values(&mut p).expect_err("its far side is gone");
    assert!(lost.contains("machine `far-begun` at ") && lost.contains("the connection failed"), "{lost}");
}

/// A machine that takes the connection and says nothing holds up the program naming it alone:
/// one naming another machine compiles and runs meanwhile.
#[test]
fn a_silent_machine_holds_up_no_program_that_does_not_name_it() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    far::reach("far-silent", silent.local_addr().unwrap(), key("k"));
    let side = start("far-beside", "k");
    far::reach("far-beside", side.1, key("k"));
    let held = std::thread::spawn(|| compile(&program(Some("far-silent"), "counter", "plus")).err());
    // Connected to, it is being waited for.
    let (connected, _) = silent.accept().unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    let beside = std::thread::spawn(move || {
        let _ = tell.send(values(&mut compile(&program(Some("far-beside"), "counter", "plus")).unwrap()));
    });
    let ran = told.recv_timeout(std::time::Duration::from_secs(30));
    let waits = !held.is_finished();
    // Let go before anything is held against what is expected, so that no thread is left waiting.
    drop((connected, silent));
    let refused = held.join().unwrap().expect("it never answered");
    beside.join().unwrap();
    assert_eq!(ran.expect("held up by the silent machine"), Ok(vec![1001, 1002, 1007]));
    assert!(waits, "the silent machine was not waited for");
    assert!(refused.contains("machine `far-silent` at "), "{refused}");
}

/// A machine that takes the connection and says nothing is lost once it was waited for as long as
/// is set, though the network reports nothing.
#[test]
fn a_listener_that_never_answers_is_lost_after_the_wait_set() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    far::reach("far-waited", silent.local_addr().unwrap(), key("k"));
    let a = program(Some("far-waited"), "counter", "plus");
    let options = Options { machine_wait: 1, ..Options::default() };
    let start = std::time::Instant::now();
    let refused = Program::compile_with(&a.structure, &a.library, options).err().expect("it never answers");
    let took = start.elapsed();
    assert!(refused[0].reason.contains("machine `far-waited` at ") && refused[0].reason.ends_with("did not answer within 1 s"), "{refused:?}");
    assert!((1..20).contains(&took.as_secs()), "{took:?}");
    // Naming a fallback, what was to run there runs on that.
    let a = falling_back("far-waited", "cpu");
    let mut p = Program::compile_with(&a.structure, &a.library, options).unwrap();
    assert_eq!(values(&mut p).unwrap(), [1001, 1002, 1007]);
    assert!(p.diverted()[0].contains("(did not answer within 1 s)"), "{:?}", p.diverted());
}

/// A machine that does not answer as the program is compiled is run without where it names a
/// fallback: what was to run there runs on that, with a warning naming both, and gives what the
/// program with it written here gives. With none, it is refused.
#[test]
fn a_machine_silent_at_compile_runs_on_its_fallback_with_a_warning() {
    // Port 1, which only the system may serve and nothing does: one opened and closed here would be
    // free for the far side of another test to take.
    let closed: std::net::SocketAddr = "127.0.0.1:1".parse().unwrap();
    far::reach("far-closed", closed, key("k"));
    let refused = compile(&program(Some("far-closed"), "counter", "plus")).err().expect("nothing serves the machine");
    assert!(refused.contains("machine `far-closed` at "), "{refused}");
    let mut one = compile(&program(None, "counter", "plus")).unwrap();
    let mut two = compile(&falling_back("far-closed", "cpu")).unwrap();
    for run in 1..=3 {
        assert_eq!(values(&mut one).unwrap(), values(&mut two).unwrap(), "run {run}");
    }
    let said = two.diverted();
    let [warning] = &said[..] else { panic!("one machine: {said:?}") };
    assert!(warning.starts_with(&format!("machine `far-closed` at {closed} does not answer (")), "{warning}");
    let rest = "): what stood on it runs on unit `spare` of this machine, started fresh; a restart tries `far-closed` again";
    assert!(warning.ends_with(rest), "{warning}");
    assert_eq!(mr_core::Status::of(&two).diverted, said);
    assert_eq!(one.diverted(), Vec::<String>::new());
}

/// [`program`] on far machine `machine`, its fallback a unit here living on `device`.
fn falling_back(machine: &str, device: &str) -> mr_core::structure::Assembled {
    let mut a = program(Some(machine), "counter", "plus");
    a.structure.topology.units.push(mr_core::UnitSpec::on("spare", &[device]));
    a.structure.topology.fallbacks.push(mr_core::Fallback { machine: machine.into(), unit: "spare".into(), ..Default::default() });
    a
}

/// A machine names a fallback only where every node there has code for it: one that has not is
/// refused by its name, the machine answering or not.
#[test]
fn a_node_with_no_code_for_the_fallback_is_refused_while_the_machine_answers() {
    let side = start("far-codeless", "k");
    let a = falling_back("far-codeless", "gpu");
    let refused = |a: &mr_core::structure::Assembled| -> Vec<String> {
        Program::refused(&a.structure, &a.library, Options::default()).iter().map(ToString::to_string).collect()
    };
    let unanswered = refused(&a);
    let [said] = &unanswered[..] else { panic!("one refusal: {unanswered:?}") };
    assert!(said.starts_with("counted.f: with machine `far-codeless` lost, on its fallback unit `spare`: "), "{said}");
    far::reach("far-codeless", side.1, key("k"));
    assert_eq!(refused(&a), unanswered);
    assert!(compile(&a).err().expect("refused").contains("on its fallback unit `spare`"));
    // What is wrong of the program anyway is said once.
    let mut wrong = falling_back("far-codeless", "cpu");
    assert_eq!(refused(&wrong), Vec::<String>::new());
    wrong.structure.edges.clear();
    assert_eq!(refused(&wrong), ["more: needs input `numbers`, which is not connected"]);
    drop(side);
}

/// A far side serving [`resting`] `case` as machine `machine`, reached.
fn rested(case: &str, machine: &str) -> FarSide {
    let side = start_built(machine, "k", &format!("resting {case}"));
    far::reach(machine, side.1, key("k"));
    side
}

/// What a run gives; nothing yet, where what is read at its own pace has not arrived.
fn shown(p: &mut Program) -> Vec<u32> {
    values(p).unwrap_or_else(|f| panic!("{f}"))
}

/// The machine lost between two runs: the next gives its values all the same. What stood on it and
/// what is made of that starts over; a counter here goes on, and what it gave last is held.
#[test]
fn a_machine_lost_between_runs_is_diverted_and_only_its_sections_start_fresh() {
    let side = rested("counter", "far-rest");
    let mut p = waited(&resting("counter", Some("far-rest"))).unwrap();
    // The counter there gives `n`, summed to `sum`; the one here `own`.
    let mut run = |n: u32, sum: u32, own: u32| {
        let given = shown(&mut p);
        let last = (own - 1).max(1);
        assert_eq!(given, [1000 + n, 1000 + 2 * n, 1007, sum, 2 * sum, 7 * n, own, 2 * own, 7, last, 2 * last, 7]);
        p.diverted()
    };
    for (n, sum) in [(1, 1), (2, 3), (3, 6)] {
        assert_eq!(run(n, sum, n), Vec::<String>::new());
    }
    drop(side);
    let said = run(1, 1, 4);
    assert!(said.len() == 1 && said[0].starts_with("machine `far-rest` at "), "{said:?}");
    assert_eq!(run(2, 3, 5), said);
}

/// The same, the machine lost while a run asks it: the run is made again, and its caller sees no
/// failure. A counter here that ran before the machine was asked has run once more, and what it gave
/// last is what is held of it.
#[test]
fn a_machine_lost_in_a_run_is_diverted_and_only_its_sections_start_fresh() {
    let _side = rested("ending", "far-ending");
    let mut p = waited(&resting("ending", Some("far-ending"))).unwrap();
    for run in 1..=2 {
        assert_eq!(shown(&mut p)[..3], [1000 + run, 1000 + 2 * run, 1007]);
    }
    assert_eq!(p.diverted(), Vec::<String>::new());
    let mut own = 0;
    for (n, sum) in [(1, 1), (2, 3), (3, 6), (4, 10)] {
        let given = shown(&mut p);
        assert_eq!(given[..6], [1000 + n, 1000 + 2 * n, 1007, sum, 2 * sum, 7 * n]);
        let now = given[6];
        assert!(if n == 1 { (3..=4).contains(&now) } else { now == own + 1 }, "{now} after {own}");
        assert_eq!(given[9], now - 1);
        own = now;
    }
    assert_eq!(p.diverted().len(), 1);
}

/// A program running without its machine stays so, through an edge observed and a structure handed,
/// though the machine can be reached again; restarted, it runs on the machine.
#[test]
fn a_diverted_program_stays_so_until_restarted() {
    let side = rested("counter", "far-stays");
    let given = || resting("counter", Some("far-stays"));
    let mut r = mr_core::Renderer::start("stays", move || waited(&given()));
    assert_eq!(r.ask(|p| shown(p)[0]).wait(), Ok(1001));
    drop(side);
    let asked = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    asked.set_nonblocking(true).unwrap();
    far::reach("far-stays", asked.local_addr().unwrap(), key("k"));
    let stayed = r.ask(move |p| {
        assert_eq!((shown(p)[0], p.diverted().len()), (1001, 1));
        p.observe(0, Some("seen")).unwrap();
        assert_eq!((shown(p)[0], p.diverted().len()), (1002, 1));
        p.take_structure(&given().structure);
        p.took_structure().expect("builds are waited for").unwrap();
        assert_eq!((shown(p)[0], p.diverted().len()), (1003, 1));
    });
    stayed.wait().unwrap();
    let nobody = asked.accept().expect_err("the machine was asked again");
    assert_eq!(nobody.kind(), std::io::ErrorKind::WouldBlock);
    let _side = rested("counter", "far-stays");
    assert_eq!(r.restart().wait().map(|r| r.refused), Ok(vec![]));
    assert_eq!(r.ask(|p| (shown(p)[0], p.diverted())).wait(), Ok((1001, vec![])));
}

/// A section read at its own pace, its machine lost: what is to run without it is compiled
/// beside the program, whose runs go on meanwhile, each its own counter's next number.
#[test]
fn a_far_section_read_at_its_own_pace_is_diverted_and_holds_up_no_run() {
    let side = rested("slow", "far-slow");
    let mut p = compile(&resting("slow", Some("far-slow"))).unwrap();
    let start = std::time::Instant::now();
    let (mut own, mut longest) = (0, std::time::Duration::ZERO);
    let mut run = |p: &mut Program| {
        assert!(start.elapsed() < std::time::Duration::from_secs(60), "never shown");
        let began = std::time::Instant::now();
        let given = shown(p);
        longest = longest.max(began.elapsed());
        own += 1;
        assert_eq!(given[0], own);
        given.get(3).copied().unwrap_or(0)
    };
    // Its second number, so that one begun anew is told from it.
    while run(&mut p) < 1002 {}
    drop(side);
    while run(&mut p) != 1001 {}
    assert_eq!(p.diverted().len(), 1);
    while run(&mut p) != 1002 {}
    assert!(longest < std::time::Duration::from_secs(1), "a run took {longest:?}: it waited for the slow node");
}

/// All sections of a lost machine go together: one the runs themselves need, and one read at its own
/// pace.
#[test]
fn both_sections_of_a_lost_machine_are_diverted_together() {
    let side = rested("both", "far-both");
    let mut p = waited(&resting("both", Some("far-both"))).unwrap();
    while shown(&mut p).get(3) != Some(&1002) {}
    drop(side);
    let given: Vec<(u32, u32)> = (0..5).map(|_| shown(&mut p)).map(|g| (g[0], g.get(3).copied().unwrap_or(0))).collect();
    assert_eq!(p.diverted().len(), 1);
    // Nothing arrives of the slow one until its new first number does.
    assert_eq!(given, [(1, 0), (2, 1001), (3, 1002), (4, 1003), (5, 1004)]);
}

/// A part read at its own pace with a node on the lost machine and one here: the one here goes on,
/// the other starts fresh, and no number of either is seen twice.
#[test]
fn a_part_partly_on_a_lost_machine_keeps_what_runs_here() {
    let side = rested("mixed", "far-mixed");
    let mut p = waited(&resting("mixed", Some("far-mixed"))).unwrap();
    // The number of the counter here, and of the one there.
    let mut run = || {
        let given = shown(&mut p);
        given.first().map(|own| (own - 1000, given[3] - 1000))
    };
    let before: Vec<(u32, u32)> = (0..4).filter_map(|_| run()).collect();
    assert!(before.iter().all(|(own, there)| own == there) && before.len() > 1, "{before:?}");
    drop(side);
    let mut after: Vec<(u32, u32)> = (0..6).filter_map(|_| run()).collect();
    after.dedup();
    let fresh = after.iter().position(|&(_, there)| there == 1).unwrap_or_else(|| panic!("it never started fresh: {after:?}"));
    let (arriving, after) = after.split_at(fresh);
    // One run may have been left by the loss, its number of the counter here seen by none.
    let last = arriving.last().or(before.last()).unwrap().0;
    assert!((last + 1..=last + 2).contains(&after[0].0), "{before:?}, {arriving:?}, then {after:?}");
    assert!(after.windows(2).all(|w| w[1] == (w[0].0 + 1, w[0].1 + 1)) && after.len() > 2, "{after:?}");
    assert_eq!(p.diverted().len(), 1);
}

/// Two machines lost one after the other: each is run without as it is lost, what is made of it on
/// the other starting over there, and a knob set there is held by the node standing in, set before
/// the machine was lost or after.
#[test]
fn a_second_machine_lost_is_diverted_too_and_its_knobs_stay_set() {
    let sides = ["far-two", "far-two-b"].map(|m| rested("two", m));
    let mut p = waited(&resting("two", Some("far-two"))).unwrap();
    p.set_knob("summed", "scale", 3.0).unwrap();
    let run = |p: &mut Program| (shown(p)[0] - 1000, p.diverted().len());
    assert_eq!([run(&mut p), run(&mut p)], [(3, 0), (9, 0)]);
    let [one, other] = sides;
    drop(one);
    assert_eq!([run(&mut p), run(&mut p)], [(3, 1), (9, 1)]);
    drop(other);
    // The counter goes on, summed anew.
    assert_eq!([run(&mut p), run(&mut p)], [(9, 2), (21, 2)]);
    let sides = ["far-two", "far-two-b"].map(|m| rested("two", m));
    let mut p = waited(&resting("two", Some("far-two"))).unwrap();
    assert_eq!([run(&mut p), run(&mut p)], [(1, 0), (3, 0)]);
    drop(sides);
    p.set_knob("summed", "scale", 2.0).unwrap();
    assert_eq!([run(&mut p), run(&mut p)], [(2, 2), (6, 2)]);
}

/// Where what is to run without the machine cannot be made after all, the loss is the program's
/// failure, as where the machine names no fallback, and says why.
#[test]
fn a_machine_lost_whose_fallback_fails_is_a_failure_saying_both() {
    let side = rested("elsewhere", "far-elsewhere");
    let mut p = waited(&resting("elsewhere", Some("far-elsewhere"))).unwrap();
    assert_eq!(shown(&mut p)[0], 1001);
    drop(side);
    let failed = values(&mut p).expect_err("its counter is made only there");
    for said in ["machine `far-elsewhere` at ", "cannot run on its fallback, unit `spare`: ", "made only on a far machine"] {
        assert!(failed.contains(said), "{failed}");
    }
    assert_eq!(values(&mut p), Err(failed));
    assert_eq!(p.diverted(), Vec::<String>::new());
}

/// What the caller set at an input that only the lost machine read is given to the nodes standing in.
#[test]
fn an_input_set_before_a_machine_was_lost_is_held_by_what_stands_in() {
    let side = rested("input", "far-input");
    let mut one = waited(&resting("input", None)).unwrap();
    let mut two = waited(&resting("input", Some("far-input"))).unwrap();
    // By its fourth run what was set has arrived.
    let settled = |p: &mut Program| (0..4).fold(vec![], |_, _| shown(p));
    let first = settled(&mut one);
    assert_eq!(settled(&mut two), first);
    for p in [&mut one, &mut two] {
        p.set_input_field("cam", "x", 5.0).unwrap();
    }
    let set = settled(&mut one);
    assert_eq!(settled(&mut two), set);
    assert_ne!(set, first);
    drop(side);
    assert_eq!(settled(&mut two), set);
    assert_eq!(two.diverted().len(), 1);
}

/// Nodes on a device here, run before the machine lost in the same run is asked: the run made
/// again gives what it gives with all of it here, each run's own view.
#[test]
fn a_run_made_again_after_nodes_on_a_device_gives_what_it_gives_here() {
    let here = resting("rays", None);
    let mut one = match Program::compile_with(&here.structure, &here.library, Options::default()) {
        Ok(p) => p,
        Err(e) if mr_core::compile::unreachable(&e) => return eprintln!("no device here: {e:?}"),
        Err(e) => panic!("{e:?}"),
    };
    let _side = rested("rays", "far-rays-ending");
    let mut two = compile(&resting("rays", Some("far-rays-ending"))).unwrap();
    let mut seen = vec![];
    for run in 1..=5 {
        for p in [&mut one, &mut two] {
            p.set_knob("given", "x", f64::from(run)).unwrap();
        }
        let given = shown(&mut one);
        assert_eq!(shown(&mut two), given, "run {run}");
        assert_eq!(two.diverted().len(), usize::from(run >= 3), "run {run}");
        assert!(!seen.contains(&given), "run {run} shows another's view");
        seen.push(given);
    }
}

fn count(p: &mut Program) -> u32 {
    let v = values(p).unwrap();
    v[1] - v[0]
}

#[test]
fn a_session_outlives_a_switch_and_an_edit_here_and_an_edit_there_is_refused() {
    let side = start_built("far-switch", "k", "switched");
    far::reach("far-switch", side.1, key("k"));
    let mut p = compile(&switched("far-switch", "counted")).unwrap();
    assert_eq!(count(&mut p), 1);
    // A switch: the combination beside it is compiled, and the far counter counts on.
    p.finish_preparing().unwrap();
    assert_eq!(p.switching().unwrap().refused, Vec::<(Vec<bool>, String)>::new());
    p.set_knob("v", "shine", 1.0).unwrap();
    assert_eq!(p.switching().unwrap().present, vec![true]);
    assert_eq!(count(&mut p), 2);
    // An edit here (the view's request) compiled anew: the far counter counts on.
    let mut edited = switched("far-switch", "counted");
    let v = edited.structure.inputs.iter_mut().find(|i| i.name == "v").expect("the view");
    v.fields.retain(|(k, _)| k != "switchable.shine");
    let mut q = compile(&edited).unwrap();
    assert_eq!(count(&mut q), 3);
    drop(p);
    assert_eq!(count(&mut q), 4);
    // An edit of what runs there: refused, naming the machine and what differs.
    let refused = compile(&switched("far-switch", "tallied")).err().expect("refused");
    assert!(refused.contains("machine `far-switch`") && refused.contains("tallied") && refused.contains("counted"), "{refused}");
}

/// A structure handed to a running program that differs here alone takes over, the far counter
/// counting on; one running something else on the far machine is refused, naming the machine, and
/// the program runs on, the far counter with it.
#[test]
fn a_structure_handed_with_something_else_on_a_far_machine_is_refused() {
    let side = start_built("far-handed", "k", "switched");
    far::reach("far-handed", side.1, key("k"));
    let present = switched("far-handed", "counted");
    let options = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    let mut p = Program::compile_with(&present.structure, &present.library, options).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(count(&mut p), 1);
    let mut hand = |far: &str, shine: &str| {
        let mut g = switched("far-handed", far).structure;
        g.inputs.iter_mut().find(|i| i.name == "v").expect("the view").fields.retain(|(k, _)| k != shine);
        p.take_structure(&g);
        let took = p.took_structure().expect("builds are waited for");
        (took, count(&mut p))
    };
    assert_eq!(hand("counted", "switchable.shine"), (Ok(()), 2));
    let (refused, counted) = hand("tallied", "");
    let refused = refused.expect_err("something else there");
    assert!(refused.contains("something else on far machine `far-handed`"), "{refused}");
    assert_eq!(counted, 3);
}

/// A structure handed that changes only how a value enters a far machine takes over: what is made
/// of it there starts over, as here, and the counter beside it counts on.
#[test]
fn a_structure_handed_reading_a_value_late_there_starts_over_what_is_made_of_it() {
    let late = |far: bool| {
        let mut g = crossing("entering_late", far).structure;
        // On the machine of the one running.
        g.topology.units.iter_mut().filter(|_| far).for_each(|u| u.machine = mr_core::Machine::Far("far-entering-a".into()));
        g
    };
    let mut runs = [false, true].into_iter();
    let given = std::cell::RefCell::new(vec![]);
    alike("entering", &["a"], 4, |run, p| {
        if run == 3 {
            p.take_structure(&late(runs.next().expect("two programs")));
            given.borrow_mut().push(p.took_structure().expect("builds are waited for"));
        }
    });
    assert_eq!(given.into_inner(), [Ok(()), Ok(())]);
}

/// What the views request of the system is requested of the far side too, as it is when first
/// asked and as it is set while running: a counter said pure counts there in every run while
/// skipping what did not change is off, once more when it is on again, and then no more.
#[test]
fn a_far_side_follows_what_is_requested_of_the_system() {
    const SKIP: &str = mr_core::compile::SKIP_UNCHANGED.name;
    let side = start_built("far-asked", "k", "still plus");
    far::reach("far-asked", side.1, key("k"));
    let mut p = compile(&program(Some("far-asked"), "still", "plus")).unwrap();
    let mut counts = |set: Option<f64>| {
        set.iter().for_each(|&v| p.set_knob("asks", SKIP, v).unwrap());
        [count(&mut p), count(&mut p), count(&mut p)]
    };
    assert_eq!(counts(None), [1, 1, 1]);
    assert_eq!(counts(Some(0.0)), [2, 3, 4]);
    assert_eq!(counts(Some(1.0)), [5, 5, 5]);
}

// ---- A type of changes across a far crossing.

/// What a far side started by the test of changes serves: the machine its program names.
const CHANGES_CHILD: &str = "MR_FAR_CHANGES_CHILD";

/// A planted list of steps, a type of changes.
struct Steps(Vec<u32>);

fn steps(name: &'static str) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Steps>().expect("steps").0.clone();
    let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Steps(w.to_vec())) as mr_core::Value;
    Port::of::<Steps>(name).stored(Stored::new(1, up, down)).changes(mr_core::end_to_end)
}

/// Gives `[n]` in its nth run.
#[derive(Default)]
struct Stepper(u32);

impl DynNode for Stepper {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        io.put(0, Steps(vec![self.0]));
    }
}

/// Hands on the steps it takes.
struct Passed;

impl DynNode for Passed {
    fn call(&mut self, _: usize, io: &mut Io) {
        let took = io.input::<Steps>(0).0.clone();
        io.put(0, Steps(took));
    }
}

/// The library with the planted `stepper` and `passed`.
fn changes_library() -> Library {
    let mut lib = mr_parts::library();
    let f = |reads, pure| FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], pure, apis: vec!["scalar"], ..FnDecl::new("f", Domain::Once) };
    let stepper = Component {
        outputs: vec![steps("steps")],
        functions: vec![f(vec![], false)],
        ..Component::new("A step each run.", mr_core::node_maker(|_| Box::new(Stepper::default())))
    };
    let passed = Component {
        inputs: vec![steps("steps").asynchronous()],
        outputs: vec![steps("passed")],
        functions: vec![f(vec![Read::Input { input: 0, how: Access::AtAny }], true)],
        ..Component::new("The steps it takes.", mr_core::node_maker(|_| Box::new(Passed)))
    };
    lib.components_mut().extend([
        ("stepper", mr_core::component_maker(move || stepper.clone())),
        ("passed", mr_core::component_maker(move || passed.clone())),
    ]);
    derived(lib, &["stepper", "passed"])
}

/// `stepper` on a unit of machine `machine` (`None`: this one), read here asynchronously by
/// `passed`, four values let wait; `entering`, `stepper` here and `passed` there.
fn changes_program(machine: Option<&str>, entering: bool) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let mut there = s.unit(&["cpu"]).named("there");
    if let Some(m) = machine {
        there = there.on_machine(m);
    }
    let (mut stepper, mut passed) = (s.node("stepper").named("stepper"), s.node("passed").named("passed"));
    match entering {
        true => passed = passed.within(there),
        false => stepper = stepper.within(there),
    }
    passed.read("steps", stepper.out("steps")).asynchronous().knob("waiting", 4.0);
    s.output(passed.out("passed")).named("o");
    s.assembled(changes_library()).unwrap_or_else(|e| panic!("{e}"))
}

/// Serves as the far machine named by [`CHANGES_CHILD`], when this test binary is run again as
/// one.
#[test]
fn changes_child() {
    let Ok(machine) = env::var(CHANGES_CHILD) else { return };
    let key = Key::from_env(KEY).unwrap();
    far::serve(None, key, move || Ok(changes_program(Some(&machine), env::var(BUILT).is_ok())), compile).unwrap();
}

/// The program of [`changes_program`], its far side served by a process of its own.
fn changes_served(machine: &str, entering: bool) -> (Program, FarSide) {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", mr_testing::test_name(module_path!(), "changes_child").as_str(), "--nocapture", "--test-threads=1"]);
    command.env(CHANGES_CHILD, machine).env(KEY, "k").stdout(Stdio::piped());
    if entering {
        command.env(BUILT, "entering");
    }
    let side = listening(command.spawn().unwrap());
    far::reach(machine, side.1, key("k"));
    (compile(&changes_program(Some(machine), entering)).unwrap(), side)
}

#[test]
fn a_type_of_changes_crosses_to_a_slower_reader_every_value_once_in_order() {
    // Out of a far machine, and into one.
    for (machine, entering) in [("far-changes", false), ("far-changes-in", true)] {
        let (mut p, side) = changes_served(machine, entering);
        // A reader slower than its source: each run takes what waits, every value once, in order.
        let (mut all, mut most) = (vec![], 0);
        let start = std::time::Instant::now();
        while all.len() < 12 {
            assert!(start.elapsed() < std::time::Duration::from_secs(30), "values stopped arriving: {all:?}");
            let took = values(&mut p).unwrap();
            most = most.max(took.len());
            all.extend(took);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(all.iter().copied().eq(1..=all.len() as u32), "{machine}: {all:?}");
        assert!(most > 1, "{machine}: no run took more than one: {all:?}");
        drop(side);
    }
}

#[test]
fn the_build_derives_what_each_component_of_the_library_runs() {
    let lib = mr_parts::library();
    let code = lib.code();
    assert_eq!(code.always, ["mr-core"]);
    assert!(code.digest("mr-core").is_some_and(|d| d.len() == 32), "{:?}", code.digest("mr-core"));
    for (name, _) in lib.components() {
        let runs = code.runs(name).unwrap_or_else(|| panic!("{name}: no code derived"));
        // Its own directory, wherever it lies: named by the component, stating it.
        let own = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(&runs[0]).join("mod.rs");
        let stated = std::fs::read_to_string(&own).is_ok_and(|t| t.contains("pub fn component()"));
        assert!(runs[0].rsplit('/').next() == Some(name) && stated, "{name}: {runs:?}");
        assert!(runs.iter().all(|p| code.digest(p).is_some()), "{name}: {runs:?}");
    }
    // A technique whose component is a generator's technique runs the generator's own code.
    for (technique, generator) in [("dda", "dda_query"), ("top_surface", "top_heights")] {
        let own = &code.runs(generator).unwrap()[0];
        assert!(code.runs(technique).unwrap().contains(own), "{technique}: {:?}", code.runs(technique));
    }
}

#[test]
fn a_far_side_running_other_code_is_refused_naming_the_part_that_differs() {
    let code = library().code().clone();
    // A part no component on the far machine runs: no refusal of its own.
    let used: Vec<&str> = ["counter", "piecewise"].iter().flat_map(|c| code.runs(c).unwrap().iter().map(String::as_str)).collect();
    let unused = code.parts.iter().map(|(p, _)| p.as_str()).find(|p| !used.contains(p)).expect("a part not run there");
    for (k, older) in ["tests/far.rs counter", "tests/far.rs", "mr-core", "tests/far.rs plus", unused].into_iter().enumerate() {
        let machine = format!("far-older-{k}");
        let side = start_older(&machine, "k", "grouped", Some(older));
        far::reach(&machine, side.1, key("k"));
        match compile(&grouped(Some(&machine))) {
            Ok(mut two) if !used.contains(&older) => {
                let mut one = compile(&grouped(None)).unwrap();
                let (a, b) = (values(&mut one).unwrap(), values(&mut two));
                assert_eq!(Ok(a), b, "{older}");
            }
            Ok(_) => panic!("{older}: a far side of other code is not refused"),
            Err(refused) => {
                assert!(used.contains(&older), "{older}: refused for a part not run there: {refused}");
                let said = format!("it has `the code of {older} is older` where this program has `the code of {older} is ");
                assert!(refused.contains(&format!("machine `{machine}`")) && refused.contains(&said), "{refused}");
            }
        }
    }
}

#[test]
fn an_edge_of_a_type_of_members_leaving_a_far_machine_crosses_member_by_member() {
    let mut one = compile(&program(None, "dueted", "duet")).unwrap();
    let side = start_built("far-duo", "k", "dueted duet");
    far::reach("far-duo", side.1, key("k"));
    let mut two = compile(&program(Some("far-duo"), "dueted", "duet")).unwrap();
    for run in 1..=3 {
        let (a, b) = (values(&mut one).unwrap(), values(&mut two));
        assert_eq!(a, [1000 + 3 * run, 1000 + 6 * run, 1021]);
        assert_eq!(Ok(a), b, "run {run}");
    }
}

/// The source of a renderer with a component of its own on a far machine.
fn far_source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sources/far_own.rs")
}

/// The program of the host of `source` serving as a far machine, with the key `key`.
fn start_hosted(source: &Path, key: &str) -> FarSide {
    let host = mr_parts::host::build(source).unwrap_or_else(|d| panic!("{d:?}"));
    let mut command = mr_parts::host::far_side(&host, &Options::default());
    listening(command.env(mr_parts::host::FAR_KEY, key).spawn().unwrap())
}

/// The renderer of [`far_source`] as built here, its own component running what its host's
/// build derives of that source.
fn hosted_here() -> mr_core::structure::Assembled {
    let mut a = mr_parts::assembled(mr_core::structure::build::<far_own::Renderer>).unwrap();
    mr_parts::host::derived(&far_source()).put(&mut a);
    a
}

#[test]
fn a_far_side_built_from_source_states_its_own_component_s_code_and_its_features() {
    let derived = mr_parts::host::derived(&far_source());
    assert_eq!((derived.part.as_str(), derived.digest.len()), ("source/far_own.rs", 32), "{derived:?}");
    assert!(derived.runs.iter().any(|p| p == "edges/camera_data") && derived.runs.contains(&"mr-core".to_string()), "{derived:?}");
    assert_eq!(mr_parts::library().code().features, ["planted"], "the features this test's library is built with");
    let machine = far_own::MACHINE;
    // The same source: what it runs there is what runs here.
    {
        let side = start_hosted(&far_source(), "k");
        far::reach(machine, side.1, key("k"));
        let mut p = compile(&hosted_here()).unwrap_or_else(|e| panic!("{e}"));
        let given = p.next_stored().map_err(|f| f.to_string()).unwrap().remove(0).1.to_vec();
        assert!(given.starts_with(&far_own::GIVEN.words()), "{given:?}");
    }
    // Here, a library of other features.
    {
        let side = start_hosted(&far_source(), "k");
        far::reach(machine, side.1, key("k"));
        let mut a = hosted_here();
        a.library.code_mut().features.clear();
        let refused = compile(&a).err().expect("a far side of other features is refused");
        let said = "it has `the library is built with the features planted` where this program has `the library is built with the features none`";
        assert!(refused.contains(&format!("machine `{machine}`")) && refused.contains(said), "{refused}");
    }
    // There, a changed copy of the source: its own component runs other code.
    let changed = Path::new(env!("CARGO_TARGET_TMPDIR")).join("far-hosted").join("far_own.rs");
    std::fs::create_dir_all(changed.parent().unwrap()).unwrap();
    let text = std::fs::read_to_string(far_source()).unwrap().replace("eye: [1.0, 2.0, 3.0]", "eye: [1.0, 2.0, 3.5]");
    if std::fs::read_to_string(&changed).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&changed, &text).unwrap();
    }
    let side = start_hosted(&changed, "k");
    far::reach(machine, side.1, key("k"));
    let refused = compile(&hosted_here()).err().expect("a far side of a changed source is refused");
    let said = "it has `the code of source/far_own.rs is ";
    assert!(refused.contains(&format!("machine `{machine}`")) && refused.contains(said), "{refused}");
    assert!(refused.contains(&format!("where this program has `the code of source/far_own.rs is {}`", mr_parts::host::derived(&far_source()).digest)), "{refused}");
}

/// A number, the same declaration whatever it is.
struct Given(u32);

impl DynNode for Given {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Arc::new(vec![self.0]) as Numbers);
    }
}

/// The hosted source's component, the eye's place a knob: at its default, the same view.
fn far_view() -> Component {
    let x = mr_core::KnobDecl { name: "x", default: Some(1.0), doc: "where the eye stands", ..Default::default() };
    Component { knobs: vec![x], new: mr_core::node_maker(|k| Box::new(ViewFrom(k.get("x") as f32))), ..far_own::given() }
}

struct ViewFrom(f32);

impl DynNode for ViewFrom {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mut view = far_own::GIVEN;
        view.eye[0] = self.0;
        io.put(0, view);
    }
}

/// The program's own component giving `n` on machine `machine`, read by `plus` here: made in
/// this process, so its code is not known.
fn own_on(machine: &str, n: u32) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let there = s.unit(&["cpu"]).named("there").on_machine(machine);
    let made = move || Component {
        outputs: vec![numbers("numbers")],
        functions: vec![FnDecl { writes: vec![Write::Output { port: 0, how: Out::One }], apis: vec!["scalar"], ..FnDecl::new("f", Domain::Once) }],
        ..Component::new("A number.", mr_core::node_maker(move |_| Box::new(Given(n))))
    };
    let given = s.own_node("my_number", made).named("given").within(there);
    let more = s.node("plus").named("more");
    more.read("numbers", given.out("numbers"));
    s.output(more.out("more")).named("o");
    s.assembled(library()).unwrap_or_else(|e| panic!("{e}"))
}

/// A component made in this process, its code not known, is refused from standing on a far
/// machine by name, before anything runs, by the caller and by the far side alike, saying how it
/// can stand there. (Before, a far side giving 8 where this program's own gives 7 was accepted,
/// and its value arrived.)
#[test]
fn a_component_whose_code_is_not_known_stands_on_no_far_machine() {
    let said = "on machine `far-unknown` it runs `my_number`, whose code the build did not derive";
    let how = "its program built from source through the host, or the component shipped in the library";
    let refused = compile(&own_on("far-unknown", 7)).err().expect("refused here");
    assert!(refused.contains("given") && refused.contains(said) && refused.contains(how), "{refused}");
    let serving = far::serve(None, key("k"), || Ok(own_on("far-unknown", 8)), compile);
    let refused = serving.expect_err("the far side refuses to serve it");
    assert!(refused.starts_with("given: ") && refused.contains(said) && refused.contains(how), "{refused}");
}

/// The far side running other than this program puts there is refused naming the line that
/// differs, both values in it: a setting given on one side only, a knob differing. Given the
/// same on both, the values are the one-machine program's.
#[test]
fn a_far_side_given_other_settings_is_refused_naming_the_node_and_both_values() {
    let set = ["cam=orthographic_camera", "given.x=3"];
    let mut one = compile(&rays_program(None, &set)).unwrap();
    let want = one.next_stored().unwrap().remove(0).1.to_vec();
    // Per case: the machine, the settings here and there, and the lines it has and this program
    // has where they differ.
    type Case<'a> = (&'a str, &'a [&'a str], &'a [&'a str], Option<[&'a str; 2]>);
    let (ortho, pinhole) = ("node cam runs orthographic_camera on unit there", "node cam runs pinhole_camera on unit there");
    let (three, five) = ("node given runs far_view on unit there, knobs x 3", "node given runs far_view on unit there, knobs x 5");
    let cases: [Case; 4] = [
        ("far-set-both", &set, &set, None),
        ("far-set-here", &set[..1], &[], Some([pinhole, ortho])),
        ("far-set-there", &[], &set[..1], Some([ortho, pinhole])),
        ("far-set-knob", &set, &["cam=orthographic_camera", "given.x=5"], Some([five, three])),
    ];
    for (machine, here, there, differs) in cases {
        let side = start_built(machine, "k", &["rays"].iter().chain(there).copied().collect::<Vec<_>>().join(","));
        far::reach(machine, side.1, key("k"));
        let made = compile(&rays_program(Some(machine), here));
        match differs {
            None => assert_eq!(made.unwrap().next_stored().unwrap().remove(0).1.to_vec(), want, "{machine}"),
            Some([has, ours]) => {
                let refused = made.err().expect("refused");
                let said = format!("machine `{machine}` runs other than this program puts there: it has `{has}` where this program has `{ours}`");
                assert!(refused.contains(&said), "{machine}: {refused}");
                assert!(refused.len() < 400, "{machine}: {} characters: {refused}", refused.len());
            }
        }
    }
}
