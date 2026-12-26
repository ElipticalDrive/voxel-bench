//! Members on the GPU: a planted type of members, `nest`, its member `a` a value of open
//! functions (`get(k)`) and its member `inner` a type of members again, whose member `u` is
//! such a value. A provider gives each member's functions where it is held, named in its WGSL
//! as `$self.out.a.get` and `$self.out.inner.u.get`; one reader calls `$t.a.get`, another
//! `$t.inner.u.get`, over a grid. On the CPU and in a unit on the GPU, every value equals.
//! And a node giving one stored member alone (`duo`, its member `a`) is known, asked for its
//! state, compared with its reference, and drawn into
//! sampled structures as one giving a value of that member's type is.
//! And a node reading two members, each in another member of the value (`tree`: `x.a` and
//! `y.b`), is handed both, in its dynamic form, built and for its known answers.
use mr_testing::{stored_words, unopened};
use std::any::{Any, TypeId};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use mr_core::check::{Sampling, Score, check};
use mr_core::structure::Settings;
use mr_core::picked;
use mr_core::known::{self, Expect, Frame, Known, given};
use mr_core::{
    Access, Builds, Category, Component, Domain, DynNode, EdgeOf, Extent, FnDecl, BuiltStructure, InputOf, Io, KnobDecl, Library, MetaField, NodeType, Options,
    Out, OutputOf, Parts, Port, Read, Stored, TypePart, Value, Write,
};
use mr_parts::planted::{self, nested};
use mr_testing::{built, placed};

const N: u32 = 16;

fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

/// Values by index.
type Get = Arc<dyn Fn(u32) -> u32 + Send + Sync>;

struct Nest;
struct Inner;
struct A(Get);
struct U(Get);

const NEST: &[TypePart] = &[
    TypePart { name: "a", doc: "a member of open functions", needs: &[] },
    TypePart { name: "inner", doc: "a member of members", needs: &[] },
];
const INNER: &[TypePart] = &[TypePart { name: "u", doc: "a member of open functions", needs: &[] }];

fn inner_variant(held: u32) -> Port {
    match held {
        1 => Port::of::<U>("").category(Category::new("nest inner u", "values by index")),
        _ => Port::of::<Inner>("").category(Category::new("nest inner", "a member of members")),
    }
}

fn nest_variant(held: u32) -> Port {
    match held {
        1 => Port::of::<A>("").category(Category::new("nest a", "values by index")),
        2 => inner_variant(0).parts(Parts { parts: INNER, variant: mr_core::variant(inner_variant), stated: &[], members: true, input_knobs: &[] }),
        _ => Port::of::<Nest>("").category(Category::new("nest", "a member and a member of members")),
    }
}

fn nest(name: &'static str) -> Port {
    Port { name, ..nest_variant(0) }.parts(Parts { parts: NEST, variant: mr_core::variant(nest_variant), stated: &[], members: true, input_knobs: &[] })
}

/// A list of words: one `u32` per element.
fn list(name: &'static str) -> Port {
    planted::list(name, apis())
}

fn component(
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    f: FnDecl,
    new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static,
    wgsl: &'static str,
) -> Component {
    Component {
        inputs,
        outputs,
        functions: vec![f],
        code: if wgsl.is_empty() { vec![] } else { vec![(apis().1, wgsl)] },
        ..Component::new("A planted part.", mr_core::node_maker(new))
    }
}

fn of_a(k: u32) -> u32 {
    k * 2 + 1
}

fn of_u(k: u32) -> u32 {
    k * 3 + 5
}

/// Gives each member held: `a` by [`of_a`], `inner.u` by [`of_u`].
struct Give(Option<usize>, Option<usize>);

impl DynNode for Give {
    fn call(&mut self, _: usize, io: &mut Io) {
        if let Some(a) = self.0 {
            io.put(a, A(Arc::new(of_a)));
        }
        if let Some(u) = self.1 {
            io.put(u, U(Arc::new(of_u)));
        }
    }
}

const GIVE_WGSL: &str = "
$holds out.a
fn $self.out.a.get(k: u32) -> u32 { return k * 2u + 1u; }
$end
$holds out.inner.u
fn $self.out.inner.u.get(k: u32) -> u32 { return k * 3u + 5u; }
$end
";

fn give() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("nest", Domain::Open)
    };
    let new = |k: &mr_core::Knobs| {
        let u = k.member_out(0, "inner").and_then(|i| k.member_out(i, "u"));
        Box::new(Give(k.member_out(0, "a"), u)) as Box<dyn DynNode>
    };
    component(vec![], vec![nest("out").gives("a").gives("inner.u")], f, new, GIVE_WGSL)
}

/// Per index `k`: the member read at `k`, plus 100.
struct Reader(usize, fn(&Value) -> &Get);

impl DynNode for Reader {
    fn call(&mut self, _: usize, io: &mut Io) {
        let get = (self.1)(io.value(self.0).expect("its member given")).clone();
        io.put(0, io.places().map(|px| get(px[0]) + 100).collect::<Vec<u32>>());
    }
}

fn reader(
    part: &'static str,
    at: fn(&mr_core::Knobs) -> Option<usize>,
    get: fn(&Value) -> &Get,
    wgsl: &'static str,
) -> Component {
    let f = FnDecl {
        reads: vec![Read::Input { input: 1, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("read", Domain::Grid(Extent { input: 0, shape: &planted::FLAT }))
    };
    let new = move |k: &mr_core::Knobs| Box::new(Reader(at(k).expect("its member held"), get)) as Box<dyn DynNode>;
    component(vec![list("size"), nest("t").reads(part)], vec![list("out")], f, new, wgsl)
}

fn read_a() -> Component {
    reader(
        "a",
        |k| k.member_in(1, "a"),
        |v| &v.downcast_ref::<A>().expect("a").0,
        "fn $self.read(px: vec2<u32>, extent: vec2<u32>) -> u32 { return $t.a.get(px.x) + 100u; }\n",
    )
}

fn read_u() -> Component {
    reader(
        "inner.u",
        |k| k.member_in(k.member_in(1, "inner")?, "u"),
        |v| &v.downcast_ref::<U>().expect("u").0,
        "fn $self.read(px: vec2<u32>, extent: vec2<u32>) -> u32 { return $t.inner.u.get(px.x) + 100u; }\n",
    )
}

fn library() -> Library {
    let mut lib = mr_parts::library();
    lib.components_mut().extend([
        ("size", mr_core::component_maker(|| planted::size(&[N, 1], apis()))),
        ("give_nest", mr_core::component_maker(give)),
        ("read_a", mr_core::component_maker(read_a)),
        ("read_u", mr_core::component_maker(read_u)),
    ]);
    lib
}

/// The planted structure, its provider and readers in unit `gpu` if `gpu`; `readers` of them.
fn structure(gpu: bool, readers: &[&str]) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let n = s.node("size").named("n");
        let t = placed(s.node("give_nest").named("t"), gpu);
        for r in readers {
            let reader = placed(s.node(r).named(r), gpu);
            reader.read("size", n.out("size"));
            reader.read("t", t.out("out"));
            s.output(reader.out("out")).named(r);
        }
    })
}

/// A reader by name and the values it reads, before it adds 100.
type Reads = (&'static str, fn(u32) -> u32);

/// A node giving members and nodes reading a member and a member of a member, by the open
/// functions of each, equal on the CPU and on the GPU; read alone, each member is given alone.
#[test]
fn members_and_members_of_members_are_given_and_read_on_the_gpu_by_their_dotted_names() {
    let lib = library();
    let want = |f: fn(u32) -> u32| (0..N).map(|k| f(k) + 100).collect::<Vec<u32>>();
    let (a, u): (Reads, Reads) = (("read_a", of_a), ("read_u", of_u));
    for on_gpu in [false, true] {
        for readers in [&[a, u][..], &[a], &[u]] {
            let names: Vec<&str> = readers.iter().map(|r| r.0).collect();
            let what = format!("{names:?} {}", if on_gpu { "on the gpu" } else { "on the cpu" });
            let mut p = match mr_core::Program::compile(&structure(on_gpu, &names), &lib) {
                Ok(p) => p,
                Err(e) if on_gpu && unopened(&e) => {
                    eprintln!("SKIPPED on the GPU: {e:?}");
                    return;
                }
                Err(e) => panic!("{what}: {e:?}"),
            };
            for frame in 0..2 {
                let out = stored_words(&mut p);
                for (r, f) in readers {
                    assert_eq!(out[*r], want(*f), "{what}, frame {frame}");
                }
            }
        }
    }
}

/// A type of members, its member `a` a stored value ([`Listed`]).
struct Duo;
#[derive(Clone, Debug, PartialEq)]
struct Listed(Vec<u32>);

const DUO: &[TypePart] = &[
    TypePart { name: "a", doc: "a stored member", needs: &[] },
    TypePart { name: "b", doc: "a member nothing here gives", needs: &[] },
];

fn listed(name: &'static str) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Listed>().expect("a member").0.clone();
    let download = |w: &[u32], _: Option<Value>, _: u32| Box::new(Listed(w.to_vec())) as Value;
    Port::of::<Listed>(name)
        .category(Category::new("duo a", "a stored member"))
        .stored(Stored {
            input_knobs: &[planted::sight::PRECISION],
            ..Stored::new(1, upload, download)
        })
}

fn duo_variant(held: u32) -> Port {
    match held {
        1 => listed(""),
        2 => Port::of::<A>("").category(Category::new("duo b", "values by index")),
        _ => Port::of::<Duo>("").category(Category::new("duo", "two members")),
    }
}

fn duo(name: &'static str) -> Port {
    Port { name, ..duo_variant(0) }
        .parts(Parts { parts: DUO, variant: mr_core::variant(duo_variant), stated: &[], members: true, input_knobs: &[] })
        .generators(&["duo_values"])
}

/// Each item of `duo.a` plus one, the last `off` more; the values alone where nothing is read.
struct Up {
    generates: bool,
    off: u32,
    ran: u32,
}

impl DynNode for Up {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.ran += 1;
        let mut v = if self.generates { (0..9).map(|k| k * self.ran).collect() } else { io.input::<Listed>(0).0.clone() };
        v.iter_mut().for_each(|x| *x += 1);
        if let Some(last) = v.last_mut() {
            *last += self.off;
        }
        io.put(0, Listed(v));
    }
}

fn answers() -> Vec<Known> {
    let frame = |v: &[u32], w: &[u32]| Frame {
        inputs: vec![given(Listed(v.to_vec()))],
        expect: vec![Some(Expect::stored(Listed(w.to_vec())))],
    };
    vec![
        Known { name: "two", at: vec![], frames: vec![frame(&[1, 5], &[2, 6])] },
        Known { name: "one", at: vec![], frames: vec![frame(&[7], &[8])] },
    ]
}

/// The node [`Up`] adding `off` more, stating itself as `is`.
fn up(is: &'static [(&'static str, &'static str)], off: u32) -> Component {
    let generates = is[0].1 == "generator";
    let inputs = if generates { vec![] } else { vec![duo("in").reads("a")] };
    let state = if generates { vec![Write::State] } else { vec![] };
    let f = FnDecl {
        reads: if generates { vec![Read::State] } else { vec![Read::Input { input: 0, how: Access::AtAny }] },
        writes: [state, vec![Write::Output { port: 0, how: Out::Emit }]].concat(),
        apis: vec![apis().0],
        ..FnDecl::new("up", Domain::Once)
    };
    Component {
        meta: is,
        known: if generates { mr_core::known_maker(mr_core::known::none) } else { mr_core::known_maker(answers) },
        ..component(inputs, vec![duo("out").gives("a")], f, move |_| Box::new(Up { generates, off, ran: 0 }), "")
    }
}

/// The ports a planted node type takes or gives.
type Ports = Vec<(&'static str, EdgeOf)>;

/// A planted node type known by `T`.
fn planted_type<T: Any>(inputs: Ports, outputs: Ports, form: &'static [MetaField]) -> NodeType {
    let inputs = inputs.into_iter().map(|(name, e)| InputOf::new(name, e)).collect();
    let outputs = outputs.into_iter().map(|(name, e)| OutputOf::new(name, e)).collect();
    NodeType { doc: "planted", is: Some(TypeId::of::<T>()), inputs, outputs, form, ..Default::default() }
}

fn duo_library() -> Library {
    fn ty<T: Any>(inputs: Ports) -> NodeType {
        planted_type::<T>(inputs, vec![("out", EdgeOf::of::<Listed>())], &[MetaField::IS_COMPARED])
    }
    let mut lib = mr_parts::library();
    lib.types_mut().extend([
        ("planted_duo", (|| NodeType { form: &[MetaField::IS_SOURCE], ..ty::<Duo>(vec![]) }) as fn() -> NodeType),
        ("planted_up", || ty::<Up>(vec![("in", EdgeOf::of::<Listed>())])),
    ]);
    lib.components_mut().extend([
        ("duo_values", mr_core::component_of::<Duo>(|| up(&[("is", "generator")], 0))),
        ("up_reference", mr_core::component_of::<Up>(|| up(&[("is", "reference")], 0))),
        ("up_right", mr_core::component_of::<Up>(|| up(&[("is", "technique")], 0))),
        ("up_wrong", mr_core::component_of::<Up>(|| up(&[("is", "technique")], 3))),
    ]);
    lib
}

/// A known answer states the member's value, word for word in its stored form: the right one
/// is trusted, one giving another value is not.
#[test]
fn a_node_giving_one_stored_member_is_held_to_its_known_answers() {
    assert_eq!(known::trust_reference(&up(&[("is", "reference")], 0)), Ok(2));
    let why = known::trust(&up(&[("is", "technique")], 3)).expect_err("another value");
    assert!(why.contains("element 1: [9], expected [6]"), "{why}");
}

/// A function giving one stored member is seen to read its state unsaid by what it gives, and
/// a knob needing recompilation of the member it reads reaches the node made for its answers.
#[test]
fn a_node_giving_one_stored_member_is_seen_to_read_its_state() {
    let mut c = up(&[("is", "generator")], 0);
    c.functions[0].reads.clear();
    let why = known::undeclared_state_reads(&mr_parts::library(), &c, &known::known_reads(&c), &|_, _| None).expect_err("unsaid");
    assert!(why.contains("`out` differs"), "{why}");
    let mut c = up(&[("is", "technique")], 0);
    c.new = mr_core::node_maker(|k| {
        assert!(k.recompiled("precision").is_some(), "its member's knob reaches it");
        Box::new(Up { generates: false, off: 0, ran: 0 })
    });
    assert_eq!(known::trust(&c), Ok(2));
}

/// The check compares the member given with the reference's, under the output's own name, and
/// counts what it changes of the member read; a wrong value is found.
#[test]
fn a_technique_giving_one_stored_member_is_scored_against_its_reference() {
    let lib = duo_library();
    let sampling = Sampling { seeds: vec![1, 2], frames: 3, ways: Sampling::WAYS };
    let fraction = |name: &str| {
        let scores = check(&lib, name, &sampling);
        assert!(!scores.is_empty(), "{name}: no score");
        let of = |s: &Score| {
            let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
            assert_eq!(ideal.outputs.iter().map(|o| o.output.as_str()).collect::<Vec<_>>(), ["out"], "{s}");
            assert_eq!(ideal.outputs[0].changed.len(), 1, "{s}: what it changed of its input is counted");
            (ideal.equal, ideal.total)
        };
        scores.iter().map(of).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    };
    let (equal, total) = fraction("up_right");
    assert!(total > 0 && equal == total, "{equal} of {total}");
    let (equal, total) = fraction("up_wrong");
    assert_eq!(equal * 9, total * 8, "one item of nine wrong: {equal} of {total}");
}

/// Nine times its seed, as the member's value (`MEMBER`) or as a list of words.
struct Seeded<const MEMBER: bool>(u32);

impl<const MEMBER: bool> DynNode for Seeded<MEMBER> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = vec![self.0; 9];
        if MEMBER { io.put(0, Listed(v)) } else { io.put(0, v) }
    }
}

fn seeded<const MEMBER: bool>() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Emit }],
        apis: vec![apis().0],
        ..FnDecl::new("seeded", Domain::Once)
    };
    let out = if MEMBER { listed("out") } else { list("out") };
    Component {
        meta: &[("is", "generator")],
        knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which values", ..Default::default() }],
        ..component(vec![], vec![out], f, |k| Box::new(Seeded::<MEMBER>(k.get("seed") as u32)), "")
    }
}

/// Each item of its first input plus one, taking no `hint` (`None`); taking it, plus two where it
/// is bound to a value beginning as the first input's does, plus one and what `Some` says more
/// where it is not connected.
struct Hinted(Option<u32>);

impl DynNode for Hinted {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.input::<Listed>(0).0.clone();
        let more = match self.0 {
            Some(unbound) if io.value(1).is_none() => unbound,
            Some(_) => u32::from(io.input::<Vec<u32>>(1)[0] == v[0]),
            None => 0,
        };
        io.put(0, Listed(v.iter().map(|x| x + 1 + more).collect()));
    }
}

fn hinted(is: &'static [(&'static str, &'static str)], hint: Option<u32>) -> Component {
    let read = |input| Read::Input { input, how: Access::AtAny };
    let mut inputs = vec![listed("in").generators(&["seeded_member"])];
    if hint.is_some() {
        inputs.push(list("hint").generators(&["seeded_words"]).optional());
    }
    let f = FnDecl {
        reads: (0..inputs.len()).map(read).collect(),
        writes: vec![Write::Output { port: 0, how: Out::Emit }],
        apis: vec![apis().0],
        ..FnDecl::new("hinted", Domain::Once)
    };
    Component {
        meta: is,
        known: match (is == REFERENCE, hint) {
            (true, None) => mr_core::known_maker(answers),
            (true, Some(_)) => mr_core::known_maker(unhinted),
            _ => mr_core::known_maker(mr_core::known::none),
        },
        ..component(inputs, vec![listed("out")], f, move |_| Box::new(Hinted(hint)), "")
    }
}

/// The [`answers`] with no `hint` connected.
fn unhinted() -> Vec<Known> {
    let mut all = answers();
    all.iter_mut().flat_map(|k| &mut k.frames).for_each(|f| f.inputs.push(None));
    all
}

const REFERENCE: &[(&str, &str)] = &[("is", "reference")];
const TECHNIQUE: &[(&str, &str)] = &[("is", "technique")];

/// The planted library with the generators [`Hinted`] is fed by, its type naming the `hint` some
/// components have.
fn hinted_library() -> Library {
    let mut lib = duo_library();
    lib.components_mut().retain(|(name, _)| !name.starts_with("up_"));
    let words = || planted_type::<Seeded<false>>(vec![], vec![("out", EdgeOf::of::<Vec<u32>>())], &[MetaField::IS_SOURCE]);
    lib.types_mut().push(("planted_words", words));
    mr_testing::retyped(&mut lib, "planted_up", || {
        let hint = InputOf::new("hint", EdgeOf::of::<Vec<u32>>()).had_by_some().needed_by_some();
        let mut ty = planted_type::<Up>(vec![("in", EdgeOf::of::<Listed>())], vec![("out", EdgeOf::of::<Listed>())], &[MetaField::IS_COMPARED]);
        ty.inputs.push(hint);
        ty
    });
    lib.components_mut().extend([
        ("seeded_member", mr_core::component_of::<Duo>(seeded::<true>)),
        ("seeded_words", mr_core::component_of::<Seeded<false>>(seeded::<false>)),
    ]);
    lib
}

/// An optional input the reference lacks, of no feature, makes no other node type: the node is
/// compared with the reference, and fed that input alone, with a value other than the paired
/// one's (every item is wrong where it is not).
#[test]
fn an_optional_input_the_reference_lacks_is_fed_to_the_checked_node_alone() {
    let mut lib = hinted_library();
    lib.components_mut().extend([
        ("hinted_reference", mr_core::component_of::<Up>(|| hinted(REFERENCE, None))),
        ("hinted", mr_core::component_of::<Up>(|| hinted(TECHNIQUE, Some(0)))),
    ]);
    let made = lib.made();
    let ty = |name| made.type_name(made.parts.iter().find(|p| p.name == name).expect("planted"));
    assert_eq!((ty("hinted"), ty("hinted_reference")), (Some("planted_up"), Some("planted_up")));
    let scores = check(&lib, "hinted", &Sampling { seeds: vec![1, 2], frames: 2, ways: Sampling::WAYS });
    assert!(!scores.is_empty(), "no score");
    for s in scores {
        let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
        assert!(ideal.total > 0 && ideal.equal == ideal.total, "{s}");
    }
}

/// An optional input of no feature is fed one way more, not connected, the others fed as ever: a
/// node wrong only there scores less, whether or not its reference takes that input, and one right
/// there scores fully.
#[test]
fn a_node_wrong_only_where_an_optional_input_is_not_connected_is_found() {
    for (reference, more) in [(None, 0), (None, 3), (Some(0), 0), (Some(0), 3)] {
        let mut lib = hinted_library();
        lib.components_mut().extend([
            ("hinted_reference", mr_core::component_of::<Up>(move || hinted(REFERENCE, reference))),
            ("hinted", mr_core::component_of::<Up>(move || hinted(TECHNIQUE, Some(more)))),
        ]);
        let scores = check(&lib, "hinted", &Sampling { seeds: vec![1, 2], frames: 2, ways: Sampling::WAYS });
        assert_eq!(scores.len(), 1, "the way is no key of its own");
        let ideal = scores[0].outcome.as_ref().unwrap_or_else(|e| panic!("{}: {e}", scores[0]));
        let unfed = ideal.fed.iter().filter(|f| f.iter().any(|p| p == "hint: not connected")).count();
        assert_eq!(unfed, 1, "{:?}", ideal.fed);
        let wrong = if more > 0 { ideal.total / ideal.fed.len() } else { 0 };
        assert_eq!(ideal.equal, ideal.total - wrong, "a reference taking {reference:?}, {more} more: {}", scores[0]);
    }
}

/// The words of [`Seeded`] at its default seed, counting its runs.
struct Counted(Arc<AtomicU32>);

impl DynNode for Counted {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0.fetch_add(1, Ordering::Relaxed);
        io.put(0, vec![1u32; 9]);
    }
}

/// An edge into an optional input is never refused, though the type's reference takes that input:
/// while a component lacking it stands there, put there by a setting, the edge is unread and its
/// writer, read by nobody else, does not run; the structure and its text hold it, so that the
/// component having the input, set again, reads it as before.
#[test]
fn an_edge_into_an_optional_input_waits_unread_for_a_component_having_it() {
    let runs = Arc::new(AtomicU32::new(0));
    let mut lib = hinted_library();
    let counted = runs.clone();
    lib.components_mut().extend([
        ("member_source", mr_core::component_maker(|| Component { meta: &[], ..seeded::<true>() })),
        ("words_source", mr_core::component_maker(move || {
            let runs = counted.clone();
            Component { meta: &[], new: Arc::new(move |_| Box::new(Counted(runs.clone()))), ..seeded::<false>() }
        })),
        ("lacks_hint", mr_core::component_of::<Up>(|| hinted(TECHNIQUE, None))),
        ("takes_hint", mr_core::component_of::<Up>(|| hinted(REFERENCE, Some(0)))),
    ]);
    let first = built(|s| {
        let (member, words) = (s.node("member_source").named("member"), s.node("words_source").named("words"));
        let up = s.node("takes_hint").named("up");
        up.read("in", member.out("out"));
        up.read("hint", words.out("out"));
        s.output(up.out("out")).named("out");
    });
    let mut g = first.clone();
    // One more where the hint is not given, two where it is.
    for (component, each) in [("takes_hint", 3), ("lacks_hint", 2), ("takes_hint", 3)] {
        let set = Settings::parse([format!("up={component}").as_str()]).unwrap();
        set.apply(&mut g, &lib, &[]).unwrap();
        assert_eq!(g.edges, first.edges, "{component}");
        assert_eq!(g.to_string(), first.to_string().replace("takes_hint", component));
        let before = runs.load(Ordering::Relaxed);
        let mut p = mr_core::Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{component}: {e:?}"));
        let out = stored_words(&mut p);
        assert_eq!(out.values().collect::<Vec<_>>(), [&vec![each; 9]], "{component}: {out:?}");
        assert_eq!(runs.load(Ordering::Relaxed) > before, component == "takes_hint", "{component}");
        assert_eq!(p.edges().iter().any(|e| e.edge.contains("up.hint")), component == "takes_hint", "{component}");
    }
    assert_eq!(g, first);
}

/// Its input `a` less its input `b`, item by item; `a` the input of index `FIRST`.
struct Apart<const FIRST: usize>;

impl<const FIRST: usize> DynNode for Apart<FIRST> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let less = |(a, b): (&u32, &u32)| a.wrapping_sub(*b);
        let v = io.input::<Listed>(FIRST).0.iter().zip(&io.input::<Listed>(1 - FIRST).0).map(less).collect();
        io.put(0, Listed(v));
    }
}

fn apart<const FIRST: usize>(is: &'static [(&'static str, &'static str)]) -> Component {
    let read = |input| Read::Input { input, how: Access::AtAny };
    let f = FnDecl {
        reads: vec![read(0), read(1)],
        writes: vec![Write::Output { port: 0, how: Out::Emit }],
        apis: vec![apis().0],
        ..FnDecl::new("apart", Domain::Once)
    };
    let known = || {
        let answer = |name, a: &[u32], b: &[u32], out: &[u32]| Known {
            name,
            at: vec![],
            frames: vec![Frame {
                inputs: vec![given(Listed(a.to_vec())), given(Listed(b.to_vec()))],
                expect: vec![Some(Expect::stored(Listed(out.to_vec())))],
            }],
        };
        vec![answer("two", &[5, 9], &[1, 2], &[4, 7]), answer("one", &[3], &[1], &[2])]
    };
    let port = |name| listed(name).generators(&["seeded_member"]);
    let inputs = if FIRST == 0 { vec![port("a"), port("b")] } else { vec![port("b"), port("a")] };
    Component {
        meta: is,
        known: mr_core::known_maker(if FIRST == 0 { known } else { mr_core::known::none }),
        ..component(inputs, vec![listed("out")], f, |_| Box::new(Apart::<FIRST>), "")
    }
}

/// Two inputs of one edge type pair with the reference's by their names: a component listing
/// them in the other order is fed what the reference is, each value under its name.
#[test]
fn inputs_of_one_edge_type_pair_by_their_names_in_whatever_order() {
    let mut lib = duo_library();
    lib.components_mut().retain(|(name, _)| !name.starts_with("up_"));
    let ty = || {
        let port = |name| (name, EdgeOf::of::<Listed>());
        planted_type::<Apart<0>>(vec![port("a"), port("b")], vec![port("out")], &[MetaField::IS_COMPARED])
    };
    lib.types_mut().push(("planted_apart", ty));
    lib.components_mut().extend([
        ("seeded_member", mr_core::component_of::<Duo>(seeded::<true>)),
        ("apart_reference", mr_core::component_of::<Apart<0>>(|| apart::<0>(&[("is", "reference")]))),
        ("apart_other_order", mr_core::component_of::<Apart<0>>(|| apart::<1>(&[("is", "technique")]))),
    ]);
    let scores = check(&lib, "apart_other_order", &Sampling { seeds: vec![1, 2], frames: 2, ways: Sampling::WAYS });
    assert!(!scores.is_empty(), "no score");
    for s in scores {
        let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
        assert!(ideal.total > 0 && ideal.equal == ideal.total, "{s}");
    }
}

/// Each item of its first input, read as the member `a` of a `duo`, less that of its second, a
/// value of that member's type, giving `out`.
fn minus(out: Port) -> Component {
    let read = |input| Read::Input { input, how: Access::AtOwn };
    let f = FnDecl {
        reads: vec![read(0), read(1)],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0],
        ..FnDecl::new("less", Domain::Items { input: 0 })
    };
    let known = || {
        let frame = Frame {
            inputs: vec![given(Listed(vec![5, 9])), given(Listed(vec![1, 2]))],
            expect: vec![Some(Expect::stored(Listed(vec![4, 7])))],
        };
        vec![Known { name: "two", at: vec![], frames: vec![frame] }]
    };
    Component {
        known: mr_core::known_maker(known),
        ..component(vec![duo("a").reads("a"), listed("b")], vec![out], f, |_| Box::new(Apart::<0>), "")
    }
}

/// A node is handed, for its known answers, a member standing as its input at that input.
#[test]
fn known_answers_hand_a_member_standing_as_an_input_at_that_input() {
    assert_eq!(known::trust(&minus(listed("out"))), Ok(1));
}

/// A node writes an output standing as one member at that output, known and in a program.
#[test]
fn a_node_writes_an_output_standing_as_one_member() {
    assert_eq!(known::trust(&minus(duo("out").gives("a"))), Ok(1));
    // A node of a structure, no generator, giving the values one makes.
    let source = |out, off| Component { meta: &[], outputs: vec![out], ..up(&[("is", "generator")], off) };
    let mut lib = duo_library();
    lib.components_mut().extend([
        ("minus", mr_core::component_maker(|| minus(duo("out").gives("a")))),
        ("more", mr_core::component_maker(move || source(duo("out").gives("a"), 3))),
        ("few", mr_core::component_maker(move || source(listed("out"), 0))),
    ]);
    let g = built(|s| {
        let (more, few, minus) = (s.node("more"), s.node("few"), s.node("minus"));
        minus.read("a", more.out("out"));
        minus.read("b", few.out("out"));
        s.output(minus.out("out")).named("shown");
    });
    let mut p = mr_core::Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    for frame in 0..2 {
        assert_eq!(stored_words(&mut p)["shown.a"], [0, 0, 0, 0, 0, 0, 0, 0, 3], "frame {frame}");
    }
}

/// A sampled structure starts at a component giving one stored member, whether drawn or named,
/// shows it, and runs.
#[test]
fn a_sampled_structure_shows_an_output_standing_as_one_member() {
    use mr_core::sample::{Feeds, sample, sample_from};
    let mut lib = duo_library();
    lib.components_mut().retain(|(name, _)| ["duo_values", "up_reference", "up_right"].contains(name));
    let mut ran = 0;
    for seed in 0..20 {
        let from = sample_from(&lib, "up_right", seed).unwrap_or_else(|| panic!("seed {seed}: none grown from it"));
        for g in [sample(&lib, seed), from] {
            assert!(!g.outputs.is_empty(), "seed {seed}: it shows nothing:\n{g}");
            let Ok(mut p) = mr_core::Program::compile(&g, &lib) else { continue };
            Feeds::new(&lib, &p, seed).and_then(|mut f| f.feed(&mut p)).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{g}"));
            let shown = stored_words(&mut p);
            assert!(shown.keys().all(|n| n.ends_with("_out.a")) && shown.len() == g.outputs.len(), "seed {seed}: {:?}", shown.keys());
            ran += 1;
        }
    }
    assert!(ran > 0, "none was valid");
}

/// A type of members, each a type of members again: `x` of `a`, `y` of `b`, stored lists.
struct Tree;
struct X;
struct Y;

const TREE: &[TypePart] = &[
    TypePart { name: "x", doc: "a member of members", needs: &[] },
    TypePart { name: "y", doc: "a member of members", needs: &[] },
];
const TREE_X: &[TypePart] = &[TypePart { name: "a", doc: "a stored member", needs: &[] }];
const TREE_Y: &[TypePart] = &[TypePart { name: "b", doc: "a stored member", needs: &[] }];

fn members(port: Port, parts: &'static [TypePart], variant: fn(u32) -> Port) -> Port {
    port.parts(Parts { parts, variant: mr_core::variant(variant), stated: &[], members: true, input_knobs: &[] })
}

fn x_variant(held: u32) -> Port {
    let upload = |v: &Value| v.downcast_ref::<nested::A>().expect("its list").0.clone();
    let download = |w: &[u32], _: Option<Value>, _: u32| Box::new(nested::A(w.to_vec())) as Value;
    match held {
        1 => Port::of::<nested::A>("").category(Category::new("tree x a", "a list")).stored(Stored::new(1, upload, download)),
        _ => Port::of::<X>("").category(Category::new("tree x", "one list")),
    }
}

fn y_variant(held: u32) -> Port {
    let upload = |v: &Value| v.downcast_ref::<nested::B>().expect("its list").0.clone();
    let download = |w: &[u32], _: Option<Value>, _: u32| Box::new(nested::B(w.to_vec())) as Value;
    match held {
        1 => Port::of::<nested::B>("").category(Category::new("tree y b", "a list")).stored(Stored::new(1, upload, download)),
        _ => Port::of::<Y>("").category(Category::new("tree y", "one list")),
    }
}

fn tree_variant(held: u32) -> Port {
    match held {
        1 => members(x_variant(0), TREE_X, x_variant),
        2 => members(y_variant(0), TREE_Y, y_variant),
        _ => Port::of::<Tree>("").category(Category::new("tree", "two members of members")),
    }
}

fn tree(name: &'static str) -> Port {
    members(Port { name, ..tree_variant(0) }, TREE, tree_variant)
}

const TREE_SIZE: [u32; 2] = [5, 3];
const AS: [u32; 2] = [2, 9];
const BS: [u32; 3] = [4, 1, 6];

/// Gives [`AS`] and [`BS`] at the outputs of its two members.
struct Plant(usize, usize);

impl DynNode for Plant {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(self.0, nested::A(AS.to_vec()));
        io.put(self.1, nested::B(BS.to_vec()));
    }
}

fn plant() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Emit }],
        apis: vec![apis().0],
        ..FnDecl::new("plant", Domain::Once)
    };
    let new = |k: &mr_core::Knobs| {
        let leaf = |member, part| k.member_out(k.member_out(0, member).expect("held"), part).expect("held");
        Box::new(Plant(leaf("x", "a"), leaf("y", "b"))) as Box<dyn DynNode>
    };
    component(vec![], vec![tree("out").gives("x.a").gives("y.b")], f, new, "")
}

fn ramp() -> Component {
    let f = FnDecl { apis: vec![apis().0], ..planted::over_frame("ramp", &[], apis()) };
    let c = component(vec![list("size")], vec![list("v")], f, |_| Box::new(planted::Ramp), "");
    Component { code: vec![(apis().0, planted::RAMP)], ..c }
}

/// The node of [`nested::nested`].
fn read_tree() -> Component {
    let read = |input, how| Read::Input { input, how };
    let f = FnDecl {
        reads: vec![read(1, Access::AtOwn), read(2, Access::AtAny)],
        apis: vec![apis().0],
        ..planted::over_frame("nested", &[], apis())
    };
    let known = || {
        let lists = known::by_member(vec![("x.a", given(nested::A(vec![2, 9]))), ("y.b", given(nested::B(vec![4, 1])))]);
        let frame = Frame {
            inputs: vec![given(vec![2u32, 1]), given(vec![5u32, 6]), lists],
            expect: vec![Some(Expect::stored(vec![40_205u32, 10_906]))],
        };
        vec![Known { name: "two", at: vec![], frames: vec![frame] }]
    };
    let new = |k: &mr_core::Knobs| {
        let leaf = |member, part| k.member_in(k.member_in(2, member).expect("held"), part).expect("held");
        Box::new(nested::Nested { a: leaf("x", "a"), b: leaf("y", "b") }) as Box<dyn DynNode>
    };
    let inputs = vec![list("size"), list("v"), tree("t").reads("x.a").reads("y.b")];
    Component {
        known: mr_core::known_maker(known),
        code: vec![(apis().0, nested::CODE)],
        ..component(inputs, vec![list("out")], f, new, "")
    }
}

/// The reader of two members in different members, its list fused into it or apart: two frames
/// give what is worked out here.
fn reads_two_nested_members(fuse: bool) {
    let mut lib = mr_parts::library();
    lib.components_mut().extend([
        ("size", mr_core::component_maker(|| planted::size(&TREE_SIZE, apis()))),
        ("ramp", mr_core::component_maker(ramp)),
        ("plant", mr_core::component_maker(plant)),
        ("read_tree", mr_core::component_maker(read_tree)),
    ]);
    let g = built(|s| {
        let (size, ramp, plant) = (s.node("size").named("size"), s.node("ramp"), s.node("plant"));
        let r = s.node("read_tree").named("r");
        ramp.read("size", size.out("size"));
        r.read("size", size.out("size"));
        let edge = r.read("v", ramp.out("v"));
        if fuse { edge.fuse() } else { edge.apart() };
        r.read("t", plant.out("out"));
        s.output(r.out("out")).named("shown");
    });
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    let mut p = mr_core::Program::compile_with(&g, &lib, wait).unwrap_or_else(|e| panic!("{e:?}"));
    let made: Vec<&str> = p.builds().iter().map(|b| b.function.as_str()).collect();
    assert_eq!(made, if fuse { vec!["r.nested"] } else { vec![] });
    let at = |i: u32| (i * 7 + 3) % 61 + 100 * AS[i as usize % 2] + 10_000 * BS[i as usize % 3];
    let want: Vec<u32> = (0..TREE_SIZE[0] * TREE_SIZE[1]).map(at).collect();
    for frame in 0..2 {
        assert_eq!(stored_words(&mut p)["shown"], want, "frame {frame}");
    }
}

#[test]
fn a_made_form_is_handed_two_members_in_different_members() {
    reads_two_nested_members(false);
}

#[test]
fn built_code_is_handed_two_members_in_different_members() {
    reads_two_nested_members(true);
}

/// Known answers give each of the members by its name; one the node does not read is refused.
#[test]
fn known_answers_give_two_members_in_different_members_by_their_names() {
    let c = read_tree();
    assert_eq!(known::trust(&c), Ok(1));
    let other = known::by_member(vec![("x.b", given(nested::B(vec![1])))]);
    let inputs = [given(vec![2u32, 1]), given(vec![5u32, 6]), other];
    let why = known::call(&c, &inputs.each_ref().map(Option::as_ref)).expect_err("no such member");
    assert_eq!(why, "input `t` holds no member `x.b`");
}

/// Which ports have a place, and what is read there: a member of a port that stands as no one
/// member has its own, whatever is beside it.
#[test]
fn a_member_has_a_place_where_no_port_above_it_stands_for_it() {
    use mr_core::members::places;
    let (x, y) = ((0, "x", 1), (0, "y", 2));
    assert_eq!(places(5, &[x, y, (1, "a", 3), (2, "b", 4)]), [(0, 0), (1, 3), (2, 4)], "x.a and y.b");
    assert_eq!(places(4, &[x, y, (1, "a", 3)]), [(0, 0), (1, 3), (2, 2)], "x.a and y");
    assert_eq!(places(4, &[x, (1, "a", 2), (1, "b", 3)]), [(0, 1), (2, 2), (3, 3)], "x.a and x.b");
    assert_eq!(places(3, &[x, (1, "a", 2)]), [(0, 2)], "x.a");
}

/// A value of a type of three parts, of one Rust type whatever it holds: per element a word and
/// one for each part held.
#[derive(Clone)]
struct Three {
    held: u32,
    words: Vec<u32>,
}

/// The third is stated by input nodes alone, so a value no input node stated it of holds the
/// first two at most.
const THREE: &[TypePart] = &[
    TypePart { name: "x", doc: "a part given on demand", needs: &[] },
    TypePart { name: "y", doc: "a part given on demand", needs: &[] },
    TypePart { name: "z", doc: "a part stated", needs: &[] },
];

fn width(held: u32) -> usize {
    1 + held.count_ones() as usize
}

/// How a [`Three`] holding the parts `HELD` divides; it takes no other.
struct Holding<const HELD: u32>;

impl<const HELD: u32> mr_core::Split for Holding<HELD> {
    const NAME: &'static str = "held";
    type Value = Three;
    type Piece = Three;
    const REACH: mr_core::Across = mr_core::Across::Anywhere;
    fn count(v: &Three) -> usize {
        v.words.len() / width(v.held)
    }
    fn piece(v: &Three, cells: &mr_core::Cells) -> Three {
        assert_eq!(v.held, HELD, "split as a value holding other parts");
        Three { held: HELD, words: cells.of(&v.words, width(HELD)).flatten().copied().collect() }
    }
    fn join(pieces: Vec<(mr_core::Cells, Three)>, _: Option<Three>) -> Three {
        assert!(pieces.iter().all(|(_, p)| p.held == HELD), "joined of pieces holding other parts");
        let words = pieces.into_iter().map(|(cells, p)| (cells, p.words)).collect();
        Three { held: HELD, words: mr_core::split::joined(words, width(HELD)) }
    }
}

/// Every variant shares one Rust type and one `upload`; that of `x` and `y` alone divides their
/// values.
fn three_variant(held: u32) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Three>().expect("its value").words.clone();
    let download = |w: &[u32], _: Option<Value>, held: u32| Box::new(Three { held, words: w.to_vec() }) as Value;
    let port = Port::of::<Three>("").category(Category::new("planted threes", "a word and three parts")).stored(Stored::new(width(held), upload, download));
    if held == 0b11 { port.splits::<Holding<0b11>>() } else { port.splits::<Holding<0>>() }
}

struct Threes(u32);

impl DynNode for Threes {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Three { held: self.0, words: (0..5 * width(self.0) as u32).map(|k| 7 * k + 1).collect() });
    }
}

/// A value holding two of its type's three parts is split by the variant holding those two and
/// comes back word for word holding them, though all variants share one Rust type and one stored
/// form's functions: what it holds is stated, not found by them.
#[test]
fn a_value_holding_two_of_three_parts_comes_back_from_its_split() {
    let out = || {
        Port { name: "out", ..three_variant(0) }
            .parts(Parts { parts: THREE, variant: mr_core::variant(three_variant), stated: &["z"], members: false, input_knobs: &[] })
            .generators(&["planted_threes"])
            .gives("x")
            .gives("y")
    };
    let f = || FnDecl { writes: vec![Write::Output { port: 0, how: Out::One }], apis: vec![apis().0], ..FnDecl::new("threes", Domain::Once) };
    let held = |k: &mr_core::Knobs| THREE.iter().enumerate().filter(|(_, p)| k.output_holds(0, p.name)).fold(0, |m, (b, _)| m | 1 << b);
    let mut lib = mr_parts::library();
    lib.types_mut().push(("planted_three", || planted_type::<Three>(vec![], vec![("out", EdgeOf::of::<Three>())], &[MetaField::IS_SOURCE])));
    lib.components_mut().push((
        "planted_threes",
        mr_core::component_of::<Three>(move || Component { meta: &[("is", "generator")], ..component(vec![], vec![out()], f(), move |k| Box::new(Threes(held(k))), "") }),
    ));
    let tried = mr_core::check::split_round_trips(&lib);
    let (_, _, of) = tried.iter().find(|(n, ..)| *n == std::any::type_name::<Three>()).expect("the type's split tried");
    assert!(matches!(of, Ok(n) if *n > 0), "{of:?}");
}

/// Its seed and how many times it ran, as two words: a value, or (`OPEN`) functions by index over
/// its state, of a type that states no empty value.
struct Counting<const OPEN: bool> {
    seed: u32,
    ran: u32,
}

impl<const OPEN: bool> DynNode for Counting<OPEN> {
    fn call(&mut self, f: usize, io: &mut Io) {
        self.ran += u32::from(f == 0);
        let v = [self.seed, self.ran];
        match (OPEN, f) {
            (false, _) => io.put(0, v.to_vec()),
            (true, 0) => {}
            (true, _) => io.put(0, A(Arc::new(move |k| v[k as usize]))),
        }
    }
    fn words_version(&self) -> u64 {
        u64::from(self.ran)
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.seed, self.ran]]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        (self.seed, self.ran) = (words[0][0], words[0][1]);
    }
}

/// A port of what [`Counting`] gives, fed by it.
fn counted<const OPEN: bool>(name: &'static str) -> Port {
    match OPEN {
        true => Port::of::<A>(name).category(Category::new("counted", "values by index")).generators(&["counting"]),
        false => list(name).generators(&["counting"]),
    }
}

fn counting<const OPEN: bool>() -> Component {
    let f = FnDecl { reads: vec![Read::State], writes: vec![Write::State], apis: vec![apis().0], ..FnDecl::new("count", Domain::Once) };
    let write = |how| Write::Output { port: 0, how };
    let functions = match OPEN {
        true => vec![f.clone(), FnDecl { writes: vec![write(Out::Callable)], ..FnDecl { name: "value", domain: Domain::Open, ..f } }],
        false => vec![FnDecl { writes: vec![Write::State, write(Out::Emit)], ..f }],
    };
    Component {
        meta: &[("is", "generator")],
        knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which values", ..Default::default() }],
        functions,
        outputs: vec![counted::<OPEN>("out")],
        ..Component::new("A planted part.", mr_core::node_maker(|k| Box::new(Counting::<OPEN> { seed: k.get("seed") as u32, ran: 0 })))
    }
}

/// By how many runs its input `now` is past its input `before`, or 1000 where the two are not of
/// one seed, 2000 where only `before` is given, 3000 where it is not; the number it is made with
/// in place of the first two, or (the second) of the third.
struct Since<const OPEN: bool>(Option<u32>, Option<u32>);

impl<const OPEN: bool> DynNode for Since<OPEN> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let of = |i: usize| {
            let v = io.value(i)?;
            Some(if OPEN { [0, 1].map(|k| (v.downcast_ref::<A>().expect("functions").0)(k)) } else { v.downcast_ref::<Vec<u32>>().expect("words")[..].try_into().expect("two") })
        };
        let since = match (of(0), of(1)) {
            (Some([s, now]), Some([t, before])) => self.0.unwrap_or(if s == t { now.wrapping_sub(before) } else { 1000 }),
            (None, Some(_)) => self.1.unwrap_or(2000),
            (_, None) => 3000,
        };
        io.put(0, Listed(vec![since]));
    }
}

/// [`Since`], its inputs optional if `spared`.
fn since<const OPEN: bool>(is: &'static [(&'static str, &'static str)], spared: bool, gives: (Option<u32>, Option<u32>)) -> Component {
    let read = |input| Read::Input { input, how: if OPEN { Access::Calls } else { Access::AtAny } };
    let f = FnDecl {
        reads: vec![read(0), read(1)],
        writes: vec![Write::Output { port: 0, how: Out::Emit }],
        apis: vec![apis().0],
        ..FnDecl::new("since", Domain::Once)
    };
    let port = |name| if spared { counted::<OPEN>(name).optional() } else { counted::<OPEN>(name) };
    let known = || {
        let value = |v: [u32; 2]| if OPEN { given(A(Arc::new(move |k| v[k as usize]))) } else { given(v.to_vec()) };
        let answer = |name, now, before, out| Known {
            name,
            at: vec![],
            frames: vec![Frame { inputs: vec![value(now), value(before)], expect: vec![Some(Expect::stored(Listed(vec![out])))] }],
        };
        vec![answer("one seed", [4, 9], [4, 7], 2), answer("two seeds", [4, 9], [5, 7], 1000)]
    };
    Component {
        meta: is,
        known: mr_core::known_maker(if is == REFERENCE { known } else { mr_core::known::none }),
        ..component(vec![port("now"), port("before")], vec![listed("out")], f, move |_| Box::new(Since::<OPEN>(gives.0, gives.1)), "")
    }
}

/// The library with the reference [`Since`] and the technique `since` giving as `gives` says, its
/// type stating `before` to be the value of `now` of the run before.
fn since_library<const OPEN: bool>(spared: bool, gives: (Option<u32>, Option<u32>)) -> Library {
    fn edge<const OPEN: bool>() -> EdgeOf {
        if OPEN { EdgeOf::of::<A>() } else { EdgeOf::of::<Vec<u32>>() }
    }
    fn ty<const OPEN: bool, const SPARED: bool>() -> NodeType {
        let mut ty = planted_type::<Since<OPEN>>(vec![], vec![("out", EdgeOf::of::<Listed>())], &[MetaField::IS_COMPARED]);
        let input = |name| InputOf::new(name, edge::<OPEN>());
        ty.inputs = ["now", "before"].map(|n| if SPARED { input(n).needed_by_some() } else { input(n) }).to_vec();
        ty.before = vec![("before", "now")];
        ty
    }
    let mut lib = mr_parts::library();
    lib.types_mut().extend([
        ("planted_count", (|| planted_type::<Counting<OPEN>>(vec![], vec![("out", edge::<OPEN>())], &[MetaField::IS_SOURCE])) as fn() -> NodeType),
        ("planted_since", if spared { ty::<OPEN, true> } else { ty::<OPEN, false> }),
    ]);
    lib.components_mut().extend([
        ("counting", mr_core::component_of::<Counting<OPEN>>(counting::<OPEN>)),
        ("since_reference", mr_core::component_of::<Since<OPEN>>(move || since::<OPEN>(REFERENCE, spared, (None, None)))),
        ("since", mr_core::component_of::<Since<OPEN>>(move || since::<OPEN>(TECHNIQUE, spared, gives))),
    ]);
    lib
}

/// The equal values and all of them of the check of `since`, with what fed each way.
fn since_scored(lib: &Library) -> (usize, usize, Vec<Vec<String>>) {
    let scores = check(lib, "since", &Sampling { seeds: vec![1, 2], frames: 3, ways: Sampling::WAYS });
    assert!(!scores.is_empty(), "no score");
    scores.iter().fold((0, 0, vec![]), |(equal, total, mut fed), s| {
        let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
        assert!(ideal.total > 0, "{s}");
        fed.extend(ideal.fed.clone());
        (equal + ideal.equal, total + ideal.total, fed)
    })
}

/// A node always saying one run has passed from `before` to `now` is right in every run but the
/// first of each seed, where none has; one always saying they are of two seeds in none.
fn one_run_passes<const OPEN: bool>() {
    let (equal, total, _) = since_scored(&since_library::<OPEN>(false, (Some(1), None)));
    assert_eq!(equal * 3, total * 2, "one run passed, in two runs of three");
    let (equal, _, _) = since_scored(&since_library::<OPEN>(false, (Some(1000), None)));
    assert_eq!(equal, 0, "of two seeds");
}

/// An input that is another's value of the run before is fed what that one was fed one run
/// earlier, in the first run what it is fed then.
#[test]
fn a_stored_input_that_is_anothers_value_of_before_is_fed_it_a_run_later() {
    one_run_passes::<false>();
}

/// So is one of open functions, whose type states no empty value.
#[test]
fn an_open_input_that_is_anothers_value_of_before_is_fed_it_a_run_later() {
    one_run_passes::<true>();
}

/// Where the input it is the value of is left unconnected, it is fed as ever: a node wrong only
/// there is found in that way alone, of the three.
#[test]
fn a_value_of_before_is_fed_where_the_input_it_is_of_is_not_connected() {
    let (equal, total, fed) = since_scored(&since_library::<false>(true, (None, Some(5))));
    let ways = |input: &str| fed.iter().filter(|f| f.iter().any(|p| *p == format!("{input}: not connected"))).count();
    assert_eq!((fed.len(), ways("now"), ways("before")), (3, 1, 1), "{fed:?}");
    assert_eq!(equal * 3, total * 2);
}

/// Its inputs `now`, `before` and `beside` as three words, the last of them 1 more where `now` or
/// `beside` holds the case it is made with (0: right everywhere).
struct Beside(u32);

impl DynNode for Beside {
    fn call(&mut self, _: usize, io: &mut Io) {
        let [now, before] = [0, 1].map(|i| io.input::<Vec<u32>>(i)[0]);
        let beside = io.input::<Listed>(2).0[0];
        let wrong = self.0 > 0 && [now, beside].contains(&self.0);
        io.put(0, vec![now, before, beside + u32::from(wrong)]);
    }
}

fn beside(is: &'static [(&'static str, &'static str)], wrong_at: u32) -> Component {
    let read = |input| Read::Input { input, how: Access::AtAny };
    let f = FnDecl {
        reads: vec![read(0), read(1), read(2)],
        writes: vec![Write::Output { port: 0, how: Out::Emit }],
        apis: vec![apis().0],
        ..FnDecl::new("beside", Domain::Once)
    };
    let known = || {
        let answer = |name, now: u32, before: u32, beside: u32| Known {
            name,
            at: vec![],
            frames: vec![Frame {
                inputs: vec![given(vec![now]), given(vec![before]), given(Listed(vec![beside]))],
                expect: vec![Some(Expect::stored(vec![now, before, beside]))],
            }],
        };
        vec![answer("one", 1, 2, 3), answer("two", 6, 5, 4)]
    };
    let words = |name| list(name).generators(&["picked_words"]);
    Component {
        meta: is,
        known: mr_core::known_maker(if is == REFERENCE { known } else { mr_core::known::none }),
        ..component(vec![words("now"), words("before"), listed("beside").generators(&["picked_listed"])], vec![list("out")], f, move |_| Box::new(Beside(wrong_at)), "")
    }
}

/// As many cases as a check has places, numbered from `first`, each giving what `of` makes of its number.
fn numbered<V>(first: u32, of: fn(u32) -> V) -> picked::Cases<V> {
    (first..).take(picked::places()).map(|k| (&*String::leak(format!("case {k}")), of(k))).collect()
}

/// Every case of a list is met by a run that is scored where an input is another's value of the
/// run before: of the list of that other's type, of a third input's, and of the component's own,
/// each as long as a list may be. A node wrong at one case alone scores less, whichever it is.
#[test]
fn every_picked_case_is_scored_where_an_input_is_anothers_value_of_before() {
    let give = || FnDecl { apis: vec![apis().0], ..picked::give(Out::Emit) };
    let scored = |wrong_at: u32| {
        let mut lib = mr_parts::library();
        lib.types_mut().extend([
            ("planted_words", (|| planted_type::<Counting<false>>(vec![], vec![("out", EdgeOf::of::<Vec<u32>>())], &[MetaField::IS_SOURCE])) as fn() -> NodeType),
            ("planted_listed", || planted_type::<Duo>(vec![], vec![("out", EdgeOf::of::<Listed>())], &[MetaField::IS_SOURCE])),
            ("planted_beside", || {
                let words = |name| (name, EdgeOf::of::<Vec<u32>>());
                let inputs = vec![words("now"), words("before"), ("beside", EdgeOf::of::<Listed>())];
                NodeType { before: vec![("before", "now")], ..planted_type::<Beside>(inputs, vec![words("out")], &[MetaField::IS_COMPARED]) }
            }),
        ]);
        let words = |name| list(name).generators(&["picked_words"]);
        lib.components_mut().extend([
            ("picked_words", mr_core::component_of::<Counting<false>>(move || picked::component("Picked words.", words("out"), give(), vec![], |_| numbered(1, |k| vec![k])))),
            ("picked_listed", mr_core::component_of::<Duo>(move || picked::component("Picked lists.", listed("out"), give(), vec![], |_| numbered(101, |k| Listed(vec![k]))))),
            ("beside_reference", mr_core::component_of::<Beside>(|| beside(REFERENCE, 0))),
            ("beside", mr_core::component_of::<Beside>(move || {
                let mut c = beside(TECHNIQUE, wrong_at);
                c.cases.own = vec![picked::OwnCases::of("now", words("out"), give(), numbered(201, |k| vec![k]))];
                c
            })),
        ]);
        let scores = check(&lib, "beside", &Sampling::default());
        assert!(!scores.is_empty(), "no score");
        scores.iter().fold((0, 0), |(equal, total), s| {
            let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
            (equal + ideal.equal, total + ideal.total)
        })
    };
    let (equal, total) = scored(0);
    assert!(total > 0 && equal == total, "{equal} of {total}");
    let unmet = |first: u32| (first..).take(picked::places()).filter(|&k| scored(k).0 == total).collect::<Vec<u32>>();
    assert_eq!([1, 101, 201].map(unmet), [const { Vec::<u32>::new() }; 3], "cases no scored run meets, per list");
}
