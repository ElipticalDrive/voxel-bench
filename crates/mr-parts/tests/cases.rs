//! Corner-case policies in the checks of components, with planted components: a technique
//! states the mode it keeps of each case and its type's reference, deciding the case as a knob,
//! is set to it; inputs made to exercise the case show a wrong statement, and nothing else does.
//!
//! `pick` (the index of a list's largest value) keeps the first or the last of tied largest
//! values; `pick_ref` decides case `tie` (modes first and last, free mode any) and makes ties by
//! the region `ties`, which the generator `values` can stay inside. Stated right scores 100 %,
//! stated wrong lower on the made inputs only, unstated is checked under the default; stated
//! free scores 100 % whichever it keeps and the score names the case. A second reference of the
//! type, `pick_ref_empty`, decides case `empty`; a technique stating it is checked against it,
//! one stating a mode no reference decides is flagged, not failed. `land` scatters item indices,
//! nearest value wins, and states nothing: its tie is its API's (first on the CPU, any on the
//! GPU), read from the API it is placed on, and scores 100 % on made ties either way.
use std::sync::OnceLock;

use mr_core::check::{Sampling, Score, check, policy, reference_of};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{
    Access, ApiType, Case, Cases, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, Keeps, KnobDecl, Mode, Out, Port, Read, Region, Standing,
    Stored, Value, Write,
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

fn has_ties(v: &Value) -> bool {
    let v = v.downcast_ref::<Vec<u32>>().expect("a list");
    v.iter().enumerate().any(|(i, x)| v[..i].contains(x))
}

/// Lists with a value twice, the largest among them.
const TIES: Region = Region { name: "ties", ty: std::any::TypeId::of::<Vec<u32>>, contains: has_ties };

fn component(doc: &'static str, inputs: Vec<Port>, outputs: Vec<Port>, functions: Vec<FnDecl>, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, standing: Standing) -> Component {
    Component { doc, inputs, outputs, knobs: vec![], functions, new, code: vec![], standing, known: mr_core::known::none, cases: Cases::default() }
}

fn once(name: &'static str, inputs: usize, writes: Vec<Write>) -> FnDecl {
    let reads = (0..inputs).map(|input| Read::Input { input, how: Access::AtAny }).collect();
    FnDecl { name, domain: Domain::Once, reads, writes, pure: true, apis: vec![apis().0] }
}

const ONE: Write = Write::Output { port: 0, how: Out::One };

/// Twelve distinct values a frame; with `ties`, one value twice and the largest twice.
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
            if largest != v[1] {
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
        Standing::Generator,
    );
    c.knobs = vec![
        KnobDecl { name: "seed", default: 1.0, doc: "which values", modes: &[] },
        KnobDecl { name: "ties", default: 0.0, doc: "1: a value twice, the largest twice", modes: &[] },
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
    let mut c = component("Planted technique: the index of the largest value.", vec![list("v")], vec![list("at")], vec![once("pick", 1, vec![ONE])], new, Standing::Technique);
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
fn pick_middle() -> Component {
    pick(first, vec![keeps("tie", "middle")])
}
fn pick_nothing() -> Component {
    pick(|_| Box::new(Pick { last: false, nothing: true }), vec![keeps("empty", "nothing")])
}

const TIE_MODES: &[Mode] = &[Mode { value: 0.0, name: "first" }, Mode { value: 1.0, name: "last" }];

/// The tie knob and its case, made by `ties`.
fn tie(c: &mut Component) {
    c.knobs.push(KnobDecl { name: "tie", default: 0.0, doc: "of tied values, 0 the first, 1 the last", modes: TIE_MODES });
    c.cases.decides.push(Case { knob: "tie", any: Some("any"), made: &[TIES] });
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
        |k| Box::new(Pick { last: k.get("tie") == 1.0, nothing: false }),
        Standing::Reference,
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
        Standing::Reference,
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
    let mut c = component("Planted technique: items land by value, the nearest wins.", vec![list("v")], vec![near("near")], vec![f], |_| Box::new(Land), Standing::Technique);
    c.code = vec![(apis().1, LAND)];
    c
}

/// Land's reference: of tied items the first or the last.
struct LandRef(bool);

impl DynNode for LandRef {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let mut out = vec![0; 8];
        for k in 0..8u32 {
            let at = v.iter().enumerate().filter(|(_, x)| *x % 8 == k).map(|(i, x)| (*x, i as u32));
            let best = at.clone().map(|(x, _)| x).min();
            let mut tied = at.filter(|(x, _)| Some(*x) == best).map(|(_, i)| i + 1);
            out[k as usize] = if self.0 { tied.next_back() } else { tied.next() }.unwrap_or(0);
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
        |k| Box::new(LandRef(k.get("tie") == 1.0)),
        Standing::Reference,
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
        ("pick_middle", pick_middle),
        ("pick_nothing", pick_nothing),
        ("land", land),
        ("land_ref", land_ref),
    ]);
    lib
}

const SAMPLING: Sampling = Sampling { seeds: Vec::new(), frames: 3 };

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
    for name in ["pick_free_first", "pick_free_last"] {
        let s = scores(&lib, name);
        let (plain, made) = pair(&s);
        assert_eq!((fraction(plain), fraction(made)), (1.0, 1.0), "{name}");
        assert_eq!(made.free, vec!["tie"]);
        assert!(made.to_string().contains("case tie any (left free)"), "{made}");
    }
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
