//! A type of members ([`crate::Parts::members`]), declared here alone: `pair`, its parts `a`
//! and `b` each a value of its own (one word), read by nodes reading one part each.
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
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
    let down = |w: &[u32], _| Box::new(T::new(w.first().copied().unwrap_or(0))) as Value;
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
    Port { name, ..variant(0) }.parts(Parts { parts: PARTS, variant: crate::variant(variant), stated: &[], members: true })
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
            pure: true,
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
            pure: true,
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
    p.frame().unwrap();
    let n = p.plan.nodes.iter().position(|n| n.id == id).unwrap();
    *p.slots[p.plan.nodes[n].slots[0]].native.as_ref().unwrap().downcast_ref().unwrap()
}

#[test]
fn a_node_reading_one_member_is_given_it_alone_and_a_member_nothing_reads_is_not_fed() {
    let text = "input p : pair\nnode r = read_a\nedge p -> r.p\noutput shown = r.out\n";
    let mut p = Program::compile(&Graph::parse(text).unwrap(), &lib()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.inputs(), [("p.a".to_string(), "pair a".to_string())]);
    p.set_input("p.a", &InputElement::of("pair a", &[]), vec![7]).unwrap();
    assert_eq!(shown(&mut p, "r"), 107);
    let both = "input p : pair\nnode r = read_a\nnode s = read_b\nedge p -> r.p\nedge p -> s.p\n\
                output shown = r.out\noutput also = s.out\n";
    let mut p = Program::compile(&Graph::parse(both).unwrap(), &lib()).unwrap_or_else(|e| panic!("{e:?}"));
    let names: Vec<String> = p.inputs().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["p.a", "p.b"]);
    p.set_input("p.b", &InputElement::of("pair b", &[]), vec![9]).unwrap();
    assert_eq!(shown(&mut p, "s"), 109);
}

#[test]
fn a_node_giving_members_makes_only_those_read_and_its_reader_gets_its_own() {
    let text = "node g = give\nnode r = read_b\nedge g.out -> r.p\noutput shown = r.out\n";
    let mut p = Program::compile(&Graph::parse(text).unwrap(), &lib()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(GIVEN.load(Ordering::SeqCst), 2, "only b is held, so only b is given");
    assert_eq!(shown(&mut p, "r"), 105);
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
            pure: true,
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
    let text = "input p : pair\nnode c = pass\nnode r = read_b\nedge p -> c.p\nedge c.out -> r.p\n\
                output shown = r.out\n";
    let mut p = Program::compile(&Graph::parse(text).unwrap(), &carrying()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.inputs(), [("p.b".to_string(), "pair b".to_string())], "only b is read through the carrier");
    p.set_input("p.b", &InputElement::of("pair b", &[]), vec![4]).unwrap();
    assert_eq!(shown(&mut p, "r"), 104);
}

#[test]
fn an_observed_edge_of_a_type_of_members_is_observed_as_each_member_under_its_own_name() {
    let text = "node g = give\nnode r = read_b\nedge g.out -> r.p observe seen\noutput shown = r.out\n";
    let mut p = Program::compile(&Graph::parse(text).unwrap(), &carrying()).unwrap_or_else(|e| panic!("{e:?}"));
    let mut names: Vec<String> = p.observed().into_iter().map(|o| o.0).collect();
    names.sort();
    assert_eq!(names, ["seen.a", "seen.b"], "an observed edge holds every part, each member observed");
    assert_eq!(p.made_from(), ["g.out -> r.p", "g.out -> r.p"], "each member made from the one edge");
    assert_eq!(OBSERVED.load(Ordering::SeqCst), 3, "both members are given for the observation");
    assert_eq!(shown(&mut p, "r"), 105);
}
