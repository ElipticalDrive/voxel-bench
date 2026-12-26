//! Corner-case policies in the checks of components, with planted components: a technique
//! states the answer it gives to each case its node type describes and its type's reference, covering
//! the case by a knob, is set to it; inputs made to exercise the case show a wrong statement, and nothing else does.
//!
//! `pick` (the index of a list's largest value) keeps the first or the last of tied largest
//! values; `pick_ref` covers case `tie` (answers first and last, free any; not the middle) and makes ties by
//! the region `ties`, which the generator `values` can stay inside. Stated right scores 100 %,
//! stated wrong lower on the made inputs only, unstated is checked under the default; stated
//! free scores 100 % whichever it keeps (of three tied the first, the middle or the last: the
//! reference gives each by its rank) and the score names the case. With a second reference of the
//! type, `pick_ref_empty`, covering case `empty`, a technique stating it is checked against it, and
//! one stating a case neither decides is refused, nothing saying which judges it; one stating a mode
//! its one reference does not give is marked not fully tested, not failed. `land` scatters item indices,
//! nearest value wins, and states nothing: its tie is its API's (first on the CPU, any on the
//! GPU), read from the API it is placed on, and scores 100 % on made ties either way.
//!
//! A technique may state cases of its own for an input, fed in its check alone: one wrong there
//! alone (`pick_short`) is told the case and why it is there.
//!
//! What a node is comes from its type's metadata form (`mr_core::meta`): the planted type of
//! `total` (a list's sum) has a form of its own, with a field no other type has and a value
//! meaning nothing to the checks; the check picks its references by the values its nodes
//! state, refuses a value the form does not allow and a component of no declared type, and a
//! kind added to that type alone touches no other type or node. A source is checked by the
//! references of the node types its own type declares, by their edge types: one of each type,
//! every one judging (two planted contracts, each catching its own planted flaw).
use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::sync::OnceLock;

use mr_testing::ports::retain_inputs;
use mr_core::check::{Sampling, Score, Untested, check, policy};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::picked::{OwnCases, give};
use mr_core::{
    Access, ApiType, Case, Combine, Component, Covers, Domain, DynNode, Extent, FnDecl, Io, Keeps, KnobDecl, Mode, Out, Port, Rank, Read, Region,
    Stored, Value, Write, CheckedBy, EdgeOf, InputOf, Meaning, MetaField, MetaValue, NodeType, OutputOf,
};

/// The library's first native API and its first other one.
fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

/// A list of words: one `u32` per element, its one generator `values` ([`values`]).
fn list(name: &'static str) -> Port {
    mr_parts::planted::list(name, apis()).generators(&["values"])
}

/// What `land` scatters into: one `u32` per index, of a type of its own (so that its type is not
/// `pick`'s).
#[derive(Clone, Debug, PartialEq)]
struct Near(Vec<u32>);

fn near_upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Near>().expect("near").0.clone()
}

fn near_download(w: &[u32], _: Option<Value>, _: u32) -> Value {
    Box::new(Near(w.to_vec()))
}

fn near(name: &'static str) -> Port {
    Port::of::<Near>(name).stored(Stored {
        types: {
            static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
            TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
        },
        ..Stored::new(1, near_upload, near_download)
    })
}

/// What `total` gives: one `u32`, of a type of its own.
#[derive(Clone, Debug, PartialEq)]
struct Total(Vec<u32>);

fn total_upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Total>().expect("total").0.clone()
}

fn total_download(w: &[u32], _: Option<Value>, _: u32) -> Value {
    Box::new(Total(w.to_vec()))
}

fn total_port(name: &'static str) -> Port {
    Port::of::<Total>(name).stored(Stored {
        types: {
            static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
            TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
        },
        ..Stored::new(1, total_upload, total_download)
    })
}

/// The planted form of `total`'s type: `role` with two values meaning a reference (one per
/// subtype), one compared, one meaning nothing to the checks; `carry`, a field no other type
/// has.
const TOTAL_FORM: &[MetaField] = &[
    MetaField {
        name: "role",
        doc: "what a planted total is",
        values: &[
            MetaValue { name: "exact", meaning: Some(Meaning::Reference) },
            MetaValue { name: "wrapping", meaning: Some(Meaning::Reference) },
            MetaValue { name: "candidate", meaning: Some(Meaning::Compared) },
            MetaValue { name: "sketch", meaning: None },
        ],
        ..MetaField::NONE
    },
    MetaField { name: "carry", doc: "how a sum keeps its carry", values: &[MetaValue { name: "wide", meaning: None }, MetaValue { name: "dropped", meaning: None }], ..MetaField::NONE },
];

fn total_type() -> NodeType {
    NodeType { doc: "planted: a list's sum", form: TOTAL_FORM, ..planted_type::<Total>(&[words("v")], &[("sum", EdgeOf::of::<Total>())]) }
}

struct Sum(u32);

impl DynNode for Sum {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let s = v.iter().fold(0u32, |a, x| a.wrapping_add(*x)).wrapping_add(self.0);
        io.put(0, Total(vec![s]));
    }
}

fn total(meta: &'static [(&'static str, &'static str)], new: fn(&mr_core::Knobs) -> Box<dyn DynNode>) -> Component {
    let mut c = component("Planted: a list's sum.", vec![list("v")], vec![total_port("sum")], vec![once("sum", 1, vec![ONE])], new, meta);
    c.is = is::<Total>();
    c.known = mr_core::known_maker(|| {
        let frame = |v: Vec<u32>, s: u32| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(Total(vec![s])))] };
        vec![Known { name: "three", at: vec![], frames: vec![frame(vec![1, 2, 3], 6)] }, Known { name: "one", at: vec![], frames: vec![frame(vec![7], 7)] }]
    });
    c
}

fn has_ties(v: &Value, _: f64) -> bool {
    let v = v.downcast_ref::<Vec<u32>>().expect("a list");
    v.iter().enumerate().any(|(i, x)| v[..i].contains(x))
}

/// Lists with a value twice, the largest among them.
const TIES: Region = Region { name: "ties", ty: std::any::TypeId::of::<Vec<u32>>, takes: mr_core::Takes::Nothing, test: has_ties };

fn component(doc: &'static str, inputs: Vec<Port>, outputs: Vec<Port>, functions: Vec<FnDecl>, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, meta: &'static [(&'static str, &'static str)]) -> Component {
    Component { inputs, outputs, functions, meta, ..Component::new(doc, mr_core::node_maker(new)) }
}

fn once(name: &'static str, inputs: usize, writes: Vec<Write>) -> FnDecl {
    let reads = (0..inputs).map(|input| Read::Input { input, how: Access::AtAny }).collect();
    FnDecl { reads, writes, apis: vec![apis().0], ..FnDecl::new(name, Domain::Once) }
}

const GENERATOR: &[(&str, &str)] = &[("is", "generator")];
const REFERENCE: &[(&str, &str)] = &[("is", "reference")];
const TECHNIQUE: &[(&str, &str)] = &[("is", "technique")];

/// The form of the planted types' metadata.
const FORM: &[MetaField] = &[MetaField {
    name: "is",
    doc: "what a planted node is",
    values: &[
        MetaValue { name: "generator", meaning: Some(Meaning::Generator) },
        MetaValue { name: "reference", meaning: Some(Meaning::Reference) },
        MetaValue { name: "technique", meaning: Some(Meaning::Compared) },
    ],
    ..MetaField::NONE
}];

/// The ports of a planted node type, or some of them.
type Ports = [(&'static str, EdgeOf)];

/// A planted node type of the form [`FORM`], known by `T`.
fn planted_type<T: Any>(inputs: &Ports, outputs: &Ports) -> NodeType {
    let inputs = inputs.iter().map(|&(name, e)| InputOf::new(name, e)).collect();
    let outputs = outputs.iter().map(|&(name, e)| OutputOf::new(name, e)).collect();
    NodeType { doc: "planted", is: is::<T>(), inputs, outputs, form: FORM, ..Default::default() }
}

/// The planted node type known by `T`, as a component states it.
fn is<T: Any>() -> Option<TypeId> {
    Some(TypeId::of::<T>())
}

/// A port `name` of a planted node type, carrying a list ([`list`]).
fn words(name: &'static str) -> (&'static str, EdgeOf) {
    (name, EdgeOf::of::<Vec<u32>>())
}

/// The planted type of sources of lists.
fn values_type() -> NodeType {
    planted_type::<Values>(&[], &[words("values")])
}

const ONE: Write = Write::Output { port: 0, how: Out::One };

/// Twelve distinct values a frame; with `ties`, one value twice and the largest three times.
struct Values {
    /// The output it gives them on.
    at: usize,
    seed: u32,
    ties: bool,
    frame: u32,
}

impl DynNode for Values {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = self.seed * 31 + self.frame * 7;
        self.frame += 1;
        let mut v: Vec<u32> = (0..12).map(|k| (s + k * 13) % 97 + 1).collect();
        if self.ties {
            v[3] = v[1];
            let largest = *v.iter().max().unwrap();
            while v.iter().filter(|x| **x == largest).count() < 3 {
                v.push(largest);
            }
        }
        io.put(self.at, v);
    }
}

fn values() -> Component {
    let mut c = component(
        "Planted generator: lists of distinct values, or with ties.",
        vec![],
        vec![list("values").within(TIES, &[("ties", 1.0)])],
        vec![once("values", 0, vec![ONE])],
        |k| Box::new(Values { at: 0, seed: k.get("seed") as u32, ties: k.get("ties") == 1.0, frame: 0 }),
        GENERATOR,
    );
    c.is = is::<Values>();
    c.knobs = vec![
        KnobDecl { name: "seed", default: Some(1.0), doc: "which values", ..Default::default() },
        KnobDecl { name: "ties", doc: "1: a value twice, the largest three times", ..Default::default() },
    ];
    c
}

/// The index of the largest value: of tied ones the last if `last`, else the first; an empty
/// list gives nothing if `nothing`, else index 0.
fn pick_of(v: &[u32], last: bool, nothing: bool) -> Vec<u32> {
    let Some(&top) = v.iter().max() else { return if nothing { vec![] } else { vec![0] } };
    let mut at = v.iter().enumerate().filter(|(_, x)| **x == top).map(|(i, _)| i as u32);
    vec![if last { at.next_back().unwrap() } else { at.next().unwrap() }]
}

/// Where of `v` the index picked is, its largest value given; the first largest's if none.
struct Other(fn(&[u32], u32) -> Option<usize>);

impl DynNode for Other {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let top = v.iter().max().copied().unwrap_or(0);
        let at = (self.0)(v, top).map_or_else(|| pick_of(v, false, false), |i| vec![i as u32]);
        io.put(0, at);
    }
}

/// Of `tied` answers (one at least) the one the knobs of [`tie`] say: the first, the last, or
/// where free the one of the rank.
#[derive(Clone, Copy)]
struct Tied {
    tie: f64,
    rank: usize,
}

impl Tied {
    fn of(k: &mr_core::Knobs) -> Tied {
        Tied { tie: k.get("tie"), rank: k.get("rank") as usize }
    }

    fn pick(self, tied: &[u32]) -> u32 {
        let last = tied.len() - 1;
        tied[match self.tie {
            0.0 => 0,
            1.0 => last,
            _ => self.rank.min(last),
        }]
    }
}

/// `pick`'s reference.
struct PickRef(Tied);

impl DynNode for PickRef {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let top = v.iter().max();
        let tied: Vec<u32> = v.iter().enumerate().filter(|(_, x)| Some(*x) == top).map(|(i, _)| i as u32).collect();
        let at = if tied.is_empty() { 0 } else { self.0.pick(&tied) };
        io.put(0, vec![at]);
    }
}

struct Pick {
    last: bool,
    nothing: bool,
}

impl DynNode for Pick {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let out = pick_of(v, self.last, self.nothing);
        io.put(0, out);
    }
}

/// A `pick` keeping the last of ties if `last`, stating `keeps`.
fn pick(new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, keeps: Vec<Keeps>) -> Component {
    let mut c = component("Planted technique: the index of the largest value.", vec![list("v")], vec![list("at")], vec![once("pick", 1, vec![ONE])], new, TECHNIQUE);
    c.is = is::<Pick>();
    c.cases.keeps = keeps;
    c
}

const fn keeps(case: &'static str, mode: &'static str) -> Keeps {
    Keeps { case, mode, ..Keeps::NONE }
}

fn first(_: &mr_core::Knobs) -> Box<dyn DynNode> {
    Box::new(Pick { last: false, nothing: false })
}

fn last(_: &mr_core::Knobs) -> Box<dyn DynNode> {
    Box::new(Pick { last: true, nothing: false })
}

fn pick_first() -> Component {
    pick(first, vec![keeps("tie", "first")])
}
fn pick_last() -> Component {
    pick(last, vec![keeps("tie", "last")])
}
fn pick_wrong() -> Component {
    pick(last, vec![keeps("tie", "first")])
}
fn pick_unstated_first() -> Component {
    pick(first, vec![])
}
fn pick_unstated_last() -> Component {
    pick(last, vec![])
}
fn pick_free_first() -> Component {
    pick(first, vec![keeps("tie", "any")])
}
fn pick_free_last() -> Component {
    pick(last, vec![keeps("tie", "any")])
}
/// A `pick` giving the second of three tied, stating it is any of them.
fn pick_free_middle() -> Component {
    pick(|_| Box::new(Other(|v, top| v.iter().enumerate().filter(|(_, x)| **x == top).map(|(i, _)| i).nth(1))), vec![keeps("tie", "any")])
}
/// A `pick` giving where a value is that is not the largest, stating it is any of the tied.
fn pick_free_off() -> Component {
    pick(|_| Box::new(Other(|v, top| v.iter().position(|x| *x != top))), vec![keeps("tie", "any")])
}
fn pick_middle() -> Component {
    pick(first, vec![keeps("tie", "middle")])
}
fn pick_nothing() -> Component {
    pick(|_| Box::new(Pick { last: false, nothing: true }), vec![keeps("empty", "nothing")])
}

/// The case of tied values, as the planted types describe it, made by `ties`.
const TIE: Case = Case {
    name: "tie",
    doc: "of tied values, 0 the first, 1 the last, 3 the middle one, 2 any",
    answers: &[Mode { value: 0.0, name: "first" }, Mode { value: 1.0, name: "last" }, Mode { value: 3.0, name: "middle" }],
    any: Some(Mode { value: 2.0, name: "any" }),
    made: &[TIES],
};

/// What an empty list gives.
const EMPTY: Case = Case {
    name: "empty",
    doc: "an empty list gives 0 index 0, 1 nothing",
    answers: &[Mode { value: 0.0, name: "zero" }, Mode { value: 1.0, name: "nothing" }],
    ..Case::NONE
};

/// The planted type of picks, describing the cases `cases`.
fn picks(cases: &[Case]) -> NodeType {
    NodeType { cases: cases.to_vec(), ..planted_type::<Pick>(&[words("v")], &[words("at")]) }
}

/// The case of ties covered, but for its answer `middle`.
fn tie(c: &mut Component) {
    c.knobs.push(KnobDecl { modes: &TIE.answers[..2], ..TIE.knob() });
    c.knobs.push(KnobDecl { name: "rank", doc: "which of the tied where any", ..Default::default() });
    c.cases.covers.push(Covers::of(TIE));
    c.cases.rank = Some(Rank { knob: "rank", most: 16 });
}

fn pick_answers() -> Vec<Known> {
    let frame = |v: Vec<u32>, at: Vec<u32>| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(at))] };
    vec![
        Known { name: "largest third", at: vec![], frames: vec![frame(vec![1, 5, 9, 2], vec![2])] },
        Known { name: "tie: the first", at: vec![], frames: vec![frame(vec![9, 5, 9, 2], vec![0])] },
        Known { name: "tie: the last", at: vec![("tie", "last")], frames: vec![frame(vec![9, 5, 9, 2], vec![2])] },
    ]
}

/// The answers of a pick deciding what an empty list gives: index 0, or nothing.
fn empty_answers() -> Vec<Known> {
    let frame = |v: Vec<u32>, at: Vec<u32>| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(at))] };
    vec![
        Known { name: "largest third", at: vec![], frames: vec![frame(vec![1, 5, 9, 2], vec![2])] },
        Known { name: "empty: 0", at: vec![("of_empty", "zero")], frames: vec![frame(vec![], vec![0])] },
        Known { name: "empty: nothing", at: vec![("of_empty", "nothing")], frames: vec![frame(vec![], vec![])] },
    ]
}

fn pick_ref() -> Component {
    let mut c = component(
        "Planted reference of pick.",
        vec![list("v")],
        vec![list("at")],
        vec![once("pick", 1, vec![ONE])],
        |k| Box::new(PickRef(Tied::of(k))),
        REFERENCE,
    );
    c.is = is::<Pick>();
    tie(&mut c);
    c.known = mr_core::known_maker(pick_answers);
    c
}

/// A second reference of pick's type, deciding what an empty list gives.
fn pick_ref_empty() -> Component {
    let mut c = component(
        "Planted reference of pick, deciding the empty list.",
        vec![list("v")],
        vec![list("at")],
        vec![once("pick", 1, vec![ONE])],
        |k| Box::new(Pick { last: false, nothing: k.get("of_empty") == 1.0 }),
        REFERENCE,
    );
    c.is = is::<Pick>();
    // By a knob of another name than the case's.
    c.knobs.push(KnobDecl { name: "of_empty", ..EMPTY.knob() });
    c.cases.covers.push(Covers { case: EMPTY, knob: "of_empty" });
    c.known = mr_core::known_maker(empty_answers);
    c
}

/// The index item `v` lands on, of eight; its distance is the value.
static EIGHT: mr_core::Shape = mr_core::Shape::new(|_| {
    [8, 1]
});

/// Each item lands on index `v % 8` at distance `v`, giving its own index; the nearest wins.
struct Land;

impl DynNode for Land {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let mut best: Vec<Option<(f32, u32)>> = vec![None; 8];
        for (i, &x) in v.iter().enumerate() {
            let b = &mut best[(x % 8) as usize];
            if b.is_none_or(|(d, _)| (x as f32) < d) {
                *b = Some((x as f32, i as u32));
            }
        }
        io.put(0, Near(best.iter().map(|b| b.map_or(0, |(_, i)| i + 1)).collect()));
        if io.wants_keys(0) {
            io.put_keys(0, &best.iter().map(|b| b.map(|(d, _)| d)).collect::<Vec<_>>());
        }
    }
}

const LAND: &str = "
fn $self.land(i: u32, count: u32, area: vec2<u32>, v: u32) {
    $scatter.near(v % 8u, f32(v), i + 1u);
}
";

fn land() -> Component {
    let f = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Nearest, Extent { input: 0, shape: &EIGHT }) }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("land", Domain::Items { input: 0 })
    };
    let mut c = component("Planted technique: items land by value, the nearest wins.", vec![list("v")], vec![near("near")], vec![f], |_| Box::new(Land), TECHNIQUE);
    c.is = is::<Land>();
    c.code = vec![(apis().1, LAND)];
    c
}

/// Land's reference: of tied items the first or the last.
struct LandRef(Tied);

impl DynNode for LandRef {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let mut out = vec![0; 8];
        for k in 0..8u32 {
            let at = v.iter().enumerate().filter(|(_, x)| *x % 8 == k).map(|(i, x)| (*x, i as u32));
            let best = at.clone().map(|(x, _)| x).min();
            let tied: Vec<u32> = at.filter(|(x, _)| Some(*x) == best).map(|(_, i)| i + 1).collect();
            out[k as usize] = if tied.is_empty() { 0 } else { self.0.pick(&tied) };
        }
        io.put(0, Near(out));
    }
}

fn land_ref() -> Component {
    let mut c = component(
        "Planted reference of land.",
        vec![list("v")],
        vec![near("near")],
        vec![once("land", 1, vec![ONE])],
        |k| Box::new(LandRef(Tied::of(k))),
        REFERENCE,
    );
    c.is = is::<Land>();
    tie(&mut c);
    c.known = mr_core::known_maker(|| {
        let frame = |v: Vec<u32>, at: Vec<u32>| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(Near(at)))] };
        vec![
            Known { name: "two indices", at: vec![], frames: vec![frame(vec![1, 10, 2], vec![0, 1, 3, 0, 0, 0, 0, 0])] },
            Known { name: "tie: the first", at: vec![], frames: vec![frame(vec![3, 3, 11], vec![0, 0, 0, 1, 0, 0, 0, 0])] },
            Known { name: "tie: the last", at: vec![("tie", "last")], frames: vec![frame(vec![3, 3, 11], vec![0, 0, 0, 2, 0, 0, 0, 0])] },
        ]
    });
    c
}

/// The cases [`pick_short`] is wrong at the last of.
const SHORT: [(&str, &[u32]); 3] = [("one alone", &[5]), ("two, the later larger", &[1, 2]), ("three, the last the largest", &[1, 2, 3])];

/// Lists for a technique's own cases of `v`.
fn own(cases: &[(&'static str, &[u32])]) -> OwnCases {
    let function = FnDecl { apis: vec![apis().0], ..give(Out::One) };
    OwnCases::of("v", list("own"), function, cases.iter().map(|(why, v)| (*why, v.to_vec())).collect())
}

/// A `pick` wrong at lists of three alone, which no list of its input's type is; it states the
/// cases `own` of its own.
fn pick_short(own: Vec<OwnCases>) -> Component {
    let mut c = pick(|_| Box::new(Other(|v, _| (v.len() == 3).then_some(0))), vec![]);
    c.cases.own = own;
    c
}

fn library() -> mr_core::Library {
    let mut lib = mr_parts::library();
    lib.types_mut().extend([
        ("planted_values", values_type as fn() -> NodeType),
        ("planted_pick", || picks(&[TIE])),
        ("planted_land", land_type),
        ("planted_total", total_type),
    ]);
    lib.components_mut().extend([
        ("values", mr_core::component_maker(values)),
        ("pick_ref", mr_core::component_maker(pick_ref)),
        ("pick_first", mr_core::component_maker(pick_first)),
        ("pick_last", mr_core::component_maker(pick_last)),
        ("pick_wrong", mr_core::component_maker(pick_wrong)),
        ("pick_unstated_first", mr_core::component_maker(pick_unstated_first)),
        ("pick_unstated_last", mr_core::component_maker(pick_unstated_last)),
        ("pick_free_first", mr_core::component_maker(pick_free_first)),
        ("pick_free_last", mr_core::component_maker(pick_free_last)),
        ("pick_free_middle", mr_core::component_maker(pick_free_middle)),
        ("pick_free_off", mr_core::component_maker(pick_free_off)),
        ("pick_middle", mr_core::component_maker(pick_middle)),
        ("land", mr_core::component_maker(land)),
        ("land_ref", mr_core::component_maker(land_ref)),
        ("total_exact", mr_core::component_maker(|| total(&[("role", "exact"), ("carry", "wide")], |_| Box::new(Sum(0))))),
        ("total_sketch", mr_core::component_maker(|| total(&[("role", "sketch"), ("carry", "dropped")], |_| Box::new(Sum(1))))),
        ("total_right", mr_core::component_maker(|| total(&[("carry", "dropped"), ("role", "candidate")], |_| Box::new(Sum(0))))),
        ("total_off", mr_core::component_maker(|| total(&[("role", "candidate"), ("carry", "wide")], |_| Box::new(Sum(1))))),
    ]);
    lib
}

/// [`library`] with a second reference of pick's type and a technique keeping the case it decides.
fn two_references() -> mr_core::Library {
    let mut lib = library();
    lib.types_mut().iter_mut().find(|(n, _)| *n == "planted_pick").unwrap().1 = || picks(&[TIE, EMPTY]);
    lib.components_mut().extend([("pick_ref_empty", mr_core::component_maker(pick_ref_empty)), ("pick_nothing", mr_core::component_maker(pick_nothing))]);
    lib
}

const SAMPLING: Sampling = Sampling { seeds: Vec::new(), frames: 3, ways: Sampling::WAYS };

fn scores(lib: &mr_core::Library, name: &str) -> Vec<Score> {
    let sampling = Sampling { seeds: vec![1, 2], ..SAMPLING };
    let s = check(lib, name, &sampling);
    for s in &s {
        println!("{s}");
    }
    s
}

/// The fraction of a score; panics, saying why, if it was not checked.
fn fraction(s: &Score) -> f64 {
    s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}")).fraction()
}

/// A score's made inputs: whether it was sampled inside `ties`.
fn made(s: &Score) -> bool {
    s.regions.iter().any(|(_, r)| *r == "ties")
}

/// The ordinary score and the one on made ties, of one placement.
fn pair(scores: &[Score]) -> (&Score, &Score) {
    assert_eq!(scores.len(), 2, "one ordinary score, one on made inputs: {:?}", scores.iter().map(ToString::to_string).collect::<Vec<_>>());
    let m = scores.iter().find(|s| made(s)).expect("a score on made inputs");
    (scores.iter().find(|s| !made(s)).expect("an ordinary score"), m)
}

#[test]
fn a_case_stated_right_scores_all_and_wrong_lower_on_the_made_inputs_only() {
    let lib = library();
    for name in ["pick_first", "pick_last"] {
        let s = scores(&lib, name);
        let (plain, made) = pair(&s);
        assert_eq!(made.cases, vec![("tie", if name == "pick_first" { "first" } else { "last" })]);
        assert_eq!((fraction(plain), fraction(made)), (1.0, 1.0), "{name}");
        assert!(mr_core::guard::key(made).contains("case tie"), "the key carries the policy: {}", mr_core::guard::key(made));
    }
    let s = scores(&lib, "pick_wrong");
    let (plain, made) = pair(&s);
    assert_eq!(fraction(plain), 1.0, "no tie among the ordinary inputs");
    assert!(fraction(made) < 1.0, "stated wrong: {made}");
}

#[test]
fn an_unstated_case_is_checked_under_the_reference_default() {
    let lib = library();
    let s = scores(&lib, "pick_unstated_first");
    let (plain, made) = pair(&s);
    assert!(made.cases.is_empty() && made.free.is_empty() && made.untested == vec![Untested { case: "tie", answer: None, covered: true }], "{made}");
    assert_eq!((fraction(plain), fraction(made)), (1.0, 1.0));
    let s = scores(&lib, "pick_unstated_last");
    let (plain, made) = pair(&s);
    assert_eq!(fraction(plain), 1.0);
    assert!(fraction(made) < 1.0, "the default (first) is not what it keeps: {made}");
}

#[test]
fn a_free_case_scores_equal_for_each_allowed_answer_and_is_named() {
    let lib = library();
    for name in ["pick_free_first", "pick_free_middle", "pick_free_last"] {
        let s = scores(&lib, name);
        let (plain, made) = pair(&s);
        assert_eq!((fraction(plain), fraction(made)), (1.0, 1.0), "{name}");
        assert_eq!(made.free, vec!["tie"]);
        assert!(made.to_string().contains("case tie any (left free)"), "{made}");
    }
}

#[test]
fn a_free_case_scores_unequal_what_is_not_tied() {
    let lib = library();
    let s = scores(&lib, "pick_free_off");
    let (_, made) = pair(&s);
    assert_eq!((fraction(made), made.free.clone()), (0.0, vec!["tie"]));
}

/// A technique wrong at a case it states of its own alone scores below 100 % and is told the case
/// and why it is there; stating none it is checked as any other; and no other component is fed
/// the case.
#[test]
fn a_case_of_a_components_own_is_fed_in_its_check_alone() {
    let mut lib = library();
    let was: Vec<String> = scores(&lib, "pick_first").iter().map(ToString::to_string).collect();
    lib.components_mut().extend([
        ("pick_short", mr_core::component_maker(|| pick_short(vec![]))),
        ("pick_short_told", mr_core::component_maker(|| pick_short(vec![own(&SHORT)]))),
        ("pick_short_right", mr_core::component_maker(|| pick_short(vec![own(&SHORT[..2])]))),
    ]);
    let s = scores(&lib, "pick_short_told");
    let (plain, made) = pair(&s);
    assert_eq!(fraction(made), 1.0, "its own cases are fed once, not inside the regions of a corner case");
    assert!(fraction(plain) < 1.0, "{plain}");
    let first = plain.outcome.as_ref().unwrap().first_difference.clone().unwrap();
    assert!(first.contains("seed 1, frame 2 (its own case of `v`: three, the last the largest)"), "{first}");
    let judged = mr_core::guard::Records::default().judge(&lib, &s);
    assert_eq!(mr_core::guard::unstated(&lib, &judged).len(), 1, "said: a technique stating no loss is not exact");

    for name in ["pick_short", "pick_short_right"] {
        let s = scores(&lib, name);
        let (plain, made) = pair(&s);
        assert_eq!((fraction(plain), fraction(made)), (1.0, 1.0), "{name}");
        assert_eq!(plain.to_string().contains("own cases of `v`"), name == "pick_short_right", "{plain}");
    }
    let now: Vec<String> = scores(&lib, "pick_first").iter().map(ToString::to_string).collect();
    assert_eq!(now, was);
}

/// Cases of a component's own no check could feed, or would meet in part, are refused by name.
#[test]
fn cases_of_its_own_a_check_cannot_meet_are_refused() {
    const WHYS: [&str; 13] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m"];
    let refused = |own: Vec<OwnCases>, said: &str| {
        let mut lib = library();
        lib.components_mut().push(("pick_short", mr_core::component_maker(move || pick_short(own.clone()))));
        let s = scores(&lib, "pick_short");
        let why = s.iter().find_map(|s| s.outcome.as_ref().err()).unwrap_or_else(|| panic!("not refused: {said}"));
        assert!(why.why.contains("of its own for `") && why.why.contains(said), "{said}: {why}");
    };
    let elsewhere = OwnCases { input: "w", ..own(&SHORT) };
    refused(vec![elsewhere], "it has no such input");
    refused(vec![own(&SHORT), own(&SHORT[..1])], "stated twice");
    refused(vec![own(&WHYS.map(|w| (w, &[1u32][..])))], "of which a check meets 12, never: m");
    refused(vec![own(&[])], "no case is in the list");
    let mut other = own(&SHORT);
    other.giver.outputs = vec![total_port("own")];
    refused(vec![other], "does not give what the input reads");
    let mut nowhere = own(&SHORT);
    nowhere.giver.functions[0].apis.clear();
    refused(vec![nowhere], "cannot be fed here");
}

/// A reference with a case to leave free and no rank.
fn pick_ref_unranked() -> Component {
    let mut c = pick_ref();
    c.cases.rank = None;
    c
}

/// Its rank a knob it does not declare.
fn pick_ref_unknobbed() -> Component {
    let mut c = pick_ref();
    c.knobs.retain(|k| k.name != "rank");
    c
}

/// A free case's answers without end.
struct Endless(Tied);

impl DynNode for Endless {
    fn call(&mut self, f: usize, io: &mut Io) {
        if self.0.tie == 2.0 { io.put(0, vec![self.0.rank as u32]) } else { PickRef(self.0).call(f, io) }
    }
}

fn pick_ref_endless() -> Component {
    Component { new: mr_core::node_maker(|k| Box::new(Endless(Tied::of(k)))), ..pick_ref() }
}

#[test]
fn a_reference_giving_no_rank_or_answers_without_end_is_refused() {
    let with = |of: fn() -> Component| {
        let mut lib = library();
        lib.components_mut().iter_mut().find(|(n, _)| *n == "pick_ref").unwrap().1 = mr_core::component_maker(of);
        lib
    };
    let said = "component `pick_ref` of node type `planted_pick`: ";
    for (of, why) in [
        (pick_ref_unranked as fn() -> Component, "its case `tie` can be left free, and it declares no rank giving the answers allowed"),
        (pick_ref_unknobbed, "its rank is knob `rank`, which it does not declare"),
    ] {
        let lib = with(of);
        let why = format!("{said}{why}");
        assert_eq!(mr_core::meta::refused(&lib), vec![why.clone()]);
        let s = scores(&lib, "pick_free_first");
        assert!(s.len() == 1 && s[0].outcome.as_ref().err().map(|e| &e.why) == Some(&why), "{s:?}");
    }
    let lib = with(pick_ref_endless);
    let s = scores(&lib, "pick_free_first");
    let why = "its reference gives answers that are new at every rank up to 16 of its knob `rank`, the most it declares";
    assert!(s.len() == 2 && s.iter().all(|s| s.outcome.as_ref().err().is_some_and(|e| e.why == why && !e.unreachable)), "{s:?}");
    // Where no case is free no rank is asked for.
    assert!(scores(&lib, "pick_last").iter().all(|s| fraction(s) == 1.0));
}

#[test]
fn a_type_with_two_references_checks_each_technique_against_the_one_deciding_its_cases() {
    let lib = two_references();
    let c = |n: &str| lib.component(n).unwrap();
    assert_eq!(policy(&lib, &c("pick_first"), None).map(|q| q.reference), Some("pick_ref"));
    assert_eq!(policy(&lib, &c("pick_nothing"), None).map(|q| q.reference), Some("pick_ref_empty"));
    // Where both decide as many, nothing says which judges: refused by name, whatever the order.
    let mut turned = lib.clone();
    turned.components_mut().reverse();
    for lib in [&lib, &turned] {
        for name in ["pick_unstated_first", "pick_middle"] {
            let why = mr_core::meta::refusal(lib, name, &c(name)).expect("refused");
            assert!([name, "pick_ref", "pick_ref_empty"].iter().all(|n| why.contains(&format!("`{n}`"))) && why.contains("nothing says which judges it"), "{why}");
            assert!(mr_core::meta::refused(lib).contains(&why));
            let s = scores(lib, name);
            assert!(s.len() == 1 && s[0].outcome.as_ref().err().map(|e| &e.why) == Some(&why), "{s:?}");
        }
        assert_eq!(mr_core::meta::refusal(lib, "pick_first", &c("pick_first")), None);
    }
    let s = scores(&lib, "pick_nothing");
    assert!(!s.is_empty() && s.iter().all(|s| s.reference == "pick_ref_empty" && s.cases == vec![("empty", "nothing")] && fraction(s) == 1.0));
}

/// Gives of a list its first value plus the knob `add`, then of a longer one the knob `end` as
/// well; the knob `only` has one mode and changes nothing.
struct Moded(u32, u32);

impl DynNode for Moded {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let out = if v.len() > 1 { vec![v[0] + self.0, self.1] } else { vec![v[0] + self.0] };
        io.put(0, out);
    }
}

/// An answer of [`Moded`]: its settings, what it is given and what it gives.
type Answer = (&'static [(&'static str, &'static str)], &'static [u32], &'static [u32]);

/// What `known::trust_reference` says of a planted reference deciding `add` (three modes), `end`
/// (two) and `only` (one), its answers `answers`.
fn trusted_by(answers: &'static [Answer]) -> Result<usize, String> {
    const ADD: &[Mode] = &[Mode { value: 0.0, name: "none" }, Mode { value: 1.0, name: "one" }, Mode { value: 2.0, name: "two" }];
    const END: &[Mode] = &[Mode { value: 0.0, name: "zero" }, Mode { value: 1.0, name: "one" }];
    let new = |k: &mr_core::Knobs| -> Box<dyn DynNode> { Box::new(Moded(k.get("add") as u32, k.get("end") as u32)) };
    let mut c = component("Planted reference of three cases.", vec![list("v")], vec![list("out")], vec![once("give", 1, vec![ONE])], new, REFERENCE);
    for (name, modes) in [("add", ADD), ("end", END), ("only", &ADD[..1])] {
        c.knobs.push(KnobDecl { name, doc: "a corner case", modes, ..Default::default() });
        c.cases.covers.push(Covers::of(Case { name, answers: modes, ..Case::NONE }));
    }
    c.known = mr_core::known_maker(move || {
        let known = |&(at, v, out): &Answer| Known {
            name: "planted",
            at: at.to_vec(),
            frames: vec![Frame { inputs: vec![given(v.to_vec())], expect: vec![Some(Expect::stored(out.to_vec()))] }],
        };
        answers.iter().map(known).collect()
    });
    mr_core::known::trust_reference(&c)
}

/// Every mode of every case has an answer telling it from another mode, each answer covering the
/// modes it is at, the defaults among them: six modes by four answers, none for a pair of modes.
/// Without one, or with one whose question does not meet the case, the mode is refused by name.
#[test]
fn a_reference_with_a_mode_no_answer_covers_is_untrusted() {
    assert_eq!(trusted_by(&[(&[("only", "none")], &[5, 5], &[5, 0]), (&[("add", "one")], &[5], &[6]), (&[("add", "two")], &[5], &[7]), (&[("end", "one")], &[5, 5], &[5, 1])]), Ok(4));
    let refused: [(&'static [Answer], [&str; 2]); 5] = [
        // No answer at `add` two.
        (&[(&[("only", "none")], &[5, 5], &[5, 0]), (&[("add", "one")], &[5], &[6]), (&[("end", "one")], &[5, 5], &[5, 1])], ["`add`", "`two`"]),
        // The default itself: none at `add` none.
        (&[(&[("only", "none"), ("add", "one")], &[5, 5], &[6, 0]), (&[("add", "two"), ("end", "one")], &[5, 5], &[7, 1])], ["`add`", "`none`"]),
        // An answer at `end` one, of a list too short for it to decide anything.
        (&[(&[("only", "none")], &[5, 5], &[5, 0]), (&[("add", "one")], &[5], &[6]), (&[("add", "two")], &[5], &[7]), (&[("end", "one")], &[5], &[5])], ["`end`", "`one`"]),
        // The same of a default: every list too short to meet `end` zero.
        (&[(&[("only", "none")], &[5], &[5]), (&[("add", "one")], &[5], &[6]), (&[("add", "two")], &[5], &[7]), (&[("end", "one")], &[5, 5], &[5, 1])], ["`end`", "`zero`"]),
        // A case of one mode, stated by no answer.
        (&[(&[], &[5, 5], &[5, 0]), (&[("add", "one")], &[5], &[6]), (&[("add", "two")], &[5], &[7]), (&[("end", "one")], &[5, 5], &[5, 1])], ["`only`", "`none`"]),
    ];
    for (answers, [case, mode]) in refused {
        let why = trusted_by(answers).expect_err("a mode not covered");
        println!("{why}");
        assert!(why.contains(&format!("case {case}, mode {mode}")), "{case} {mode}: {why}");
    }
}

/// An answer stating a knob, or a mode, the component does not declare is refused, saying so.
#[test]
fn an_answer_at_an_undeclared_setting_is_refused() {
    let refused: [(&'static [Answer], &str); 2] = [
        (&[(&[("ad", "one")], &[5], &[6])], "declares no knob `ad`"),
        (&[(&[("add", "three")], &[5], &[8])], "knob `add` has no such mode, only `none`, `one`, `two`"),
    ];
    for (answers, said) in refused {
        let why = trusted_by(answers).expect_err("an undeclared setting");
        assert!(why.contains(said), "{why}");
    }
}

/// Nothing is scored against a reference with a mode uncovered: the score names the reference,
/// the case and the mode, for a technique keeping another mode too.
#[test]
fn a_technique_of_a_reference_with_a_mode_uncovered_is_not_scored() {
    let mut lib = library();
    lib.components_mut().iter_mut().find(|(n, _)| *n == "pick_ref").unwrap().1 = mr_core::component_maker(|| Component {
        known: mr_core::known_maker(|| pick_answers().into_iter().filter(|k| k.at.is_empty()).collect()),
        ..pick_ref()
    });
    for name in ["pick_first", "pick_last"] {
        let s = scores(&lib, name);
        assert!(!s.is_empty());
        for s in &s {
            let why = &s.outcome.as_ref().expect_err("untrusted").why;
            assert!(s.reference == "pick_ref" && why.contains("untrusted") && why.contains("case `tie`, mode `last`"), "{s}");
            assert!(s.to_string().contains("pick_ref"), "{s}");
        }
    }
}

#[test]
fn an_answer_no_reference_gives_is_marked_not_failed() {
    let lib = library();
    let s = scores(&lib, "pick_middle");
    let (plain, made) = pair(&s);
    for s in [plain, made] {
        assert_eq!(s.untested, vec![Untested { case: "tie", answer: Some("middle"), covered: true }]);
        assert!(s.cases.is_empty());
    }
    assert_eq!(fraction(plain), 1.0, "scored as measured under the default");
    assert_eq!(fraction(made), 1.0, "it keeps the first, the default");
}

/// What a component states of a case, an answer or one covered, is of those its node type
/// describes: anything else is refused, naming it and what the type describes.
#[test]
fn a_case_or_an_answer_its_type_does_not_describe_is_refused() {
    let refused = |c: Component, said: &str| {
        let mut lib = library();
        lib.components_mut().push(("astray", mr_core::component_maker(move || c.clone())));
        let refused = mr_core::meta::refused(&lib);
        assert!(refused.iter().any(|r| r.contains("component `astray` of node type `planted_pick`") && r.contains(said)), "{said}: {refused:?}");
    };
    refused(pick(first, vec![keeps("empty", "zero")]), "states an answer to the corner case `empty`, which its type does not describe (described: `tie`)");
    refused(pick(first, vec![keeps("tie", "second")]), "states the answer `second` to the corner case `tie`, whose answers are `first`, `last`, `middle`, `any`");
    refused(pick_ref_empty(), "covers the corner case `empty`, which its type does not describe");
    let mut other = pick_ref();
    other.knobs[0].modes = &[Mode { value: 0.0, name: "last" }];
    refused(other, "by the mode `last` (0) of its knob `tie`, which is none of the answers its type describes");
}

/// A case of its node type its reference does not cover, or that it says nothing of, marks a
/// component as not fully tested, the case named with its score and with its verdict; it is refused
/// nothing, scored as measured and failed by nothing. One stating every case, or giving each of its
/// answers by a knob its reference follows, is not marked. A reference is, by a case it does not cover.
#[test]
fn a_case_not_covered_or_not_stated_marks_the_component_and_refuses_nothing() {
    let knobbed = || Component {
        knobs: vec![KnobDecl { modes: &TIE.answers[..2], ..TIE.knob() }],
        ..pick(|k| Box::new(Pick { last: k.get("tie") == 1.0, nothing: false }), vec![])
    };
    let mut one = library();
    one.components_mut().push(("pick_knobbed", mr_core::component_maker(knobbed)));
    for (lib, name, marks) in [
        (&one, "pick_first", None),
        (&one, "pick_knobbed", None),
        (&one, "pick_unstated_first", Some("case tie (it states no answer)")),
        (&one, "pick_middle", Some("case tie (its reference does not give the answer `middle`)")),
        (&two_references(), "pick_first", Some("case empty (its reference does not cover it)")),
    ] {
        assert_eq!(mr_core::meta::refusal(lib, name, &lib.component(name).unwrap()), None);
        let s = scores(lib, name);
        assert!(s.iter().all(|s| fraction(s) == 1.0), "scored as measured");
        assert_eq!(mr_core::check::untested(lib, name, &lib.component(name).unwrap()), marks.map(str::to_string).into_iter().collect::<Vec<_>>());
        let judged = mr_core::guard::Records::default().judge(lib, &s);
        assert!(!judged.is_empty() && mr_core::guard::failures(&judged).is_empty());
        for said in s.iter().map(ToString::to_string).chain(judged.iter().map(ToString::to_string)) {
            assert_eq!(said.contains("not fully tested: "), marks.is_some(), "{said}");
            assert!(marks.is_none_or(|m| said.contains(&format!("not fully tested: {m}"))), "{said}");
        }
    }
    let two = two_references();
    for (name, marks) in [("pick_ref", "empty"), ("pick_ref_empty", "tie")] {
        let said = format!("case {marks} (its reference does not cover it)");
        assert_eq!(mr_core::check::untested(&two, name, &two.component(name).unwrap()), [said]);
    }
}

#[test]
fn a_scatter_tie_is_the_api_fact_where_the_component_is_placed() {
    let lib = library();
    let c = lib.component("land").unwrap();
    for (api, decl) in lib.apis() {
        let Some(t) = decl.facts.ties.iter().find(|t| t.combine == Combine::Nearest) else { continue };
        let p = policy(&lib, &c, Some(api)).unwrap();
        assert_eq!((p.reference, p.kept.clone()), ("land_ref", vec![(t.case, t.mode)]), "{api}");
    }
    let s = scores(&lib, "land");
    let (cpu, gpu): (Vec<Score>, Vec<Score>) = s.into_iter().partition(|s| s.placement.starts_with(apis().0));
    let (plain, made) = pair(&cpu);
    assert_eq!(made.cases, vec![("tie", "first")]);
    assert!(made.free.is_empty());
    assert_eq!((fraction(plain), fraction(made)), (1.0, 1.0));
    if gpu.iter().any(|s| s.outcome.as_ref().is_err_and(|e| e.unreachable)) {
        println!("no GPU opened: the GPU half is skipped");
        return;
    }
    let (plain, made) = pair(&gpu);
    assert_eq!((made.cases.clone(), made.free.clone()), (vec![("tie", "any")], vec!["tie"]));
    assert_eq!((fraction(plain), fraction(made)), (1.0, 1.0));
}

/// The meaning of every component of `lib` but `except`, by name.
fn meanings(lib: &mr_core::Library, except: &[&str]) -> Vec<(&'static str, Option<Meaning>)> {
    mr_core::meta::meanings(lib).into_iter().filter(|(n, _, _)| !except.contains(n)).map(|(n, _, m)| (n, m)).collect()
}

#[test]
fn the_check_picks_references_by_the_metadata_of_their_type() {
    let lib = library();
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new(), "the library and the planted parts fit their types");
    let c = lib.component("total_right").unwrap();
    // Same ports, same code: what each is comes from the values it states.
    assert_eq!(mr_core::check::references_of(&lib, &c), vec!["total_exact"]);
    assert_eq!(mr_core::meta::meaning(&lib, &lib.component("total_sketch").unwrap()), None, "a value meaning nothing to the checks");
    // The components the checks compare (those with a reference of their type).
    let checked = mr_core::fuzz::checked(&lib);
    assert!(checked.contains(&"total_right") && checked.contains(&"total_off"), "{checked:?}");
    assert!(!checked.contains(&"total_exact") && !checked.contains(&"total_sketch"), "references and nodes of no meaning are not compared: {checked:?}");
    assert!(scores(&lib, "total_right").iter().all(|s| fraction(s) == 1.0));
    assert!(scores(&lib, "total_off").iter().all(|s| s.reference == "total_exact" && fraction(s) < 1.0));
}

#[test]
fn metadata_not_fitting_its_form_and_ports_of_no_type_are_refused() {
    let mut lib = library();
    lib.components_mut().push(("total_sideways", mr_core::component_maker(|| total(&[("role", "candidate"), ("carry", "sideways")], |_| Box::new(Sum(0))))));
    lib.components_mut().push(("total_unstated", mr_core::component_maker(|| total(&[("role", "candidate")], |_| Box::new(Sum(0))))));
    lib.components_mut().push(("total_foreign", mr_core::component_maker(|| total(&[("role", "candidate"), ("carry", "wide"), ("tie", "first")], |_| Box::new(Sum(0))))));
    lib.components_mut().push(("total_twice", mr_core::component_maker(|| total(&[("role", "exact"), ("carry", "wide"), ("role", "candidate")], |_| Box::new(Sum(0))))));
    lib.components_mut().push(("no_type", mr_core::component_maker(|| component("Planted: of no declared type.", vec![total_port("t")], vec![list("v")], vec![once("x", 1, vec![ONE])], |_| Box::new(Sum(0)), TECHNIQUE))));
    lib.types_mut().push(("planted_total_again", total_type));
    let refused = mr_core::meta::refused(&lib);
    for r in &refused {
        println!("{r}");
    }
    let says = |what: &str| refused.iter().any(|r| r.contains(what));
    assert!(says("node types `planted_total` and `planted_total_again` are one type"));
    assert!(says("component `total_sideways`: its metadata does not fit the form of its node type `planted_total`: field `carry` allows no value `sideways` (it allows: wide, dropped)"));
    assert!(says("component `total_unstated`: its metadata does not fit the form of its node type `planted_total`: it states no value of field `carry`"));
    assert!(says("component `total_foreign`: its metadata does not fit the form of its node type `planted_total`: its type has no field `tie` (its fields: role, carry)"));
    assert!(says("component `total_twice`: its metadata does not fit the form of its node type `planted_total`: it states field `role` more than once"));
    assert!(says("component `no_type`, taking"), "{refused:?}");
    assert!(says("states no node type the library declares"));
    assert_eq!(refused.len(), 6, "nothing else: {refused:?}");
    // The check refuses them too, saying why, and scores nothing.
    for name in ["total_sideways", "no_type"] {
        let s = check(&lib, name, &SAMPLING);
        assert!(s.len() == 1 && s[0].outcome.as_ref().is_err_and(|e| e.why.starts_with(&format!("component `{name}`"))), "{name}: {s:?}");
    }
}

/// Two node types of equal ports stand side by side: a component is of the one it states, and is
/// judged by that one's reference alone.
#[test]
fn node_types_of_equal_ports_stand_side_by_side() {
    struct Twin;
    let mut lib = library();
    lib.types_mut().push(("planted_twin", || NodeType { cases: vec![TIE], ..planted_type::<Twin>(&[words("v")], &[words("at")]) }));
    lib.components_mut().extend([("twin_ref", mr_core::component_of::<Twin>(pick_ref)), ("twin_last", mr_core::component_of::<Twin>(pick_last))]);
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    for (name, ty, reference) in [("pick_last", "planted_pick", "pick_ref"), ("twin_last", "planted_twin", "twin_ref")] {
        let c = lib.component(name).unwrap();
        assert_eq!(mr_core::meta::type_of(&lib, &c).map(|t| t.0), Some(ty), "{name}");
        assert_eq!(mr_core::check::references_of(&lib, &c), vec![reference], "{name}");
    }
}

/// A component has the ports of the type it states, by name and edge type: lacking one, giving one
/// another name or having one more, though it can do without it, it is refused, naming the port.
#[test]
fn a_component_has_the_ports_of_the_type_it_states() {
    let mut lib = library();
    let refusal = |change: fn(&mut Component)| {
        let mut c = pick_last();
        change(&mut c);
        mr_core::meta::refusal(&lib, "odd", &c)
    };
    type Change = fn(&mut Component);
    let odd: [(Change, &str); 6] = [
        (|c| c.inputs.push(list("hint").optional()), "its input `hint` (Vec<u32>) is none its type names: `v` (Vec<u32>)"),
        (|c| retain_inputs(c, |_| false), "it has the input `v` (Vec<u32>) of its type 0 times, not once"),
        (|c| c.inputs.push(list("v")), "it has the input `v` (Vec<u32>) of its type 2 times, not once"),
        (|c| c.outputs[0].name = "index", "its output `index` (Vec<u32>) is none its type names: `at` (Vec<u32>)"),
        (|c| c.inputs.push(list("more")), "its input `more` (Vec<u32>) is none its type names: `v` (Vec<u32>)"),
        (|c| c.inputs.push(near("v").optional()), "its input `v` (Near) is none its type names: `v` (Vec<u32>)"),
    ];
    for (change, why) in odd {
        assert_eq!(refusal(change), Some(format!("component `odd` of node type `planted_pick`: {why}")));
    }
    lib.types_mut().push(("planted_nameless", || NodeType { is: None, ..planted_type::<Pick>(&[], &[]) }));
    assert_eq!(mr_core::meta::refused(&lib), ["node type `planted_nameless` has no identity (`is`), so no component could state it"]);
}

/// An input starting as another names one of its own type that starts as none
/// itself, and every component of the type states the same; a function reading the one need not
/// read the other; else it is refused, saying which of these fails.
#[test]
fn an_input_starts_as_one_that_can_give_it_its_value() {
    let hinting = |starts: Option<&'static str>, reads: &[usize]| {
        let mut c = pick_last();
        c.inputs.extend([Port { starts_as: starts, ..list("hint").optional() }, list("more").optional()]);
        c.functions[0].reads = reads.iter().map(|&input| Read::Input { input, how: Access::AtAny }).collect();
        c
    };
    let mut lib = library();
    mr_testing::retyped(&mut lib, "planted_pick", || {
        let mut ty = picks(&[TIE]);
        ty.inputs.extend(["hint", "more"].map(|name| InputOf::new(name, EdgeOf::of::<Vec<u32>>()).had_by_some().needed_by_some()));
        ty
    });
    let refusal = |lib: &mr_core::Library, c: &Component| mr_core::meta::refusal(lib, "odd", c);
    let said = |why: &str| Some(format!("component `odd` of node type `planted_pick`: its input `hint` {why}"));
    for reads in [&[0, 1][..], &[1]] {
        assert_eq!(refusal(&lib, &hinting(Some("v"), reads)), None);
    }
    for (starts, why) in [
        ("nothing", "starts as `nothing`, which is no other input of its type"),
        ("hint", "starts as `hint`, which is no other input of its type"),
    ] {
        assert_eq!(refusal(&lib, &hinting(Some(starts), &[0, 1])), said(why));
    }
    let mut chained = hinting(Some("more"), &[0, 1, 2]);
    chained.inputs[2].starts_as = Some("v");
    assert_eq!(refusal(&lib, &chained), said("starts as `more`, which starts as another itself"));
    let mut open = hinting(Some("more"), &[0, 1, 2]);
    open.inputs[1..].iter_mut().for_each(|p| p.stored = None);
    assert!(refusal(&lib, &open).is_some_and(|e| e.contains("it has no stored form")));
    lib.components_mut().push(("even", mr_core::component_maker(move || hinting(None, &[0, 1]))));
    assert_eq!(refusal(&lib, &hinting(Some("v"), &[0, 1])), said("starts as `v`, and that of `even` starts empty"));
}

/// The planted source's type, checked by nodes taking `T` and giving `G`.
fn values_checked_by<T: 'static, G: 'static>() -> NodeType {
    let checked_by = vec![CheckedBy { inputs: vec![EdgeOf::of::<T>()], outputs: vec![EdgeOf::of::<G>()] }];
    NodeType { checked_by, ..values_type() }
}

/// The planted type of what [`land`] does.
fn land_type() -> NodeType {
    NodeType { cases: vec![TIE], ..planted_type::<Land>(&[words("v")], &[("near", EdgeOf::of::<Near>())]) }
}

/// A type with inputs declaring checks.
fn land_checked() -> NodeType {
    NodeType { checked_by: values_checked_by::<Vec<u32>, Near>().checked_by, ..land_type() }
}

#[test]
fn a_source_is_checked_by_what_its_type_declares() {
    let with = |name: &str, of: fn() -> NodeType| {
        let mut lib = library();
        lib.types_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = of;
        lib.components_mut().push(("source", mr_core::component_maker(|| Component { meta: TECHNIQUE, ..values() })));
        lib
    };
    let found = |lib: &mr_core::Library| mr_core::check::references_of(lib, &lib.component("source").unwrap());
    let refusal = |lib: &mr_core::Library, why: &str| {
        assert_eq!(mr_core::meta::refused(lib), vec![why.to_string()]);
        assert!(found(lib).is_empty());
        let s = check(lib, "source", &SAMPLING);
        assert!(s.len() == 1 && s[0].outcome.as_ref().err().map(|e| &e.why) == Some(&format!("component `source`: {why}")), "{s:?}");
    };
    // Found by the declared edge types alone, whatever the kind its measure tells.
    let lib = with("planted_values", values_checked_by::<Vec<u32>, Near>);
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    assert_eq!(found(&lib), vec!["land_ref"]);
    let mut lib = with("planted_values", values_checked_by::<Vec<u32>, Vec<u32>>);
    lib.components_mut().push(("pick_ref_empty", mr_core::component_maker(pick_ref_empty)));
    assert_eq!(found(&lib), vec!["pick_ref", "pick_ref_empty"]);
    // An output only some sources of the type give is no part of what checks it, wherever it
    // stands among the others: compared with nothing, and said.
    let some = || {
        let mut ty = values_checked_by::<Vec<u32>, Near>();
        ty.outputs.push(OutputOf::new("spare", EdgeOf::of::<Vec<u32>>()).given_by_some());
        ty
    };
    let mut lib = with("planted_values", some);
    let judged = |lib: &mr_core::Library| scores(lib, "source").iter().map(|s| (fraction(s), s.uncompared.clone())).collect::<Vec<_>>();
    let without = judged(&lib);
    assert!(!without.is_empty() && without.iter().all(|(_, none)| none.is_empty()), "{without:?}");
    lib.components_mut().iter_mut().find(|(n, _)| *n == "source").unwrap().1 = mr_core::component_maker(|| {
        struct Spare(Values);
        impl DynNode for Spare {
            fn call(&mut self, f: usize, io: &mut Io) {
                if f == 1 { self.0.call(0, io) } else { io.put(0, vec![3u32]) }
            }
        }
        let c = values();
        let spare = once("spare", 0, vec![ONE]);
        let own = FnDecl { writes: vec![Write::Output { port: 1, how: Out::One }], ..c.functions[0].clone() };
        Component { meta: TECHNIQUE, outputs: vec![list("spare"), c.outputs[0].clone()], functions: vec![spare, own], new: mr_core::node_maker(|k| Box::new(Spare(Values { at: 1, seed: k.get("seed") as u32, ties: false, frame: 0 }))), ..c }
    });
    assert_eq!(judged(&lib), without.iter().map(|(f, _)| (*f, vec!["spare"])).collect::<Vec<_>>());
    // None declared: no reference of its type, as any other part.
    let lib = with("planted_values", values_type);
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    let s = check(&lib, "source", &SAMPLING);
    assert!(s.len() == 1 && s[0].outcome.as_ref().is_err_and(|e| e.why == "no reference of its type"), "{s:?}");
    // Declared, and no reference of the library; declared, and not taking the source's outputs.
    let (list, text, near) = ("Vec<u32>", "String", "Near");
    refusal(
        &with("planted_values", values_checked_by::<Vec<u32>, String>),
        &format!("node type `planted_values` declares it is checked by nodes taking {list} and giving {text}: the library has no reference taking and giving that"),
    );
    refusal(
        &with("planted_values", values_checked_by::<Near, Vec<u32>>),
        &format!("node type `planted_values` declares it is checked by nodes taking {near} and giving {list}, but its nodes give {list}: what checks them takes exactly that"),
    );
    // A type that is no source's declares none.
    let refused = mr_core::meta::refused(&with("planted_land", land_checked));
    assert_eq!(refused, vec![format!("node type `planted_land` declares it is checked by nodes taking {list} and giving {near}, but it takes {list}: only a source's type declares that")]);
}

/// What planted contract `K` gives: one breach count, of a type of its own per contract (so
/// each is a node type of its own).
#[derive(Clone, Debug, PartialEq)]
struct Breaches<const K: u8>(Vec<u32>);

fn breaches_upload<const K: u8>(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Breaches<K>>().expect("breaches").0.clone()
}

fn breaches_download<const K: u8>(w: &[u32], _: Option<Value>, _: u32) -> Value {
    Box::new(Breaches::<K>(w.to_vec()))
}

/// The flaw planted contract `K` catches in a list's value: 0, a value above 100 (bounds); 1,
/// a zero (form).
fn flawed<const K: u8>(x: u32) -> bool {
    if K == 0 { x > 100 } else { x == 0 }
}

/// Planted contract `K` of lists: the values it finds flawed, counted; 0 where kept.
struct Contract<const K: u8>;

impl<const K: u8> DynNode for Contract<K> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        io.put(0, Breaches::<K>(vec![v.iter().filter(|x| flawed::<K>(**x)).count() as u32]));
    }
}

/// Planted contract `K` of lists: the reference of a node type of its own.
fn contract_of<const K: u8>() -> Component {
    let out = Port::of::<Breaches<K>>("breaches").stored(Stored::new(1, breaches_upload::<K>, breaches_download::<K>));
    let mut c = component("Planted contract of lists.", vec![list("v")], vec![out], vec![once("probe", 1, vec![ONE])], |_| Box::new(Contract::<K>), REFERENCE);
    c.is = is::<Contract<K>>();
    c.known = mr_core::known_maker(|| {
        let frame = |v: Vec<u32>, n: u32| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(Breaches::<K>(vec![n])))] };
        let flaw = if K == 0 { 200 } else { 0 };
        vec![Known { name: "kept", at: vec![], frames: vec![frame(vec![1, 2, 3], 0)] }, Known { name: "one flaw", at: vec![], frames: vec![frame(vec![1, flaw, 3], 1)] }]
    });
    c
}

/// A planted source of lists: values 1 to 97, and `F` added to each.
struct Lists<const F: u32>(u32);

impl<const F: u32> DynNode for Lists<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        let mut v: Vec<u32> = (0..12).map(|k| (self.0 * 7 + k * 13) % 97 + 1).collect();
        v.push(F);
        io.put(0, v);
    }
}

/// A planted source technique of lists adding `F` (1: kept by both contracts).
fn lists<const F: u32>() -> Component {
    let c = component("Planted source of lists.", vec![], vec![list("values")], vec![once("values", 0, vec![ONE])], |_| Box::new(Lists::<F>(0)), TECHNIQUE);
    Component { is: is::<Values>(), ..c }
}

/// The planted source's type, checked by the types of contract `A` and of contract `B`, in that
/// order.
fn checked_by_two<const A: u8, const B: u8>() -> NodeType {
    let by = |out: EdgeOf| CheckedBy { inputs: vec![EdgeOf::of::<Vec<u32>>()], outputs: vec![out] };
    NodeType { checked_by: vec![by(EdgeOf::of::<Breaches<A>>()), by(EdgeOf::of::<Breaches<B>>())], ..values_type() }
}

/// The type of planted contract `K`.
fn contract_type<const K: u8>() -> NodeType {
    planted_type::<Contract<K>>(&[words("v")], &[("breaches", EdgeOf::of::<Breaches<K>>())])
}

#[test]
fn a_source_is_checked_by_every_type_its_type_declares_each_judging() {
    let types: [fn() -> NodeType; 2] = [checked_by_two::<0, 1>, checked_by_two::<1, 0>];
    for (k, of) in types.into_iter().enumerate() {
        for swapped in [false, true] {
            let mut lib = library();
            lib.types_mut().iter_mut().find(|(n, _)| *n == "planted_values").unwrap().1 = of;
            lib.types_mut().extend([
                ("planted_bounds", contract_type::<0> as fn() -> NodeType),
                ("planted_form", contract_type::<1>),
            ]);
            let mut contracts = vec![("bounds", mr_core::component_maker(contract_of::<0>)), ("form", mr_core::component_maker(contract_of::<1>))];
            if swapped {
                contracts.reverse();
            }
            lib.components_mut().extend(contracts);
            lib.components_mut().extend([
                ("lists_right", mr_core::component_maker(lists::<1>)),
                ("lists_large", mr_core::component_maker(lists::<200>)),
                ("lists_zero", mr_core::component_maker(lists::<0>)),
            ]);
            let order = format!("declared {}, listed {}", ["bounds first", "form first"][k], if swapped { "form first" } else { "bounds first" });
            assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new(), "{order}");
            let mut found = mr_core::check::references_of(&lib, &lib.component("lists_right").unwrap());
            found.sort();
            assert_eq!(found, vec!["bounds", "form"], "{order}");
            // Per contract: the fraction of every score it judged; every one ran, comparing.
            let judged = |name: &str| {
                let s = scores(&lib, name);
                let by = |r: &str| -> Vec<f64> {
                    s.iter().filter(|s| s.reference == r).map(|s| {
                        assert!(s.outcome.as_ref().is_ok_and(|i| i.total > 0), "{order}: {s}");
                        fraction(s)
                    }).collect()
                };
                assert_eq!(s.len(), by("bounds").len() + by("form").len(), "{order}: nothing else judged");
                (by("bounds"), by("form"))
            };
            let kept = |f: &[f64]| !f.is_empty() && f.iter().all(|f| *f == 1.0);
            let broken = |f: &[f64]| !f.is_empty() && f.iter().all(|f| *f < 1.0);
            let (b, f) = judged("lists_right");
            assert!(kept(&b) && kept(&f), "{order}: right {b:?} {f:?}");
            let (b, f) = judged("lists_large");
            assert!(broken(&b) && kept(&f), "{order}: too large, caught by bounds alone: {b:?} {f:?}");
            let (b, f) = judged("lists_zero");
            assert!(kept(&b) && broken(&f), "{order}: a zero, caught by form alone: {b:?} {f:?}");
        }
    }
}

/// Planted: generators of the planted source type, checked by planted contract bounds as the
/// type declares: the node checks check them (check::checked, so check_all and the fuzz), one
/// breaching the contract scores below 100 % in every score, a sound one 100 %; a generator of
/// a type declaring no checks is not checked, as before.
#[test]
fn a_generator_is_checked_by_the_contract_its_type_declares() {
    let mut lib = library();
    lib.types_mut().iter_mut().find(|(n, _)| *n == "planted_values").unwrap().1 = values_checked_by::<Vec<u32>, Breaches<0>>;
    lib.types_mut().push(("planted_bounds", contract_type::<0>));
    lib.components_mut().extend([
        ("bounds", mr_core::component_maker(contract_of::<0>)),
        ("generator_right", mr_core::component_maker(|| Component { meta: GENERATOR, ..lists::<1>() })),
        ("generator_large", mr_core::component_maker(|| Component { meta: GENERATOR, ..lists::<200>() })),
    ]);
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    let checked = mr_core::check::checked(&lib);
    assert!(checked.contains(&"generator_right") && checked.contains(&"generator_large"), "{checked:?}");
    let judged = |name: &str| -> Vec<f64> {
        let s = scores(&lib, name);
        assert!(!s.is_empty() && s.iter().all(|s| s.reference == "bounds" && s.outcome.as_ref().is_ok_and(|i| i.total > 0)), "{name}: {s:?}");
        s.iter().map(fraction).collect()
    };
    let right = judged("generator_right");
    assert!(right.iter().all(|f| *f == 1.0), "the sound generator: {right:?}");
    let large = judged("generator_large");
    assert!(large.iter().all(|f| *f < 1.0), "the breaching generator: {large:?}");
    // A type declaring no checks: its generator is not checked.
    lib.types_mut().iter_mut().find(|(n, _)| *n == "planted_values").unwrap().1 = values_type;
    let checked = mr_core::check::checked(&lib);
    assert!(!checked.contains(&"generator_right") && !checked.contains(&"generator_large"), "{checked:?}");
}

/// A kind added to one type: a new value of its form, and a node stating it; nothing else
/// changes.
fn total_draft_type() -> NodeType {
    const FORM: &[MetaField] = &[
        MetaField {
            name: "role",
            doc: "what a planted total is",
            values: &[
                MetaValue { name: "exact", meaning: Some(Meaning::Reference) },
                MetaValue { name: "wrapping", meaning: Some(Meaning::Reference) },
                MetaValue { name: "candidate", meaning: Some(Meaning::Compared) },
                MetaValue { name: "sketch", meaning: None },
                MetaValue { name: "draft", meaning: Some(Meaning::Compared) },
            ],
            ..MetaField::NONE
        },
        TOTAL_FORM[1],
    ];
    NodeType { form: FORM, ..total_type() }
}

#[test]
fn a_kind_added_to_one_type_touches_that_type_and_its_nodes_only() {
    let before = library();
    let mut after = library();
    after.types_mut().iter_mut().find(|(n, _)| *n == "planted_total").unwrap().1 = total_draft_type;
    after.components_mut().push(("total_draft", mr_core::component_maker(|| total(&[("role", "draft"), ("carry", "wide")], |_| Box::new(Sum(0))))));
    assert!(mr_core::meta::refused(&after).is_empty(), "{:?}", mr_core::meta::refused(&after));
    assert_eq!(meanings(&before, &[]), meanings(&after, &["total_draft"]), "every other node is what it was");
    let c = after.component("total_draft").unwrap();
    assert_eq!(mr_core::meta::meaning(&after, &c), Some(Meaning::Compared));
    assert_eq!(mr_core::check::references_of(&after, &c), vec!["total_exact"]);
    assert!(scores(&after, "total_draft").iter().all(|s| fraction(s) == 1.0));
    // Without the type's new value, the same node is refused.
    let mut unchanged = library();
    unchanged.components_mut().push(("total_draft", mr_core::component_maker(|| total(&[("role", "draft"), ("carry", "wide")], |_| Box::new(Sum(0))))));
    assert_eq!(mr_core::meta::refused(&unchanged).len(), 1);
}

/// Technique `name` of the library made to state mode `mode` of case `case`.
fn otherwise(name: &'static str, case: &'static str, mode: &'static str) -> Component {
    let mut c = mr_parts::library().component(name).expect("listed");
    c.cases.keeps.iter_mut().filter(|k| k.case == case).for_each(|k| k.mode = mode);
    c
}

/// Whether all that is right in mode `mode` of case `case` is right in mode `other` as well, for a
/// technique keeping `keeps` of reference `r`: each answer worked by hand for `mode`, at modes of the
/// other cases that the technique's leave right, is one `r` allows (at some rank) set to the
/// technique's and to `other`. No answer worked so: not told, so no.
fn within(r: &Component, keeps: &[mr_core::Keeps], api: &str, case: &str, mode: &'static str, other: &'static str) -> bool {
    let kept = |c: &str| keeps.iter().find(|k| k.case == c && (k.apis.is_empty() || k.apis.contains(&api))).map(|k| k.mode);
    let free = |c: &str, m: &str| r.cases.covers.iter().any(|d| d.case.name == c && d.case.any.is_some_and(|a| a.name == m));
    let mut worked = (r.known)();
    worked.retain(|w| w.at.contains(&(case, mode)) && w.at.iter().all(|&(c, m)| c == case || kept(c).is_some_and(|k| k == m || free(c, k))));
    let allowed = |w: &mut mr_core::known::Known| {
        w.at.iter_mut().for_each(|(c, m)| *m = if *c == case { other } else { kept(c).expect("kept") });
        (0..=r.cases.rank.as_ref().map_or(0, |k| k.most)).any(|rank| {
            let mut at = r.clone();
            let knob = at.cases.rank.as_ref().map(|k| k.knob);
            at.knobs.iter_mut().filter(|k| Some(k.name) == knob).for_each(|k| k.default = Some(rank as f64));
            mr_core::known::run(&at, w).is_ok()
        })
    };
    !worked.is_empty() && worked.iter_mut().all(allowed)
}

/// Every case the library's techniques state decided is exercised by the check's inputs at every
/// placement: stated in any other mode of the reference, the technique scores lower there than
/// as it states it; as high only where its answers to other cases leave all right that is right as
/// it states it ([`within`]), as a walk stepping does of `tie`: its cells are half-open either way.
#[test]
fn every_decided_case_the_library_states_is_exercised() {
    // Finds the APIs.
    let _ = library();
    let lib = mr_parts::library();
    // Per placement the elements equal, every way its inputs are sampled together.
    let equal = |lib: &mr_core::Library, name: &str| -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for s in check(lib, name, &Sampling { seeds: vec![1], frames: 4, ways: Sampling::WAYS }) {
            if let Ok(i) = &s.outcome {
                *out.entry(s.placement.clone()).or_default() += i.equal;
            }
        }
        out
    };
    // Each technique as it states its cases, and each made to state a mode otherwise (the same
    // at every API looking at it), checked once, at once first; judged after in the loops' order.
    let meanings = mr_core::meta::meanings(&lib);
    let mut jobs: Vec<(&'static str, Option<(&'static str, &'static str)>)> = vec![];
    for (name, c, _) in &meanings {
        for k in &c.cases.keeps {
            let apis = lib.apis().iter().map(|(a, _)| *a).filter(|a| k.apis.is_empty() || k.apis.contains(a));
            let apis: Vec<&str> = apis.filter(|a| c.functions.iter().any(|f| f.apis.contains(a))).collect();
            for api in apis {
                let r = lib.component(policy(&lib, c, Some(api)).expect("a reference").reference).expect("listed");
                let free = r.cases.covers.iter().any(|d| d.case.name == k.case && d.case.any.is_some_and(|a| a.name == k.mode));
                for m in r.knobs.iter().filter(|d| d.name == k.case && !free).flat_map(|d| d.modes).filter(|m| m.name != k.mode) {
                    for job in [(*name, None), (*name, Some((k.case, m.name)))] {
                        if !jobs.contains(&job) {
                            jobs.push(job);
                        }
                    }
                }
            }
        }
    }
    let each = |&(name, otherwise_as): &(&'static str, Option<(&'static str, &'static str)>)| match otherwise_as {
        Some((case, mode)) => {
            let mut planted = lib.clone();
            planted.components_mut().iter_mut().find(|(n, _)| *n == name).expect("listed").1 = mr_core::component_maker(move || otherwise(name, case, mode));
            equal(&planted, name)
        }
        None => equal(&lib, name),
    };
    // Its many programs find the devices open, a span at a time.
    let checked = mr_core::check::in_spans(&jobs, |some| mr_core::check::each_at_once(some, each));
    let equal_of = |job| &checked[jobs.iter().position(|j| *j == job).expect("checked")];
    let mut tried = 0;
    for (name, c, _) in meanings {
        for k in &c.cases.keeps {
            let apis = lib.apis().iter().map(|(a, _)| *a).filter(|a| k.apis.is_empty() || k.apis.contains(a));
            let apis: Vec<&str> = apis.filter(|a| c.functions.iter().any(|f| f.apis.contains(a))).collect();
            for api in apis {
                let r = lib.component(policy(&lib, &c, Some(api)).expect("a reference").reference).expect("listed");
                let free = r.cases.covers.iter().any(|d| d.case.name == k.case && d.case.any.is_some_and(|a| a.name == k.mode));
                for m in r.knobs.iter().filter(|d| d.name == k.case && !free).flat_map(|d| d.modes).filter(|m| m.name != k.mode) {
                    let (as_stated, other) = (equal_of((name, None)), equal_of((name, Some((k.case, m.name)))));
                    for (placement, &stated) in as_stated.iter().filter(|(p, _)| p.starts_with(api)) {
                        let other = other[placement];
                        println!("{name} ({placement}): {} {} {stated} equal, stated {} {other}", k.case, k.mode, m.name);
                        let one = || within(&r, &c.cases.keeps, api, k.case, k.mode, m.name);
                        assert!(other < stated || other == stated && one(), "{name} ({placement}): {} {} scores as {} does", k.case, m.name, k.mode);
                        tried += 1;
                    }
                }
            }
        }
    }
    assert!(tried > 0);
}

/// Lists of planted edge type `K`: 0, a source's; 1 and 2, each made from one of those.
#[derive(Clone, Debug, PartialEq)]
struct Told<const K: u8>(Vec<u32>);

fn told_upload<const K: u8>(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Told<K>>().expect("a told list").0.clone()
}

fn told_download<const K: u8>(w: &[u32], _: Option<Value>, _: u32) -> Value {
    Box::new(Told::<K>(w.to_vec()))
}

fn told<const K: u8>(name: &'static str) -> Port {
    const GENERATORS: [&[&str]; 3] = [&["told_low", "told_high"], &["told_next", "told_next_too"], &["told_twice"]];
    Port::of::<Told<K>>(name).stored(Stored::new(1, told_upload::<K>, told_download::<K>)).generators(GENERATORS[K as usize])
}

/// The elements of a told list.
const TOLD: usize = 12;

/// A node over told lists: `make` of its frame and seed (0 where it has none) and its inputs.
struct Telling {
    seed: u32,
    frame: u32,
    make: fn(u32, &mut Io),
}

impl DynNode for Telling {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.frame += 1;
        (self.make)(self.seed * 31 + self.frame * 7, io);
    }
}

/// The nodes of the planted type of generators of `Told<K>`, and of the one reading three.
struct Tells<const K: u8>;
struct Meets;

/// A generator of told lists from `inputs`.
fn telling<const K: u8, const TOO: bool>() -> Component {
    let (inputs, make): (Vec<Port>, fn(u32, &mut Io)) = match K {
        0 => (vec![], |s, io| io.put(0, Told::<0>((0..TOLD as u32).map(|k| (s + k * 13) % 97 + if TOO { 1000 } else { 1 }).collect()))),
        1 => (vec![told::<0>("of")], |_, io| {
            let v = io.input::<Told<0>>(0).0.iter().map(|x| x + 1).collect();
            io.put(0, Told::<1>(v));
        }),
        _ => (vec![told::<0>("of")], |_, io| {
            let v = io.input::<Told<0>>(0).0.iter().map(|x| x * 2).collect();
            io.put(0, Told::<2>(v));
        }),
    };
    let reads = inputs.len();
    // The same wherever it stands: what it gives is no variant of what reads it.
    let new = mr_core::node_maker(move |k| Box::new(Telling { seed: if K == 0 { k.get("seed") as u32 } else { 0 }, frame: 0, make }));
    let mut c = Component { inputs, outputs: vec![told::<K>("told")], functions: vec![once("tell", reads, vec![ONE])], meta: GENERATOR, is: is::<Tells<K>>(), ..Component::new("Planted generator of told lists.", new) };
    if K == 0 {
        c.knobs = vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which values", ..Default::default() }];
    }
    c
}

/// A node reading `next` (each value of a told list and 1), `twice` (twice each) and `more` (a
/// told list), giving the sum of each value, as `value` finds it, and `more`'s.
fn meeting(value: fn(next: u32, twice: u32) -> u32, meta: &'static [(&'static str, &'static str)]) -> Component {
    let inputs = vec![told::<1>("next"), told::<2>("twice"), told::<0>("more")];
    let new = mr_core::node_maker(move |_| Box::new(Meeting(value)));
    let mut c = Component { inputs, outputs: vec![total_port("met")], functions: vec![once("meet", 3, vec![ONE])], meta, is: is::<Meets>(), ..Component::new("Planted: told lists met.", new) };
    c.known = mr_core::known_maker(|| {
        let inputs = vec![given(Told::<1>(vec![6, 4])), given(Told::<2>(vec![10, 6])), given(Told::<0>(vec![100, 200]))];
        let one = vec![given(Told::<1>(vec![8])), given(Told::<2>(vec![14])), given(Told::<0>(vec![1]))];
        let known = |name, inputs, met| Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(Total(met)))] }] };
        vec![known("two", inputs, vec![105, 203]), known("one", one, vec![8])]
    });
    c
}

struct Meeting(fn(u32, u32) -> u32);

impl DynNode for Meeting {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (next, twice, more): (&Told<1>, &Told<2>, &Told<0>) = (io.input(0), io.input(1), io.input(2));
        let met = next.0.iter().zip(&twice.0).zip(&more.0).map(|((n, t), m)| (self.0)(*n, *t) + m).collect();
        io.put(0, Total(met));
    }
}

/// The library with the planted types of told lists, the one reading three stating `SAME` of its
/// inputs to be of the same data, as `next, twice` (1), `twice, more` (2) or none (0).
fn told_library<const SAME: u8>() -> mr_core::Library {
    fn meets<const SAME: u8>() -> NodeType {
        let inputs = [("next", EdgeOf::of::<Told<1>>()), ("twice", EdgeOf::of::<Told<2>>()), ("more", EdgeOf::of::<Told<0>>())];
        let same = [vec![], vec![vec!["next", "twice"]], vec![vec!["twice", "more"]]][SAME as usize].clone();
        NodeType { same, ..planted_type::<Meets>(&inputs, &[("met", EdgeOf::of::<Total>())]) }
    }
    fn tells<const K: u8>() -> NodeType {
        let of = [("of", EdgeOf::of::<Told<0>>())];
        planted_type::<Tells<K>>(if K == 0 { &[] } else { &of }, &[("told", EdgeOf::of::<Told<K>>())])
    }
    let mut lib = library();
    lib.types_mut().extend([
        ("planted_told", tells::<0> as fn() -> NodeType),
        ("planted_next", tells::<1>),
        ("planted_twice", tells::<2>),
        ("planted_meets", meets::<SAME>),
    ]);
    lib.components_mut().extend([
        ("told_low", mr_core::component_maker(telling::<0, false>)),
        ("told_high", mr_core::component_maker(telling::<0, true>)),
        ("told_next", mr_core::component_maker(telling::<1, false>)),
        ("told_next_too", mr_core::component_maker(telling::<1, true>)),
        ("told_twice", mr_core::component_maker(telling::<2, false>)),
        ("meets_ref", mr_core::component_maker(|| meeting(|next, _| next - 1, REFERENCE))),
        ("meets_right", mr_core::component_maker(|| meeting(|_, twice| twice / 2, TECHNIQUE))),
        ("meets_low", mr_core::component_maker(|| meeting(|_, twice| (twice / 2).min(500), TECHNIQUE))),
    ]);
    lib
}

/// Inputs a node type states to be of the same data are fed from one source: a node right only
/// where they agree (it reads the one, its reference the other) is exact, where stated of
/// nothing it scores lower; and they are moved together to the other source, where one wrong
/// there alone is found. The runs are a sum: the first; the other generator of `next`; the
/// two together from the other source; the other source of `more`.
#[test]
fn inputs_of_the_same_data_are_fed_from_one_source() {
    let lib = told_library::<1>();
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    let of = |lib: &mr_core::Library, name: &str| {
        let s = scores(lib, name);
        assert_eq!(s.len(), 1, "one placement");
        let i = s[0].outcome.as_ref().unwrap_or_else(|e| panic!("{name}: {e}"));
        (i.fraction(), i.total / (TOLD * SAMPLING.frames * 2))
    };
    assert_eq!(of(&lib, "meets_right"), (1.0, 4));
    assert_eq!(of(&lib, "meets_low"), (0.75, 4), "wrong where both are of the other source alone");
    let (apart, _) = of(&told_library::<0>(), "meets_right");
    assert!(apart < 1.0, "stated of nothing, the two are of two sources in some run");
}

/// Inputs stated to be of the same data whose types' first generators share no source are no
/// check's: it fails, naming them. `more` is a source of another seed where stated of nothing.
#[test]
fn inputs_of_the_same_data_with_no_source_in_common_fail_the_check() {
    let mut lib = told_library::<2>();
    let at = lib.components_mut().iter().position(|(n, _)| *n == "told_twice").unwrap();
    lib.components_mut()[at].1 = mr_core::component_maker(|| {
        let mut c = telling::<2, false>();
        c.inputs = vec![];
        c.functions = vec![once("tell", 0, vec![ONE])];
        c
    });
    let s = check(&lib, "meets_right", &Sampling { seeds: vec![1], ..SAMPLING });
    assert!(s.iter().all(|s| s.outcome.as_ref().is_err_and(|e| e.why.contains("`twice`, `more`") && e.why.contains("no source in common"))) && !s.is_empty(), "{s:?}");
}
