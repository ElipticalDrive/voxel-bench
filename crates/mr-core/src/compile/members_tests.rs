//! A type of members ([`crate::Parts::members`]), declared here alone: `pair`, its parts `a`
//! and `b` each a value of its own (one word), read by nodes reading one part each.
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::structure::Structure;
use crate::{Category, Parts, TypePart, input::InputElement};

/// The whole pair, as a node's code never sees it: its members are what is given.
struct Pair;
struct A(u32);
struct B(u32);

const PARTS: &[TypePart] = &[
    TypePart { name: "a", doc: "the first member", needs: &[] },
    TypePart { name: "b", doc: "the second member", needs: &[] },
];

/// A member: one word.
trait Word: Send + Sync + 'static {
    const CATEGORY: &'static str;
    fn new(w: u32) -> Self;
    fn get(&self) -> u32;
}
impl Word for A {
    const CATEGORY: &'static str = "pair a";
    fn new(w: u32) -> A {
        A(w)
    }
    fn get(&self) -> u32 {
        self.0
    }
}
impl Word for B {
    const CATEGORY: &'static str = "pair b";
    fn new(w: u32) -> B {
        B(w)
    }
    fn get(&self) -> u32 {
        self.0
    }
}

fn word<T: Word>() -> Port {
    let up = |v: &Value| vec![v.downcast_ref::<T>().expect("a member").get()];
    let down = |w: &[u32], _, _| Box::new(T::new(w.first().copied().unwrap_or(0))) as Value;
    Port::of::<T>("").category(Category::new(T::CATEGORY, "a member of a pair")).stored(crate::Stored::new(1, up, down))
}

fn variant(held: u32) -> Port {
    match held {
        1 => word::<A>(),
        2 => word::<B>(),
        _ => Port::of::<Pair>("").category(Category::new("pair", "two members")),
    }
}

fn pair(name: &'static str) -> Port {
    Port { name, ..variant(0) }.parts(Parts { parts: PARTS, variant: crate::variant(variant), stated: &[], members: true, input_knobs: &[] })
}

/// Reads the member `part` of its pair, and adds 100.
struct ReadOne(Option<usize>);
impl DynNode for ReadOne {
    fn call(&mut self, _: usize, io: &mut Io) {
        let m = self.0.expect("its member held");
        let v = io.value(m).expect("its member given");
        let w = v.downcast_ref::<A>().map(Word::get).or(v.downcast_ref::<B>().map(Word::get));
        io.put(0, w.expect("a member") + 100);
    }
}

fn read(part: &'static str) -> Component {
    Component {
        inputs: vec![pair("p").reads(part)],
        outputs: vec![num("out")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", match part {
            "a" => crate::node_maker(|k| Box::new(ReadOne(k.member_in(0, "a")))),
            _ => crate::node_maker(|k| Box::new(ReadOne(k.member_in(0, "b")))),
        })
    }
}

/// The members a `give` node was made to give, as bits (a: 1, b: 2).
static GIVEN: AtomicU32 = AtomicU32::new(0);

/// Gives a pair, a 3 and b 5, each member only where held.
struct Give(Option<usize>, Option<usize>);
impl DynNode for Give {
    fn call(&mut self, _: usize, io: &mut Io) {
        if let Some(a) = self.0 {
            io.put(a, A(3));
        }
        if let Some(b) = self.1 {
            io.put(b, B(5));
        }
    }
}

fn give(given: &'static AtomicU32) -> Component {
    Component {
        outputs: vec![pair("out").gives("a").gives("b")],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(|k| {
            let (a, b) = (k.member_out(0, "a"), k.member_out(0, "b"));
            given.store(u32::from(a.is_some()) | u32::from(b.is_some()) << 1, Ordering::SeqCst);
            Box::new(Give(a, b))
        }))
    }
}

fn lib() -> Library {
    Library::new(
        vec![
            ("read_a", crate::component_maker(|| read("a"))),
            ("read_b", crate::component_maker(|| read("b"))),
            ("give", crate::component_maker(|| give(&GIVEN))),
        ],
        vec![],
        apis(),
    )
}

fn shown(p: &mut Program, id: &str) -> u32 {
    p.next_values().unwrap();
    let n = p.plan.nodes.iter().position(|n| n.id == id).unwrap();
    *p.slots[p.plan.nodes[n].slots[0]].native.as_ref().unwrap().downcast_ref().unwrap()
}

/// The first value of output `name` that is not its empty value (0), asking until it came: an
/// output made apart arrives at its own pace (60 s bound a hang).
fn came(p: &mut Program, name: &str) -> u32 {
    let start = std::time::Instant::now();
    loop {
        let out = p.next_values().unwrap();
        let w = out.iter().find(|o| o.name == name).expect("an output").words.first().copied().unwrap_or(0);
        if w != 0 {
            return w;
        }
        assert!(start.elapsed().as_secs() < 60, "`{name}` never came");
    }
}

#[test]
fn a_node_reading_one_member_is_given_it_alone_and_a_member_nothing_reads_is_not_fed() {
    let text = |s: &Structure| {
        let p = s.input("pair").named("p");
        let r = s.node("read_a").named("r");
        r.read("p", p);
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &lib()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.inputs(), [("p.a".to_string(), "pair a".to_string())]);
    p.set_input("p.a", &InputElement::of("pair a", &[]), vec![7]).unwrap();
    assert_eq!(shown(&mut p, "r"), 107);
    let both = |s: &Structure| {
        let p = s.input("pair").named("p");
        let r = s.node("read_a").named("r");
        let s_2 = s.node("read_b").named("s");
        r.read("p", p);
        s_2.read("p", p);
        s.output(r.out("out")).named("shown");
        s.output(s_2.out("out")).named("also");
    };
    let mut p = Program::compile(&built(both), &lib()).unwrap_or_else(|e| panic!("{e:?}"));
    let names: Vec<String> = p.inputs().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["p.a", "p.b"]);
    p.set_input("p.b", &InputElement::of("pair b", &[]), vec![9]).unwrap();
    // `r` and `s` share only the input `p`, which joins no parts: each output is made apart.
    assert_eq!(came(&mut p, "also"), 109);
}

#[test]
fn a_node_giving_members_makes_only_those_read_and_its_reader_gets_its_own() {
    let text = |s: &Structure| {
        let g = s.node("give").named("g");
        let r = s.node("read_b").named("r");
        r.read("p", g.out("out"));
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &lib()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(GIVEN.load(Ordering::SeqCst), 2, "only b is held, so only b is given");
    assert_eq!(shown(&mut p, "r"), 105);
}

/// What a node giving a pair was told of its outputs, as bits: 1 its port of members read, 2 its
/// member `a`, 4 its member `b`.
static TOLD: AtomicU32 = AtomicU32::new(0);

/// [`Give`], asking which of its outputs are read.
struct Told(Give);
impl DynNode for Told {
    fn call(&mut self, f: usize, io: &mut Io) {
        let (a, b) = (self.0.0.expect("held"), self.0.1.expect("held"));
        let bits = [0, a, b].iter().enumerate().map(|(k, &p)| u32::from(io.wants(p)) << k).sum();
        TOLD.store(bits, Ordering::SeqCst);
        self.0.call(f, io);
    }
}

/// A member whose one reader nothing reads in turn: held, as its reader stands in the structure,
/// and kept nowhere, the node giving it told so; the member read is given.
#[test]
fn a_member_whose_reader_does_not_run_is_kept_nowhere() {
    static HELD: AtomicU32 = AtomicU32::new(0);
    let mut lib = lib();
    lib.components_mut().push(("told", crate::component_maker(|| Component {
        new: crate::node_maker(|k| Box::new(Told(Give(k.member_out(0, "a"), k.member_out(0, "b"))))),
        ..give(&HELD)
    })));
    let structure = built(|s| {
        let g = s.node("told").named("g");
        let (r, idle) = (s.node("read_b").named("r"), s.node("read_a").named("idle"));
        r.read("p", g.out("out"));
        idle.read("p", g.out("out"));
        s.output(r.out("out")).named("shown");
    });
    let mut p = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(shown(&mut p, "r"), 105);
    assert_eq!(TOLD.load(Ordering::SeqCst), 1 | 4, "the pair read for its member b");
    let g = p.plan.nodes.iter().find(|n| n.id == "g").unwrap();
    let kept: Vec<bool> = [0, 1].map(|k| p.slots[g.slots[g.knobs.members_out[k].2]].native.is_some()).to_vec();
    assert_eq!(kept, [false, true], "a kept nowhere, b kept");
}

/// A node giving a type of members is not run again while nothing it reads changed, nor is its
/// reader: the port of members itself holds no value in any run, so none is waited for there. What
/// the reader gives is given in every run.
#[test]
fn a_node_giving_a_member_is_not_run_again_unchanged() {
    static HELD: AtomicU32 = AtomicU32::new(0);
    let mut lib = lib();
    lib.components_mut().push(("still", crate::component_maker(|| give(&HELD))));
    let structure = built(|s| {
        let (g, r) = (s.node("still").named("g"), s.node("read_b").named("r"));
        r.read("p", g.out("out"));
        s.output(r.out("out")).named("shown");
    });
    let mut p = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let mut run = || (p.next_values().unwrap()[0].words.to_vec(), p.ran());
    assert_eq!(run(), (vec![105], vec!["g.f".to_string(), "r.f".to_string()]));
    assert_eq!(run(), (vec![105], vec![]), "given again, not worked out again");
}

/// The members the `give` node of [`carrying`] was made to give (as [`GIVEN`]).
static OBSERVED: AtomicU32 = AtomicU32::new(0);

/// Hands its pair on, member by member, each where held: the members its reader reads.
struct Pass(Vec<(usize, usize)>);
impl DynNode for Pass {
    fn call(&mut self, _: usize, io: &mut Io) {
        for &(i, o) in &self.0 {
            let v = io.value(i).expect("its member given");
            match (v.downcast_ref::<A>(), v.downcast_ref::<B>()) {
                (Some(a), _) => io.put(o, A(a.get())),
                (_, Some(b)) => io.put(o, B(b.get())),
                _ => panic!("a member"),
            }
        }
    }
}

fn pass() -> Component {
    Component {
        inputs: vec![pair("p")],
        outputs: vec![pair("out").carries("p")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(|k| {
            let held = ["a", "b"].iter().filter_map(|m| Some((k.member_in(0, m)?, k.member_out(0, m)?)));
            Box::new(Pass(held.collect()))
        }))
    }
}

fn carrying() -> Library {
    Library::new(
        vec![
            ("read_a", crate::component_maker(|| read("a"))),
            ("read_b", crate::component_maker(|| read("b"))),
            ("give", crate::component_maker(|| give(&OBSERVED))),
            ("pass", crate::component_maker(pass)),
        ],
        vec![],
        apis(),
    )
}

#[test]
fn a_node_carrying_a_type_of_members_hands_on_the_members_its_readers_read_alone() {
    let text = |s: &Structure| {
        let p = s.input("pair").named("p");
        let c = s.node("pass").named("c");
        let r = s.node("read_b").named("r");
        c.read("p", p);
        r.read("p", c.out("out"));
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &carrying()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.inputs(), [("p.b".to_string(), "pair b".to_string())], "only b is read through the carrier");
    p.set_input("p.b", &InputElement::of("pair b", &[]), vec![4]).unwrap();
    assert_eq!(shown(&mut p, "r"), 104);
}

#[test]
fn an_observed_edge_of_a_type_of_members_is_observed_as_each_member_under_its_own_name() {
    let text = |s: &Structure| {
        let g = s.node("give").named("g");
        let r = s.node("read_b").named("r");
        r.read("p", g.out("out")).observe("seen");
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &carrying()).unwrap_or_else(|e| panic!("{e:?}"));
    let mut names: Vec<String> = p.observed().into_iter().map(|o| o.0).collect();
    names.sort();
    assert_eq!(names, ["seen.a", "seen.b"], "an observed edge holds every part, each member observed");
    assert_eq!(p.made_from(), ["g.out -> r.p", "g.out -> r.p"], "each member made from the one edge");
    assert_eq!(OBSERVED.load(Ordering::SeqCst), 3, "both members are given for the observation");
    assert_eq!(shown(&mut p, "r"), 105);
}

// A type of members whose members have parts of their own: `nest`, its member `inner` a type
// of members again (`u`, `v`: one word each), its member `plain` a word with a part on demand
// (`extra`, a second word).
struct Nest;
struct Inner;
struct U(u32);
struct V(u32);
struct Plain(u32);
struct PlainExtra(u32, u32);

const NEST: &[TypePart] = &[
    TypePart { name: "inner", doc: "a member of members", needs: &[] },
    TypePart { name: "plain", doc: "a member with a part on demand", needs: &[] },
];
const INNER: &[TypePart] = &[
    TypePart { name: "u", doc: "the first member of the inner member", needs: &[] },
    TypePart { name: "v", doc: "the second member of the inner member", needs: &[] },
];
const PLAIN: &[TypePart] = &[TypePart { name: "extra", doc: "a second word", needs: &[] }];

impl Word for U {
    const CATEGORY: &'static str = "nest inner u";
    fn new(w: u32) -> U {
        U(w)
    }
    fn get(&self) -> u32 {
        self.0
    }
}
impl Word for V {
    const CATEGORY: &'static str = "nest inner v";
    fn new(w: u32) -> V {
        V(w)
    }
    fn get(&self) -> u32 {
        self.0
    }
}
impl Word for Plain {
    const CATEGORY: &'static str = "nest plain";
    fn new(w: u32) -> Plain {
        Plain(w)
    }
    fn get(&self) -> u32 {
        self.0
    }
}

fn plain_variant(held: u32) -> Port {
    match held {
        0 => word::<Plain>(),
        _ => {
            let up = |v: &Value| {
                let p = v.downcast_ref::<PlainExtra>().expect("a plain word with its extra");
                vec![p.0, p.1]
            };
            let down = |w: &[u32], _, _| Box::new(PlainExtra(w[0], w[1])) as Value;
            Port::of::<PlainExtra>("").category(Category::new("nest plain extra", "a word and its extra")).stored(crate::Stored::new(2, up, down))
        }
    }
}

fn inner_variant(held: u32) -> Port {
    match held {
        1 => word::<U>(),
        2 => word::<V>(),
        _ => Port::of::<Inner>("").category(Category::new("nest inner", "two members")),
    }
}

fn nest_variant(held: u32) -> Port {
    match held {
        1 => inner_variant(0).parts(Parts { parts: INNER, variant: crate::variant(inner_variant), stated: &[], members: true, input_knobs: &[] }),
        2 => plain_variant(0).parts(Parts { parts: PLAIN, variant: crate::variant(plain_variant), stated: &[], members: false, input_knobs: &[] }),
        _ => Port::of::<Nest>("").category(Category::new("nest", "a member of members and a member with a part")),
    }
}

fn nest(name: &'static str) -> Port {
    Port { name, ..nest_variant(0) }.parts(Parts { parts: NEST, variant: crate::variant(nest_variant), stated: &[], members: true, input_knobs: NEST_KNOBS })
}

/// The knobs of a nest's input node, acting on its member of a member `inner.u`: `set` makes it
/// `set` + 10 `also`, seeing both; `also` alone does nothing of its own.
const NEST_KNOBS: &[crate::InputKnob] = &[
    crate::InputKnob {
        knob: crate::KnobDecl { name: "set", doc: "u made this plus ten times `also`", ..crate::KnobDecl::NONE },
        apply: |w, _, knobs| {
            let of = |name: &str| knobs.iter().find(|k| k.0 == name).map_or(0.0, |k| k.1);
            w[0] = (of("set") + 10.0 * of("also")) as u32;
        },
        member: "inner.u",
        recompiles: false,
        widens: false,
    },
    crate::InputKnob {
        knob: crate::KnobDecl { name: "also", doc: "read by `set`", ..crate::KnobDecl::NONE },
        apply: |_, _, _| {},
        member: "inner.u",
        recompiles: false,
        widens: false,
    },
];

/// Reads one value (`U`, `V`, `Plain` as their word, `PlainExtra` as ten times the word and
/// its extra), and adds 100.
struct ReadNested(Option<usize>);
impl DynNode for ReadNested {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.value(self.0.expect("its member held")).expect("its member given");
        let w = (v.downcast_ref::<U>().map(Word::get))
            .or(v.downcast_ref::<V>().map(Word::get))
            .or(v.downcast_ref::<Plain>().map(Word::get))
            .or(v.downcast_ref::<PlainExtra>().map(|p| p.0 * 10 + p.1));
        io.put(0, w.expect("a member") + 100);
    }
}

/// Reads the part `path` of its nest (`inner.u`, `plain` or `plain.extra`); its code finds the
/// member read by `at`.
fn read_nested(path: &'static str, at: fn(&crate::Knobs) -> Option<usize>) -> Component {
    Component {
        inputs: vec![nest("n").reads(path)],
        outputs: vec![num("out")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(move |k| Box::new(ReadNested(at(k)))))
    }
}

/// What the `give_nest` node was made to give, as bits: u 1, v 2, plain 4, its extra 8.
static NESTED: AtomicU32 = AtomicU32::new(0);

/// Gives a nest (u 3, v 5, plain 6 with extra 7), each member and part only where held.
struct GiveNest(Option<usize>, Option<usize>, Option<(usize, bool)>);
impl DynNode for GiveNest {
    fn call(&mut self, _: usize, io: &mut Io) {
        if let Some(u) = self.0 {
            io.put(u, U(3));
        }
        if let Some(v) = self.1 {
            io.put(v, V(5));
        }
        match self.2 {
            Some((p, true)) => io.put(p, PlainExtra(6, 7)),
            Some((p, false)) => io.put(p, Plain(6)),
            None => {}
        }
    }
}

fn give_nest() -> Component {
    Component {
        outputs: vec![nest("out").gives("inner.u").gives("inner.v").gives("plain").gives("plain.extra")],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(|k| {
            let inner = k.member_out(0, "inner");
            let (u, v) = (inner.and_then(|i| k.member_out(i, "u")), inner.and_then(|i| k.member_out(i, "v")));
            let plain = k.member_out(0, "plain").map(|p| (p, k.output_holds(p, "extra")));
            let bits = [u.is_some(), v.is_some(), plain.is_some(), plain.is_some_and(|p| p.1)];
            NESTED.store(bits.iter().enumerate().fold(0, |m, (b, &on)| m | u32::from(on) << b), Ordering::SeqCst);
            Box::new(GiveNest(u, v, plain))
        }))
    }
}

fn nested() -> Library {
    Library::new(
        vec![
            ("read_u", crate::component_maker(|| read_nested("inner.u", |k| k.member_in(k.member_in(0, "inner")?, "u")))),
            ("read_plain", crate::component_maker(|| read_nested("plain", |k| k.member_in(0, "plain")))),
            ("read_extra", crate::component_maker(|| read_nested("plain.extra", |k| k.member_in(0, "plain")))),
            ("give_nest", crate::component_maker(give_nest)),
        ],
        vec![],
        apis(),
    )
}

/// A node reading `read` of what `give_nest` gives: what the giver was made to give, what the
/// reader shows, and the edges of the program (as [`Program::made_from`]).
fn given_and_shown(read: &str) -> (u32, u32, Vec<String>) {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let text = |s: &Structure| {
        let g = s.node("give_nest").named("g");
        let r = s.node(read).named("r");
        r.read("n", g.out("out"));
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &nested()).unwrap_or_else(|e| panic!("{e:?}"));
    let given = NESTED.load(Ordering::SeqCst);
    (given, shown(&mut p, "r"), p.made_from())
}

#[test]
fn a_member_that_is_a_type_of_members_stands_as_its_own_members_held_in_turn() {
    let text = |s: &Structure| {
        let n = s.input("nest").named("n");
        let r = s.node("read_u").named("r");
        r.read("n", n);
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &nested()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.inputs(), [("n.inner.u".to_string(), "nest inner u".to_string())], "only the member of the member read is fed");
    p.set_input("n.inner.u", &InputElement::of("nest inner u", &[]), vec![7]).unwrap();
    assert_eq!(shown(&mut p, "r"), 107);
}

#[test]
fn a_member_with_a_part_on_demand_holds_it_only_where_it_is_read() {
    let edge = || vec!["g.out -> r.n".to_string()];
    assert_eq!(given_and_shown("read_plain"), (4, 106, edge()), "plain alone, without its extra");
    assert_eq!(given_and_shown("read_extra"), (4 | 8, 167, edge()), "plain with its extra");
    let text = |s: &Structure| {
        let n = s.input("nest").named("n");
        let r = s.node("read_extra").named("r");
        r.read("n", n);
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &nested()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.inputs(), [("n.plain".to_string(), "nest plain".to_string())]);
    p.set_input("n.plain", &InputElement::of("nest plain", &["extra"]), vec![2, 3]).unwrap();
    assert_eq!(shown(&mut p, "r"), 123);
}

#[test]
fn a_part_of_a_member_nobody_reads_is_neither_given_nor_fed() {
    let edge = vec!["g.out -> r.n".to_string()];
    assert_eq!(given_and_shown("read_u"), (1, 103, edge), "u alone, on one edge: neither v nor plain is given");
}

#[test]
fn knobs_a_type_of_members_states_act_on_the_member_they_name_seeing_every_knob_of_the_node() {
    let set = |p: &mut Program| p.set_input("n.inner.u", &InputElement::of("nest inner u", &[]), vec![7]).unwrap();
    let shown_with = |fields: &[(&str, i32)]| {
        let text = |s: &Structure| {
            let mut n = s.input("nest").named("n");
            for &(name, value) in fields {
                n = n.field(name, value);
            }
            let r = s.node("read_u").named("r");
            r.read("n", n);
            s.output(r.out("out")).named("shown");
        };
        let mut p = Program::compile(&built(text), &nested()).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(p.inputs(), [("n.inner.u".to_string(), "nest inner u".to_string())]);
        let given = shown(&mut p, "r");
        set(&mut p);
        (given, shown(&mut p, "r"))
    };
    assert_eq!(shown_with(&[]), (100, 107), "at their defaults, as given");
    assert_eq!(shown_with(&[("also", 2)]), (120, 120), "`set` runs at its default, `also` being off its own");
    assert_eq!(shown_with(&[("set", 3), ("also", 2)]), (123, 123));
    // A knob reaches no member but the one it names.
    let text = |s: &Structure| {
        let n = s.input("nest").named("n").field("set", 3);
        let r = s.node("read_plain").named("r");
        r.read("n", n);
        s.output(r.out("out")).named("shown");
    };
    let mut p = Program::compile(&built(text), &nested()).unwrap_or_else(|e| panic!("{e:?}"));
    p.set_input("n.plain", &InputElement::of("nest plain", &[]), vec![6]).unwrap();
    assert_eq!(shown(&mut p, "r"), 106);
}

/// The grid of one row as wide as the first word of what states it.
static ROW: crate::Shape = crate::Shape::new(|w| [w.first().copied().unwrap_or(0), 1]);

/// Its set of sevens, one per index of the grid its call knows, written as `how`.
fn row(how: Out) -> Component {
    struct Row;
    impl DynNode for Row {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put::<Set>(0, vec![7; io.extent[0] as usize]);
        }
    }
    let mut c = Component { inputs: vec![num("beside"), pair("p").reads("a")], outputs: vec![set_port("out")], ..read("a") };
    c.functions[0].reads = vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }];
    c.functions[0].writes = vec![Write::Output { port: 0, how }];
    Component { new: crate::node_maker(|_| Box::new(Row)), ..c }
}

/// The size of a grid written whole or scattered into, stated from an input of a type of members,
/// is stated from the member read, as that of a grid a function runs over is: known to the call,
/// and to whoever reads the grid late.
#[test]
fn a_grid_written_is_sized_by_the_one_member_read() {
    let size = crate::Extent { input: 1, shape: &ROW };
    for how in [Out::Whole(size), Out::Scatter(crate::Combine::Unique, size)] {
        let mut lib = lib();
        lib.components_mut().push(("row", crate::component_maker(move || row(how))));
        lib.components_mut().push(("source", crate::component_maker(|| component(false, num("out")))));
        lib.components_mut().push(("length", crate::component_maker(length)));
        let structure = built(|s| {
            let p = s.input("pair").named("p");
            let row = s.node("row").named("row");
            row.read("beside", s.node("source").named("beside").out("out"));
            row.read("p", p);
            let now = s.node("length").named("now");
            now.read("in", row.out("out"));
            let before = s.node("length").named("before");
            before.read("in", row.out("out")).late();
            s.output(now.out("out")).named("now");
            s.output(before.out("out")).named("before");
        });
        let mut p = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
        for (wide, lengths) in [(3, [3, 3]), (5, [5, 5]), (5, [5, 5])] {
            p.set_input("p.a", &InputElement::of("pair a", &[]), vec![wide]).unwrap();
            let out = p.next_values().unwrap();
            let of = |name: &str| out.iter().find(|o| o.name == name).unwrap().words[0];
            assert_eq!([of("now"), of("before")], lengths, "{how:?}, {wide} wide");
        }
    }
}
