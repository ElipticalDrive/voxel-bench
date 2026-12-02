//! Corner-case policies in the checks of components, with planted components: a technique
//! states the mode it keeps of each case and its type's reference, deciding the case as a knob,
//! is set to it; inputs made to exercise the case show a wrong statement, and nothing else does.
//!
//! `pick` (the index of a list's largest value) keeps the first or the last of tied largest
//! values; `pick_ref` decides case `tie` (modes first and last, free mode any) and makes ties by
//! the region `ties`, which the generator `values` can stay inside. Stated right scores 100 %,
//! stated wrong lower on the made inputs only, unstated is checked under the default; stated
//! free scores 100 % whichever it keeps (of three tied the first, the middle or the last: the
//! reference gives each by its rank) and the score names the case. A free case is free of each
//! element: planted queries (`edges_*`, `contacts_*`) deciding a ray by one mode and the next by
//! another score 100 %, an answer of neither mode does not. A second reference of the
//! type, `pick_ref_empty`, decides case `empty`; a technique stating it is checked against it,
//! one stating a mode no reference decides is flagged, not failed. `land` scatters item indices,
//! nearest value wins, and states nothing: its tie is its API's (first on the CPU, any on the
//! GPU), read from the API it is placed on, and scores 100 % on made ties either way.
//!
//! A pipeline's reference graph is set likewise: to the modes its nodes state where they agree
//! (`adopt`).
//!
//! What a node is comes from its type's metadata form (`mr_core::meta`): the planted type of
//! `total` (a list's sum) has a form of its own, with a field no other type has and a value
//! meaning nothing to the checks; the check picks its references by the values its nodes
//! state, refuses a value the form does not allow and a component of no declared type, and a
//! kind added to that type alone touches no other type or node. A source is checked by the
//! references of the node types its own type declares, by their edge types.
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use mr_core::check::{Sampling, Score, Stated, adopt, check, policy, reference_of};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{
    Access, ApiType, Case, Cases, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, Keeps, KnobDecl, Mode, Out, Port, Rank, Read, Region,
    Stored, Value, Write, CheckedBy, EdgeOf, Meaning, MetaField, MetaValue, NodeType,
};
use mr_parts::edges::{
    ray_query::{self, Contact, Hit, Orient, RayQuery, Rules},
    triangles, voxel_volume,
};

static APIS: OnceLock<(&'static str, &'static str)> = OnceLock::new();

/// The library's first native API and its first other one.
fn apis() -> (&'static str, &'static str) {
    *APIS.get().expect("set by `library`")
}

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Vec<u32>>().expect("a list").clone()
}

fn download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(w.to_vec())
}

/// A list of words: one `u32` per element.
fn list(name: &'static str) -> Port {
    Port::of::<Vec<u32>>(name)
        .stored(Stored {
            words: 1,
            types: {
                static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
                TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
            },
            shared: None,
            upload,
            download,
            measure: None,
            fields: &[],
        })
        .code(apis().0, mr_parts::planted::grid::CODE)
}

/// What `land` scatters into: one `u32` per index, of a type of its own (so that its type is not
/// `pick`'s).
#[derive(Clone, Debug, PartialEq)]
struct Near(Vec<u32>);

fn near_upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Near>().expect("near").0.clone()
}

fn near_download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(Near(w.to_vec()))
}

fn near(name: &'static str) -> Port {
    Port::of::<Near>(name).stored(Stored {
        words: 1,
        types: {
            static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
            TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
        },
        shared: None,
        upload: near_upload,
        download: near_download,
        measure: None,
        fields: &[],
    })
}

/// What `total` gives: one `u32`, of a type of its own.
#[derive(Clone, Debug, PartialEq)]
struct Total(Vec<u32>);

fn total_upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Total>().expect("total").0.clone()
}

fn total_download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(Total(w.to_vec()))
}

fn total_port(name: &'static str) -> Port {
    Port::of::<Total>(name).stored(Stored {
        words: 1,
        types: {
            static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
            TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
        },
        shared: None,
        upload: total_upload,
        download: total_download,
        measure: None,
        fields: &[],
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
    },
    MetaField { name: "carry", doc: "how a sum keeps its carry", values: &[MetaValue { name: "wide", meaning: None }, MetaValue { name: "dropped", meaning: None }] },
];

fn total_type() -> NodeType {
    NodeType { doc: "planted: a list's sum", inputs: vec![EdgeOf::of::<Vec<u32>>()], outputs: vec![EdgeOf::of::<Total>()], checked_by: vec![], form: TOTAL_FORM }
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
    c.known = || {
        let frame = |v: Vec<u32>, s: u32| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(Total(vec![s])))] };
        vec![Known { name: "three", frames: vec![frame(vec![1, 2, 3], 6)] }, Known { name: "one", frames: vec![frame(vec![7], 7)] }]
    };
    c
}

fn has_ties(v: &Value, _: f64) -> bool {
    let v = v.downcast_ref::<Vec<u32>>().expect("a list");
    v.iter().enumerate().any(|(i, x)| v[..i].contains(x))
}

/// Lists with a value twice, the largest among them.
const TIES: Region = Region { name: "ties", ty: std::any::TypeId::of::<Vec<u32>>, takes: mr_core::Takes::Nothing, test: has_ties };

fn component(doc: &'static str, inputs: Vec<Port>, outputs: Vec<Port>, functions: Vec<FnDecl>, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, meta: &'static [(&'static str, &'static str)]) -> Component {
    Component { doc, inputs, outputs, knobs: vec![], functions, new, code: vec![], meta, known: mr_core::known::none, cases: Cases::default() }
}

fn once(name: &'static str, inputs: usize, writes: Vec<Write>) -> FnDecl {
    let reads = (0..inputs).map(|input| Read::Input { input, how: Access::AtAny }).collect();
    FnDecl { name, domain: Domain::Once, reads, writes, pure: true, apis: vec![apis().0] }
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
}];

/// A planted node type of the form [`FORM`].
fn planted_type(inputs: Vec<EdgeOf>, outputs: Vec<EdgeOf>) -> NodeType {
    NodeType { doc: "planted", inputs, outputs, checked_by: vec![], form: FORM }
}

const ONE: Write = Write::Output { port: 0, how: Out::One };

/// Twelve distinct values a frame; with `ties`, one value twice and the largest three times.
struct Values {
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
        io.put(0, v);
    }
}

fn values() -> Component {
    let mut c = component(
        "Planted generator: lists of distinct values, or with ties.",
        vec![],
        vec![list("values").within(TIES, &[("ties", 1.0)])],
        vec![once("values", 0, vec![ONE])],
        |k| Box::new(Values { seed: k.get("seed") as u32, ties: k.get("ties") == 1.0, frame: 0 }),
        GENERATOR,
    );
    c.knobs = vec![
        KnobDecl { name: "seed", default: 1.0, doc: "which values", modes: &[] },
        KnobDecl { name: "ties", default: 0.0, doc: "1: a value twice, the largest three times", modes: &[] },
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
    c.cases.keeps = keeps;
    c
}

const fn keeps(case: &'static str, mode: &'static str) -> Keeps {
    Keeps { case, mode, apis: &[] }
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

const TIE_MODES: &[Mode] = &[Mode { value: 0.0, name: "first" }, Mode { value: 1.0, name: "last" }];

/// The tie knob and its case, made by `ties`.
fn tie(c: &mut Component) {
    c.knobs.push(KnobDecl { name: "tie", default: 0.0, doc: "of tied values, 0 the first, 1 the last, 2 any", modes: TIE_MODES });
    c.knobs.push(KnobDecl { name: "rank", default: 0.0, doc: "which of the tied where any", modes: &[] });
    c.cases.decides.push(Case { knob: "tie", any: Some(Mode { value: 2.0, name: "any" }), made: &[TIES] });
    c.cases.rank = Some(Rank { knob: "rank", most: 16 });
}

fn pick_answers() -> Vec<Known> {
    let frame = |v: Vec<u32>, at: Vec<u32>| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(at))] };
    vec![
        Known { name: "largest third", frames: vec![frame(vec![1, 5, 9, 2], vec![2])] },
        Known { name: "tie: the first", frames: vec![frame(vec![9, 5, 9, 2], vec![0])] },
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
    tie(&mut c);
    c.known = pick_answers;
    c
}

/// A second reference of pick's type, deciding what an empty list gives.
fn pick_ref_empty() -> Component {
    let mut c = component(
        "Planted reference of pick, deciding the empty list.",
        vec![list("v")],
        vec![list("at")],
        vec![once("pick", 1, vec![ONE])],
        |k| Box::new(Pick { last: false, nothing: k.get("empty") == 1.0 }),
        REFERENCE,
    );
    c.knobs.push(KnobDecl { name: "empty", default: 0.0, doc: "an empty list gives 0 index 0, 1 nothing", modes: &[Mode { value: 0.0, name: "zero" }, Mode { value: 1.0, name: "nothing" }] });
    c.cases.decides.push(Case { knob: "empty", any: None, made: &[] });
    c.known = pick_answers;
    c
}

/// The index item `v` lands on, of eight; its distance is the value.
fn eight(_: &[u32]) -> [u32; 2] {
    [8, 1]
}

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
        name: "land",
        domain: Domain::Items { input: 0 },
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Nearest, Extent { input: 0, shape: eight }) }],
        pure: true,
        apis: vec![apis().0, apis().1],
    };
    let mut c = component("Planted technique: items land by value, the nearest wins.", vec![list("v")], vec![near("near")], vec![f], |_| Box::new(Land), TECHNIQUE);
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
    tie(&mut c);
    c.known = || {
        let frame = |v: Vec<u32>, at: Vec<u32>| Frame { inputs: vec![given(v)], expect: vec![Some(Expect::stored(Near(at)))] };
        vec![
            Known { name: "two indices", frames: vec![frame(vec![1, 10, 2], vec![0, 1, 3, 0, 0, 0, 0, 0])] },
            Known { name: "tie: the first", frames: vec![frame(vec![3, 3, 11], vec![0, 0, 0, 1, 0, 0, 0, 0])] },
        ]
    };
    c
}

fn library() -> mr_core::Library {
    let mut lib = mr_parts::library();
    let api = |native: bool| lib.apis.iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    APIS.get_or_init(|| (api(true), api(false)));
    lib.types.extend([
        ("planted_values", (|| planted_type(vec![], vec![EdgeOf::of::<Vec<u32>>()])) as fn() -> NodeType),
        ("planted_pick", || planted_type(vec![EdgeOf::of::<Vec<u32>>()], vec![EdgeOf::of::<Vec<u32>>()])),
        ("planted_land", || planted_type(vec![EdgeOf::of::<Vec<u32>>()], vec![EdgeOf::of::<Near>()])),
        ("planted_total", total_type),
    ]);
    lib.components.extend([
        ("values", values as fn() -> Component),
        ("pick_ref", pick_ref),
        ("pick_ref_empty", pick_ref_empty),
        ("pick_first", pick_first),
        ("pick_last", pick_last),
        ("pick_wrong", pick_wrong),
        ("pick_unstated_first", pick_unstated_first),
        ("pick_unstated_last", pick_unstated_last),
        ("pick_free_first", pick_free_first),
        ("pick_free_last", pick_free_last),
        ("pick_free_middle", pick_free_middle),
        ("pick_free_off", pick_free_off),
        ("pick_middle", pick_middle),
        ("pick_nothing", pick_nothing),
        ("land", land),
        ("land_ref", land_ref),
        ("total_exact", || total(&[("role", "exact"), ("carry", "wide")], |_| Box::new(Sum(0)))),
        ("total_sketch", || total(&[("role", "sketch"), ("carry", "dropped")], |_| Box::new(Sum(1)))),
        ("total_right", || total(&[("carry", "dropped"), ("role", "candidate")], |_| Box::new(Sum(0)))),
        ("total_off", || total(&[("role", "candidate"), ("carry", "wide")], |_| Box::new(Sum(1)))),
    ]);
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
    assert!(made.cases.is_empty() && made.free.is_empty() && made.uncovered.is_empty(), "{made}");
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

/// How a planted query decides a contact, a ray at a time.
#[derive(Clone, Copy, PartialEq)]
enum Resolve {
    /// One mode for one ray, the other for the next (by the ray's numbers).
    Mixed,
    /// Every ray by the case's first mode; where the modes' answers differ, the answer of neither.
    Off,
}

/// The answer by `resolve` of the two a free case's modes give for `ray`.
fn resolved<O: Orient>(resolve: Resolve, ray: &mr_core::Ray, modes: impl Fn(usize) -> Option<Hit<O>>) -> Option<Hit<O>> {
    if resolve == Resolve::Mixed {
        let bits = ray.origin.iter().chain(&ray.dir).fold(0u32, |a, x| (a ^ x.to_bits()).wrapping_mul(0x9e37_79b1).rotate_left(13));
        return modes((bits.wrapping_mul(0x85eb_ca6b) >> 31) as usize);
    }
    let (one, other) = (modes(0), modes(1));
    if one == other {
        return one;
    }
    // A material no generator gives (they are small).
    one.or(other).map(|h| Hit { material: 60_000, ..h })
}

/// Triangles met by one of two rules of their edges, closed or open, per ray.
struct Edges(triangles::Value, Resolve);

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

impl Edges {
    /// The nearest triangle (of equal ones the first) met by `ray`, its edges its own if `closed`.
    fn nearest<O: Orient>(&self, ray: &mr_core::Ray, tmax: f32, closed: bool) -> Option<Hit<O>> {
        let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
        let sub = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let mut best: Option<(f64, [f64; 3], bool, u16)> = None;
        for tri in self.0.iter() {
            let [a, b, c] = tri.corners.map(|p| p.map(f64::from));
            let n = cross(sub(b, a), sub(c, a));
            let towards = dot(n, d);
            let t = dot(n, sub(a, o)) / towards;
            if towards == 0.0 || !(0.0..=f64::from(tmax)).contains(&t) || best.is_some_and(|b| b.0 <= t) {
                continue;
            }
            let p = [0, 1, 2].map(|k| o[k] + t * d[k]);
            let inside = |(from, to)| {
                let side = dot(cross(sub(to, from), sub(p, from)), n);
                side > 0.0 || (closed && side == 0.0)
            };
            if [(a, b), (b, c), (c, a)].into_iter().all(inside) {
                best = Some((t, n, towards < 0.0, tri.material));
            }
        }
        best.map(|(t, n, facing, m)| Hit::new(t as f32, ray_query::cell_behind64(o, d, t), m, || triangles::orientation(n, facing)))
    }
}

impl<O: Orient> RayQuery<O> for Edges {
    fn cast(&self, ray: &mr_core::Ray, tmax: f32) -> Option<Hit<O>> {
        resolved(self.1, ray, |mode| self.nearest(ray, tmax, mode == 0))
    }
}

/// Cells met by one of two rules, touched or stepped through, per ray.
struct Contacts(Vec<ray_query::Cell>, Resolve);

impl<O: Orient> RayQuery<O> for Contacts {
    fn cast(&self, ray: &mr_core::Ray, tmax: f32) -> Option<Hit<O>> {
        let contact = [Contact::Touch, Contact::Step];
        resolved(self.1, ray, |mode| ray_query::nearest_cell_in(&self.0, ray, tmax, Rules { contact: contact[mode], ..Rules::default() }))
    }
}

/// A node giving [`Edges`]; whether its hits hold the orientation.
struct EdgesNode(Resolve, bool);

impl DynNode for EdgesNode {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris: &triangles::Value = io.input(0);
        ray_query::put(io, 0, self.1, Edges(tris.clone(), self.0));
    }
}

/// A node giving [`Contacts`]; whether its hits hold the orientation.
struct ContactsNode(Resolve, bool);

impl DynNode for ContactsNode {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        let (lo, hi) = volume.bounds();
        let mut cells = vec![];
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                for x in lo[0]..hi[0] {
                    let m = volume.material([x, y, z]);
                    if m != 0 {
                        cells.push(([x, y, z], m));
                    }
                }
            }
        }
        ray_query::put(io, 0, self.1, Contacts(cells, self.0));
    }
}

/// A technique with the ports and functions of the reference `of`, made by `new`, stating `mode`
/// of `case`.
fn like(of: &str, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, case: &'static str, mode: &'static str) -> Component {
    let c = mr_parts::library().component(of).expect("listed");
    let cases = Cases { keeps: vec![keeps(case, mode)], ..Cases::default() };
    Component { doc: "Planted technique.", new, meta: TECHNIQUE, knobs: vec![], known: mr_core::known::none, cases, ..c }
}

fn edges_mixed(k: &mr_core::Knobs) -> Box<dyn DynNode> {
    Box::new(EdgesNode(Resolve::Mixed, k.output_holds(0, ray_query::ORIENTATION)))
}
fn edges_off(k: &mr_core::Knobs) -> Box<dyn DynNode> {
    Box::new(EdgesNode(Resolve::Off, k.output_holds(0, ray_query::ORIENTATION)))
}
fn contacts_mixed(k: &mr_core::Knobs) -> Box<dyn DynNode> {
    Box::new(ContactsNode(Resolve::Mixed, k.output_holds(0, ray_query::ORIENTATION)))
}
fn contacts_off(k: &mr_core::Knobs) -> Box<dyn DynNode> {
    Box::new(ContactsNode(Resolve::Off, k.output_holds(0, ray_query::ORIENTATION)))
}

/// A free case is free of each element: a query deciding one ray by one mode and the next by
/// another scores equal where the case is left free, though by either mode decided it does not
/// (so both occur among the rays asked); an answer of neither mode is refused, at the rays where
/// the modes differ only.
#[test]
fn a_free_case_allows_each_element_its_own_mode_and_no_answer_of_none() {
    let mut lib = library();
    lib.components.extend([
        ("edges_mixed", (|| like("triangle_walk", edges_mixed, "edge", "any")) as fn() -> Component),
        ("edges_mixed_closed", || like("triangle_walk", edges_mixed, "edge", "closed")),
        ("edges_mixed_open", || like("triangle_walk", edges_mixed, "edge", "open")),
        ("edges_off", || like("triangle_walk", edges_off, "edge", "any")),
        ("contacts_mixed", || like("brute_walk", contacts_mixed, "contact", "any")),
        ("contacts_mixed_touch", || like("brute_walk", contacts_mixed, "contact", "touch")),
        ("contacts_mixed_step", || like("brute_walk", contacts_mixed, "contact", "step")),
        ("contacts_off", || like("brute_walk", contacts_off, "contact", "any")),
    ]);
    // Equal and compared, on the made inputs of every placement together.
    let made = |name: &str| -> (usize, usize) {
        let s = scores(&lib, name);
        let made = s.iter().filter(|s| s.regions.iter().any(|(_, r)| *r == "contacts"));
        made.map(|s| s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"))).fold((0, 0), |(e, t), i| (e + i.equal, t + i.total))
    };
    for (mixed, decided, off) in [
        ("edges_mixed", ["edges_mixed_closed", "edges_mixed_open"], "edges_off"),
        ("contacts_mixed", ["contacts_mixed_touch", "contacts_mixed_step"], "contacts_off"),
    ] {
        assert!(scores(&lib, mixed).iter().all(|s| fraction(s) == 1.0), "{mixed}");
        let (equal, total) = made(mixed);
        assert!(equal == total && total > 0, "{mixed}: {equal} of {total}");
        let wrong = decided.map(|name| {
            let (equal, total) = made(name);
            assert!(equal < total, "{name}: {equal} of {total}");
            total - equal
        });
        // At the rays where the modes differ the mixed query is wrong under one of the two.
        let (equal, total) = made(off);
        assert_eq!(total - equal, wrong[0] + wrong[1], "{off}: {equal} of {total}");
    }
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
    Component { new: |k| Box::new(Endless(Tied::of(k))), ..pick_ref() }
}

#[test]
fn a_reference_giving_no_rank_or_answers_without_end_is_refused() {
    let with = |of: fn() -> Component| {
        let mut lib = library();
        lib.components.iter_mut().find(|(n, _)| *n == "pick_ref").unwrap().1 = of;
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
        assert!(s.len() == 1 && s[0].outcome.as_ref().err() == Some(&why), "{s:?}");
    }
    let lib = with(pick_ref_endless);
    let s = scores(&lib, "pick_free_first");
    let why = "its reference gives answers that are new at every rank up to 16 of its knob `rank`, the most it declares";
    assert!(s.len() == 2 && s.iter().all(|s| s.outcome.as_ref().err().is_some_and(|e| e == why)), "{s:?}");
    // Where no case is free no rank is asked for.
    assert!(scores(&lib, "pick_last").iter().all(|s| fraction(s) == 1.0));
}

#[test]
fn a_type_with_two_references_checks_each_technique_against_the_one_deciding_its_cases() {
    let lib = library();
    let c = |n: &str| lib.component(n).unwrap();
    assert_eq!(reference_of(&lib, &c("pick_first")), Some("pick_ref"));
    assert_eq!(reference_of(&lib, &c("pick_nothing")), Some("pick_ref_empty"));
    assert_eq!(reference_of(&lib, &c("pick_unstated_first")), Some("pick_ref"), "the first of the library's order when nothing decides");
    let s = scores(&lib, "pick_nothing");
    assert!(!s.is_empty() && s.iter().all(|s| s.reference == "pick_ref_empty" && s.cases == vec![("empty", "nothing")] && fraction(s) == 1.0));
}

#[test]
fn a_case_no_reference_decides_is_flagged_not_failed() {
    let lib = library();
    let s = scores(&lib, "pick_middle");
    let (plain, made) = pair(&s);
    for s in [plain, made] {
        assert_eq!(s.uncovered, vec![("tie", "middle")]);
        assert!(s.cases.is_empty());
        assert!(s.to_string().contains("flagged: no reference of its type decides tie middle"), "{s}");
    }
    assert_eq!(fraction(plain), 1.0, "scored as measured under the default");
    assert_eq!(fraction(made), 1.0, "it keeps the first, the default");
}

#[test]
fn a_scatter_tie_is_the_api_fact_where_the_component_is_placed() {
    let lib = library();
    let c = lib.component("land").unwrap();
    for (api, decl) in &lib.apis {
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
    if gpu.iter().any(|s| s.outcome.as_ref().is_err_and(|e| e.contains("open"))) {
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
    lib.components.push(("total_sideways", || total(&[("role", "candidate"), ("carry", "sideways")], |_| Box::new(Sum(0)))));
    lib.components.push(("total_unstated", || total(&[("role", "candidate")], |_| Box::new(Sum(0)))));
    lib.components.push(("total_foreign", || total(&[("role", "candidate"), ("carry", "wide"), ("tie", "first")], |_| Box::new(Sum(0)))));
    lib.components.push(("total_twice", || total(&[("role", "exact"), ("carry", "wide"), ("role", "candidate")], |_| Box::new(Sum(0)))));
    lib.components.push(("no_type", || component("Planted: of no declared type.", vec![total_port("t")], vec![list("v")], vec![once("x", 1, vec![ONE])], |_| Box::new(Sum(0)), TECHNIQUE)));
    lib.types.push(("planted_total_again", total_type));
    let refused = mr_core::meta::refused(&lib);
    for r in &refused {
        println!("{r}");
    }
    let says = |what: &str| refused.iter().any(|r| r.contains(what));
    assert!(says("node types `planted_total` and `planted_total_again` both declare"));
    assert!(says("component `total_sideways`: its metadata does not fit the form of its node type `planted_total`: field `carry` allows no value `sideways` (it allows: wide, dropped)"));
    assert!(says("component `total_unstated`: its metadata does not fit the form of its node type `planted_total`: it states no value of field `carry`"));
    assert!(says("component `total_foreign`: its metadata does not fit the form of its node type `planted_total`: its type has no field `tie` (its fields: role, carry)"));
    assert!(says("component `total_twice`: its metadata does not fit the form of its node type `planted_total`: it states field `role` more than once"));
    assert!(says("component `no_type` takes"), "{refused:?}");
    assert!(says("no node type of the library declares nodes taking and giving that"));
    assert_eq!(refused.len(), 6, "nothing else: {refused:?}");
    // The check refuses them too, saying why, and scores nothing.
    for name in ["total_sideways", "no_type"] {
        let s = check(&lib, name, &SAMPLING);
        assert!(s.len() == 1 && s[0].outcome.as_ref().is_err_and(|e| e.starts_with(&format!("component `{name}`"))), "{name}: {s:?}");
    }
}

/// The planted source's type, checked by nodes taking `T` and giving `G`.
fn values_checked_by<T: 'static, G: 'static>() -> NodeType {
    let checked_by = vec![CheckedBy { inputs: vec![EdgeOf::of::<T>()], outputs: vec![EdgeOf::of::<G>()] }];
    NodeType { checked_by, ..planted_type(vec![], vec![EdgeOf::of::<Vec<u32>>()]) }
}

/// A type with inputs declaring checks.
fn land_checked() -> NodeType {
    NodeType { checked_by: values_checked_by::<Vec<u32>, Near>().checked_by, ..planted_type(vec![EdgeOf::of::<Vec<u32>>()], vec![EdgeOf::of::<Near>()]) }
}

#[test]
fn a_source_is_checked_by_what_its_type_declares() {
    let with = |name: &str, of: fn() -> NodeType| {
        let mut lib = library();
        lib.types.iter_mut().find(|(n, _)| *n == name).unwrap().1 = of;
        lib.components.push(("source", || Component { meta: TECHNIQUE, ..values() }));
        lib
    };
    let found = |lib: &mr_core::Library| mr_core::check::references_of(lib, &lib.component("source").unwrap());
    let refusal = |lib: &mr_core::Library, why: &str| {
        assert_eq!(mr_core::meta::refused(lib), vec![why.to_string()]);
        assert!(found(lib).is_empty());
        let s = check(lib, "source", &SAMPLING);
        assert!(s.len() == 1 && s[0].outcome.as_ref().err() == Some(&format!("component `source`: {why}")), "{s:?}");
    };
    // Found by the declared edge types alone, whatever the kind its measure tells.
    let lib = with("planted_values", values_checked_by::<Vec<u32>, Near>);
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    assert_eq!(found(&lib), vec!["land_ref"]);
    let lib = with("planted_values", values_checked_by::<Vec<u32>, Vec<u32>>);
    assert_eq!(found(&lib), vec!["pick_ref", "pick_ref_empty"]);
    // None declared: no reference of its type, as any other part.
    let lib = with("planted_values", || planted_type(vec![], vec![EdgeOf::of::<Vec<u32>>()]));
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    let s = check(&lib, "source", &SAMPLING);
    assert!(s.len() == 1 && s[0].outcome.as_ref().is_err_and(|e| e == "no reference of its type"), "{s:?}");
    // Declared, and no reference of the library; declared, and not taking the source's outputs.
    let (list, text, near) = (std::any::type_name::<Vec<u32>>(), std::any::type_name::<String>(), std::any::type_name::<Near>());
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
        },
        TOTAL_FORM[1],
    ];
    NodeType { form: FORM, ..total_type() }
}

#[test]
fn a_kind_added_to_one_type_touches_that_type_and_its_nodes_only() {
    let before = library();
    let mut after = library();
    after.types.iter_mut().find(|(n, _)| *n == "planted_total").unwrap().1 = total_draft_type;
    after.components.push(("total_draft", || total(&[("role", "draft"), ("carry", "wide")], |_| Box::new(Sum(0)))));
    assert!(mr_core::meta::refused(&after).is_empty(), "{:?}", mr_core::meta::refused(&after));
    assert_eq!(meanings(&before, &[]), meanings(&after, &["total_draft"]), "every other node is what it was");
    let c = after.component("total_draft").unwrap();
    assert_eq!(mr_core::meta::meaning(&after, &c), Some(Meaning::Compared));
    assert_eq!(mr_core::check::references_of(&after, &c), vec!["total_exact"]);
    assert!(scores(&after, "total_draft").iter().all(|s| fraction(s) == 1.0));
    // Without the type's new value, the same node is refused.
    let mut unchanged = library();
    unchanged.components.push(("total_draft", || total(&[("role", "draft"), ("carry", "wide")], |_| Box::new(Sum(0)))));
    assert_eq!(mr_core::meta::refused(&unchanged).len(), 1);
}

/// What the nodes of `pipeline` state, compiled, and what that does to `reference`: the knobs of
/// its nodes (node, knob, value), and the lines said.
fn adopted(pipeline: &str, reference: &str) -> (Vec<Stated>, Vec<mr_core::Knob>, Vec<String>) {
    let lib = library();
    let parse = |t: &str| mr_core::Graph::parse(t).unwrap();
    let program = mr_core::Program::compile(&parse(pipeline), &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let (set, did) = adopt(&lib, &program.stated(), &parse(reference));
    let knobs = set.nodes.iter().flat_map(|n| n.knobs.iter().map(|(k, v)| (n.id.clone(), k.clone(), *v))).collect();
    (program.stated(), knobs, did.lines())
}

const GIVEN: &str = "node v = values\n";

#[test]
fn a_reference_graph_is_set_to_what_the_pipelines_nodes_agree_on() {
    let picks = |a: &str, b: &str| format!("{GIVEN}node a = {a}\nnode b = {b}\nedge v.values -> a.v\nedge v.values -> b.v\noutput x = a.at\noutput y = b.at\n");
    let reference = format!("{GIVEN}node r = pick_ref\nnode s = pick_ref tie=0\nnode e = pick_ref_empty\nedge v.values -> r.v\nedge v.values -> s.v\nedge v.values -> e.v\noutput x = r.at\noutput y = s.at\noutput z = e.at\n");
    let knob = |n: &str, k: &str, v: f64| (n.to_string(), k.to_string(), v);
    // Agreed (one node states nothing): every knob of the case, one given in the text too.
    for other in ["pick_last", "pick_unstated_last"] {
        let (_, knobs, said) = adopted(&picks("pick_last", other), &reference);
        assert_eq!(knobs, [knob("r", "tie", 1.0), knob("s", "tie", 1.0)], "{other}");
        assert_eq!(said, ["tie = last (set on r, s)"]);
    }
    // Two cases, each on its own.
    let (_, knobs, said) = adopted(&picks("pick_last", "pick_nothing"), &reference);
    assert_eq!(knobs, [knob("r", "tie", 1.0), knob("s", "tie", 1.0), knob("e", "empty", 1.0)]);
    assert_eq!(said.len(), 2, "{said:?}");
    // Disagreed: the value stays, both named.
    let (_, knobs, said) = adopted(&picks("pick_first", "pick_last"), &reference);
    assert_eq!(knobs, [knob("s", "tie", 0.0)]);
    let api = apis().0;
    assert_eq!(said, [format!("tie: the pipeline's nodes disagree (first by a in {api}, last by b in {api}), the reference's value stays")]);
    // Free: no mode to set.
    let (_, knobs, said) = adopted(&picks("pick_free_first", "pick_free_last"), &reference);
    assert_eq!((knobs, said.len()), (vec![knob("s", "tie", 0.0)], 1));
    assert!(said[0].starts_with("tie = any: free"), "{said:?}");
    // Declared by none, or not in that mode: named.
    let (_, knobs, said) = adopted(&picks("pick_middle", "pick_nothing"), &format!("{GIVEN}node r = pick_ref\nedge v.values -> r.v\noutput x = r.at\n"));
    assert!(knobs.is_empty(), "{knobs:?}");
    assert_eq!(said, ["tie = middle: no reference node declares it", "empty = nothing: no reference node declares it"]);
    // As its API has it, of a node stating nothing itself.
    let land = format!("{GIVEN}node l = land\nedge v.values -> l.v\noutput x = l.near\n");
    let (stated, _, said) = adopted(&land, &format!("{GIVEN}node r = land_ref\nedge v.values -> r.v\noutput x = r.near\n"));
    assert_eq!(stated, [Stated { node: "l".into(), api: api.into(), case: "tie".into(), mode: "first".into() }]);
    assert_eq!(said, ["tie = first (set on r)"]);
}

/// A technique of the library made to state another mode of a case: its name, the case, the
/// mode.
static OTHERWISE: Mutex<Option<(&'static str, &'static str, &'static str)>> = Mutex::new(None);

fn otherwise() -> Component {
    let (name, case, mode) = OTHERWISE.lock().unwrap().expect("set");
    let mut c = mr_parts::library().component(name).expect("listed");
    c.cases.keeps.iter_mut().filter(|k| k.case == case).for_each(|k| k.mode = mode);
    c
}

/// Every case the library's techniques state decided is exercised by the check's inputs at every
/// placement: stated in any other mode of the reference, the technique scores lower there than
/// as it states it.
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
    let mut tried = 0;
    for (name, c, _) in mr_core::meta::meanings(&lib) {
        for k in &c.cases.keeps {
            let apis = lib.apis.iter().map(|(a, _)| *a).filter(|a| k.apis.is_empty() || k.apis.contains(a));
            let apis: Vec<&str> = apis.filter(|a| c.functions.iter().any(|f| f.apis.contains(a))).collect();
            for api in apis {
                let r = lib.component(policy(&lib, &c, Some(api)).expect("a reference").reference).expect("listed");
                let free = r.cases.decides.iter().any(|d| d.knob == k.case && d.any.is_some_and(|a| a.name == k.mode));
                for m in r.knobs.iter().filter(|d| d.name == k.case && !free).flat_map(|d| d.modes).filter(|m| m.name != k.mode) {
                    *OTHERWISE.lock().unwrap() = Some((name, k.case, m.name));
                    let mut planted = lib.clone();
                    planted.components.iter_mut().find(|(n, _)| *n == name).expect("listed").1 = otherwise;
                    let (as_stated, other) = (equal(&lib, name), equal(&planted, name));
                    for (placement, &stated) in as_stated.iter().filter(|(p, _)| p.starts_with(api)) {
                        let other = other[placement];
                        println!("{name} ({placement}): {} {} {stated} equal, stated {} {other}", k.case, k.mode, m.name);
                        assert!(other < stated, "{name} ({placement}): {} {} scores as {} does", k.case, m.name, k.mode);
                        tried += 1;
                    }
                }
            }
        }
    }
    assert!(tried > 0);
}
