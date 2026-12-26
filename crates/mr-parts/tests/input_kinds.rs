//! A node type's contract: every input any component of it can have, each of one of four kinds
//! (in every component or in some, needed by all that have it or by some of those), and every
//! output, given by every component or by some. With one planted type having an input of each
//! kind and an output some give (what a technique hands on to itself): what a component states
//! is held to the kind; a structure is held to what the component standing there needs; a
//! component lacking an input stands in its edge's place and back; and the check feeds an input
//! to the one having it, and compares an output its reference does not give with nothing,
//! saying so.
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use mr_core::check::{Sampling, Score, check};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::structure::{Settings, Structure};
use mr_core::{Access, BuiltStructure, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Library, MetaField, Out, Port, Program, Read, Write, component_of};
use mr_testing::{built, ports::{retain_inputs, retain_outputs}, stored_words};

mod adds {
    type Words = Vec<u32>;
    mr_core::node_type! {
        Adds: "The sum of the first words given.";
        takes { first: Words }
        takes_if_given { second: Words }
        may_need { third: Words, last: Words }
        may_take { fourth: Words }
        gives { sum: Words }
        may_give { next: Words }
        form: &[mr_core::MetaField::IS_COMPARED],
    }
}

mod words {
    mr_core::node_type! {
        Listed: "Gives a list of words.";
        takes {}
        gives { words: Vec<u32> }
        form: super::FORM,
    }
}

const FORM: &[MetaField] = &[MetaField::IS_SOURCE];
const REFERENCE: &[(&str, &str)] = &[("is", "reference")];
const TECHNIQUE: &[(&str, &str)] = &[("is", "technique")];

fn list(name: &'static str) -> Port {
    mr_parts::planted::list(name, mr_parts::planted::apis(&mr_parts::library())).generators(&["listed"])
}

fn native() -> Vec<&'static str> {
    vec![mr_parts::planted::apis(&mr_parts::library()).0]
}

/// Two words, the first its knob `seed`, another each run where `moves`.
struct Listed {
    first: u32,
    moves: u32,
}

impl DynNode for Listed {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, vec![self.first, 7]);
        self.first += self.moves;
    }
}

fn listed() -> Component {
    Component {
        outputs: vec![list("words")],
        knobs: vec![
            KnobDecl { name: "seed", default: Some(1.0), doc: "the first word", ..Default::default() },
            KnobDecl { name: "moves", default: Some(0.0), doc: "how much more it is each run", ..Default::default() },
        ],
        functions: vec![FnDecl { writes: vec![Write::Output { port: 0, how: Out::One }], apis: native(), pure: false, ..FnDecl::new("list", Domain::Once) }],
        meta: &[("is", "generator")],
        ..Component::new("Planted: two words.", mr_core::node_maker(|k| Box::new(Listed { first: k.get("seed") as u32, moves: k.get("moves") as u32 })))
    }
}

/// The sum of the first words of the inputs it adds, those given.
struct Adding(Vec<bool>);

impl DynNode for Adding {
    fn call(&mut self, _: usize, io: &mut Io) {
        let first = |i: usize| io.value(i).map_or(0, |_| io.input::<Vec<u32>>(i)[0]);
        let sum = self.0.iter().enumerate().filter(|(_, adds)| **adds).map(|(i, _)| first(i)).sum::<u32>();
        io.put(0, vec![sum]);
    }
}

/// What a component does with an input it has: adds it where given, or reads it and adds nothing.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    Adds,
    Reads,
}
use Does::{Adds, Reads};

/// A component stating `meta`, having `inputs`.
fn adding(meta: &'static [(&'static str, &'static str)], inputs: Vec<(Port, Does)>) -> Component {
    let adds: Vec<bool> = inputs.iter().map(|(_, does)| *does == Adds).collect();
    let added = adds.clone();
    let reads = (0..inputs.len()).map(|input| Read::Input { input, how: Access::AtAny }).collect();
    let known = move || {
        let answer = |name, by: u32| {
            let words: Vec<u32> = (0..added.len() as u32).map(|i| by * 10u32.pow(i)).collect();
            let sum = words.iter().zip(&added).filter(|(_, adds)| **adds).map(|(w, _)| *w).sum::<u32>();
            Known { name, at: vec![], frames: vec![Frame { inputs: words.iter().map(|w| given(vec![*w])).collect(), expect: vec![Some(Expect::stored(vec![sum]))] }] }
        };
        vec![answer("ones", 1), answer("threes", 3)]
    };
    Component {
        inputs: inputs.into_iter().map(|(p, _)| p).collect(),
        outputs: vec![list("sum")],
        functions: vec![FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], apis: native(), ..FnDecl::new("add", Domain::Once) }],
        meta,
        known: if meta == REFERENCE { mr_core::known_maker(known) } else { mr_core::known_maker(mr_core::known::none) },
        ..Component::new("Planted: a sum.", mr_core::node_maker(move |_| Box::new(Adding(adds.clone()))))
    }
}

/// Having an input of each kind, needing all but the fourth.
fn whole() -> Component {
    adding(TECHNIQUE, vec![(list("first"), Adds), (list("second"), Adds), (list("third"), Adds), (list("fourth").optional(), Adds)])
}

/// Having those every component has, needing the first alone.
fn bare() -> Component {
    adding(TECHNIQUE, vec![(list("first"), Adds), (list("second").optional(), Adds)])
}

/// The sum of the first two, reusing the one of the run before where they are the same: what it
/// gave then, handed on to itself, is the two and their sum. `reused` counts those runs.
struct Reusing(Arc<AtomicU32>);

impl DynNode for Reusing {
    fn call(&mut self, _: usize, io: &mut Io) {
        let of = |i: usize| io.value(i).map_or(0, |_| io.input::<Vec<u32>>(i)[0]);
        let now = [of(0), of(1)];
        let last = io.input::<Vec<u32>>(2);
        let sum = match last[..] {
            [a, b, sum] if [a, b] == now => {
                self.0.fetch_add(1, Ordering::Relaxed);
                sum
            }
            _ => now[0] + now[1],
        };
        io.put(0, vec![sum]);
        io.put(1, vec![now[0], now[1], sum]);
    }
}

fn reusing(reused: Arc<AtomicU32>) -> Component {
    let mut c = adding(TECHNIQUE, vec![(list("first"), Adds), (list("second").optional(), Adds), (list("last"), Reads)]);
    c.outputs.push(list("next"));
    c.functions[0].writes.push(Write::Output { port: 1, how: Out::One });
    c.new = mr_core::node_maker(move |_| Box::new(Reusing(reused.clone())));
    c
}

fn library(components: Vec<(&'static str, mr_core::MakeComponent)>) -> Library {
    let mut lib = mr_parts::library();
    lib.types_mut().extend([("planted_adds", adds::node_type as mr_core::MakeNodeType), ("planted_listed", words::node_type)]);
    lib.components_mut().extend([
        ("listed", component_of::<words::Listed<'static>>(listed)),
        // The same as a source a structure may hold, which a generator is not.
        ("words", component_of::<words::Listed<'static>>(|| Component { meta: TECHNIQUE, ..listed() })),
    ]);
    lib.components_mut().extend(components);
    lib
}

fn of_type(make: impl Fn() -> Component + Send + Sync + 'static) -> mr_core::MakeComponent {
    component_of::<adds::Adds<'static>>(make)
}

/// What a component states of each input and output is held to the kind its type names it by, the
/// port named where it does not fit.
#[test]
fn a_component_states_what_its_type_allows() {
    let lib = library(vec![("whole", of_type(whole)), ("bare", of_type(bare)), ("reusing", of_type(|| reusing(Arc::default())))]);
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    let said = |from: fn() -> Component, change: &dyn Fn(&mut Component)| {
        let mut c = from();
        c.is = adds::node_type().is;
        change(&mut c);
        mr_core::meta::refusal(&lib, "odd", &c)
    };
    let without = |name: &'static str| move |c: &mut Component| retain_inputs(c, |p| p.name != name);
    let spared = |name: &'static str| move |c: &mut Component| c.inputs.iter_mut().filter(|p| p.name == name).for_each(|p| *p = p.clone().optional());
    let of_group = |name: &'static str| move |c: &mut Component| c.inputs.iter_mut().filter(|p| p.name == name).for_each(|p| *p = p.clone().one_of("either"));
    let needed = |name: &'static str| move |c: &mut Component| c.inputs.iter_mut().filter(|p| p.name == name).for_each(|p| *p = list(p.name));
    let ty = adds::node_type();
    let words = lib.component("listed").unwrap().outputs[0].category_name();
    let names = ty.inputs.iter().map(|i| format!("`{}` ({words}){}", i.name, i.kind())).collect::<Vec<_>>().join("; ");
    let odd = |why: String| Some(format!("component `odd` of node type `planted_adds`: {why}"));
    let lacks = |name: &str| odd(format!("it has the input `{name}` ({words}) of its type 0 times, not once"));
    let needs = |name: &str| odd(format!("it can do without its input `{name}`, which its type says every component having it needs"));
    // In every component and needed by all.
    assert_eq!(said(whole, &without("first")), lacks("first"));
    assert_eq!(said(whole, &spared("first")), needs("first"));
    assert_eq!(said(whole, &of_group("first")), needs("first"));
    // In every component and needed by some.
    assert_eq!(said(whole, &without("second")), lacks("second"));
    assert_eq!((said(whole, &spared("second")), said(bare, &needed("second"))), (None, None));
    // In some and needed by all that have it.
    assert_eq!(said(whole, &without("third")), None);
    assert_eq!(said(whole, &spared("third")), needs("third"));
    // In some and needed by some of those.
    assert_eq!((said(whole, &without("fourth")), said(whole, &needed("fourth"))), (None, None));
    // One the type does not name, though the component can do without it; one given twice.
    assert_eq!(said(bare, &|c| c.inputs.push(list("fifth").optional())), odd(format!("its input `fifth` ({words}) is none its type names: {names}")));
    assert_eq!(said(whole, &|c| c.inputs.push(list("fourth"))), odd(format!("it has the input `fourth` ({words}) of its type 2 times, not once")));
    // Outputs: one every component gives, one some give, one the type does not name.
    assert_eq!(said(whole, &|c| retain_outputs(c, |_| false)), odd(format!("it has the output `sum` ({words}) of its type 0 times, not once")));
    let given_too = |c: &mut Component| {
        c.outputs.push(list("next"));
        c.functions[0].writes.push(Write::Output { port: 1, how: Out::One });
    };
    assert_eq!(said(whole, &given_too), None);
    let gives = format!("`sum` ({words}); `next` ({words}), given by some components");
    assert_eq!(said(whole, &|c| c.outputs.push(list("more"))), odd(format!("its output `more` ({words}) is none its type names: {gives}")));
}

/// `component` as `n`, its input of index `k` in the type's order fed `10^k` where `fed` says.
fn summed(component: &str, fed: &[&str]) -> BuiltStructure {
    built(|s| {
        let n = s.node(component).named("n");
        for (k, input) in ["first", "second", "third", "fourth"].iter().enumerate().filter(|(_, i)| fed.contains(i)) {
            let from = s.node("words").named(&format!("of_{input}"));
            from.knob("seed", 10f64.powi(k as i32));
            n.read(input, from.out("words"));
        }
        s.output(n.out("sum")).named("sum");
    })
}

fn refusals(g: &BuiltStructure, lib: &Library) -> Vec<String> {
    Program::compile(g, lib).err().into_iter().flatten().map(|e| e.to_string()).collect()
}

/// A structure leaving unconnected an input the component there needs is refused by the input's
/// name, whichever kind its type names it by; one it does not need may be left.
#[test]
fn an_input_its_component_needs_is_connected_or_refused_by_name() {
    let lib = library(vec![("whole", of_type(whole)), ("bare", of_type(bare))]);
    const ALL: [&str; 4] = ["first", "second", "third", "fourth"];
    for (component, needs) in [("whole", &ALL[..3]), ("bare", &ALL[..1])] {
        for (k, left) in ALL.iter().enumerate() {
            let fed: Vec<&str> = ALL.into_iter().filter(|i| i != left).collect();
            let g = summed(component, &fed);
            if needs.contains(left) {
                let said = refusals(&g, &lib);
                assert!(said.len() == 1 && said[0].contains(&format!("needs input `{left}`, which is not connected")), "{component} without {left}: {said:?}");
                continue;
            }
            let has = if component == "whole" { 1111 } else { 11 };
            let less = if component == "whole" || k < 2 { 10u32.pow(k as u32) } else { 0 };
            assert_eq!(stored_words(&mut Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{component} without {left}: {e:?}")))["sum"], [has - less]);
        }
    }
}

/// An input of either kind only some components have, connected, waits where a component lacking
/// it is put, one the component before needed too: its edge is held, unread, and read again by
/// the component put back. One the type does not name is refused.
#[test]
fn an_edge_waits_for_a_component_having_its_input_of_either_kind() {
    let lib = library(vec![("whole", of_type(whole)), ("bare", of_type(bare))]);
    let first = summed("whole", &["first", "second", "third", "fourth"]);
    let mut g = first.clone();
    for (component, sum) in [("whole", 1111), ("bare", 11), ("whole", 1111)] {
        Settings::parse([format!("n={component}").as_str()]).unwrap().apply(&mut g, &lib, &[]).unwrap();
        assert_eq!(g.edges, first.edges, "{component}");
        let mut p = Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{component}: {e:?}"));
        assert_eq!(stored_words(&mut p)["sum"], [sum], "{component}");
        let read: Vec<bool> = ["n.third", "n.fourth"].iter().map(|to| p.edges().iter().any(|e| e.edge.contains(to))).collect();
        assert_eq!(read, [component == "whole"; 2], "{component}");
    }
    assert_eq!(g, first);
    g.edges[3].to.port = "fifth".into();
    let said = refusals(&g, &lib);
    assert!(said.iter().any(|e| e.contains("no input `fifth`")), "{said:?}");
}

/// A technique handing its results on to itself.
fn itself(s: &Structure, moves: f64) {
    let from = s.node("words").named("from");
    from.knob("seed", 5.0).knob("moves", moves);
    let n = s.node("reusing").named("n");
    n.read("first", from.out("words"));
    n.read("last", n.out("next")).late();
    s.output(n.out("sum")).named("sum");
}

/// An output only a technique gives, fed late into its own node: it reuses its result of the run
/// before while what it is given stays. A component having neither stands there, both ends of the
/// edge lacking, and the technique put back reads it again; another node reading that output of
/// it is refused by the output's name.
#[test]
fn a_technique_hands_its_results_on_to_itself() {
    let reused = Arc::new(AtomicU32::new(0));
    let counted = reused.clone();
    let lib = library(vec![("bare", of_type(bare)), ("reusing", of_type(move || reusing(counted.clone())))]);
    let g = built(|s| itself(s, 0.0));
    let run = |g: &BuiltStructure| {
        let before = reused.load(Ordering::Relaxed);
        let mut p = Program::compile(g, &lib).unwrap_or_else(|e| panic!("{e:?}"));
        let sums: Vec<u32> = (0..4).map(|_| stored_words(&mut p)["sum"][0]).collect();
        (sums, reused.load(Ordering::Relaxed) - before)
    };
    assert_eq!(run(&g), (vec![5; 4], 3));
    assert_eq!(run(&built(|s| itself(s, 1.0))), (vec![5, 6, 7, 8], 0));
    let mut swapped = g.clone();
    for (component, reuses) in [("bare", 0), ("reusing", 3)] {
        Settings::parse([format!("n={component}").as_str()]).unwrap().apply(&mut swapped, &lib, &[]).unwrap();
        assert_eq!(run(&swapped), (vec![5; 4], reuses), "{component}");
    }
    assert_eq!(swapped, g);
    let read = |component: &str| {
        built(|s| {
            let from = s.node("words").named("from");
            let n = s.node(component).named("n");
            n.read("first", from.out("words"));
            s.output(n.out("next")).named("next");
        })
    };
    let said = refusals(&read("bare"), &lib);
    assert!(said.iter().any(|e| e.contains("no output `next`")), "{said:?}");
}

fn checked(reference: fn() -> Component, technique: mr_core::MakeComponent) -> Score {
    let lib = library(vec![("adds_reference", of_type(reference)), ("technique", technique)]);
    let scores = check(&lib, "technique", &Sampling { seeds: vec![1, 2], frames: 2, ways: Sampling::WAYS });
    let [score] = &scores[..] else { panic!("{} scores", scores.len()) };
    score.clone()
}

fn fraction(s: &Score) -> f64 {
    let i = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
    assert!(i.total > 0, "{s}");
    i.fraction()
}

/// An input needed by all that have it is fed to the one having it, be it the technique or its
/// reference alone: each is right whatever it reads there, and wrong where it adds it.
#[test]
fn an_input_one_of_the_two_lacks_is_fed_to_the_other_alone() {
    fn plain() -> Component {
        Component { meta: REFERENCE, ..adding(REFERENCE, vec![(list("first"), Adds), (list("second"), Adds)]) }
    }
    fn more(meta: &'static [(&'static str, &'static str)], does: Does) -> Component {
        adding(meta, vec![(list("first"), Adds), (list("second"), Adds), (list("third"), does)])
    }
    let plainly = || of_type(|| Component { known: mr_core::known_maker(mr_core::known::none), meta: TECHNIQUE, ..plain() });
    assert_eq!(fraction(&checked(plain, of_type(|| more(TECHNIQUE, Reads)))), 1.0);
    assert_eq!(fraction(&checked(plain, of_type(|| more(TECHNIQUE, Adds)))), 0.0);
    assert_eq!(fraction(&checked(|| more(REFERENCE, Reads), plainly())), 1.0);
    assert_eq!(fraction(&checked(|| more(REFERENCE, Adds), plainly())), 0.0);
}

/// An output only some components give is compared with nothing where the reference does not
/// give it, right or wrong, and the score and its verdict say so; where the reference gives it,
/// it is compared as any other.
#[test]
fn an_output_no_reference_gives_is_compared_with_nothing_and_said() {
    fn reference() -> Component {
        adding(REFERENCE, vec![(list("first"), Adds), (list("second").optional(), Adds)])
    }
    fn giving() -> Component {
        struct Both;
        impl DynNode for Both {
            fn call(&mut self, _: usize, io: &mut Io) {
                let of = |i: usize| io.value(i).map_or(0, |_| io.input::<Vec<u32>>(i)[0]);
                let (a, b) = (of(0), of(1));
                io.put(0, vec![a + b]);
                io.put(1, vec![a, b, 0]);
            }
        }
        let mut c = reference();
        c.outputs.push(list("next"));
        c.functions[0].writes.push(Write::Output { port: 1, how: Out::One });
        c.new = mr_core::node_maker(|_| Box::new(Both));
        c.known = mr_core::known_maker(|| {
            let answer = |name, a: u32, b: u32| {
                let expect = vec![Some(Expect::stored(vec![a + b])), Some(Expect::stored(vec![a, b, 0]))];
                Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(vec![a]), given(vec![b])], expect }] }
            };
            vec![answer("one and two", 1, 2), answer("five and three", 5, 3)]
        });
        c
    }
    let technique = || of_type(|| reusing(Arc::default()));
    let outputs = |s: &Score| s.outcome.as_ref().unwrap().outputs.iter().map(|o| o.output.clone()).collect::<Vec<_>>();
    let s = checked(reference, technique());
    assert_eq!((fraction(&s), &s.uncompared[..], outputs(&s)), (1.0, &["next"][..], vec!["sum".to_string()]), "{s}");
    let verdict = mr_core::guard::Records::default().judge(&library(vec![]), std::slice::from_ref(&s));
    for said in [s.to_string(), verdict[0].to_string()] {
        assert!(said.contains("compared with nothing, the reference not giving it: `next`"), "{said}");
    }
    let s = checked(giving, technique());
    assert_eq!((&s.uncompared[..], outputs(&s)), (&[][..], vec!["sum".to_string(), "next".to_string()]), "{s}");
    assert!(fraction(&s) < 1.0 && !s.to_string().contains("compared with nothing"), "the third word differs: {s}");
}
