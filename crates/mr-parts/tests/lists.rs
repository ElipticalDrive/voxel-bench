//! List inputs ([`mr_core::Port::list`](fn@mr_core::Port::list)), with planted components: an
//! input taking several edges, each a member with its own timing, whatever their number.
//!
//! `merge` hands on the items of its members, one member after the other in the order of their
//! numbers: a merge node is any node reading a list. A loop reading what two outputs gave it
//! loses nothing of either, equal to a loop by hand; a late member is empty in the first run; a
//! list with no member runs where it is optional and is refused where it is needed; a component
//! lacking the list, put in the place of one having it, leaves its edges unread. `summed` is a
//! node type with a reference, whose technique in text repeats its lines per member: compared
//! with two members and with none, wrong ones found each way.
use std::any::TypeId;

use mr_core::known::{Expect, Frame, Known, by_member, given};
use mr_core::structure::{Node, Structure};
use mr_core::{
    Access, BuiltStructure, Component, Domain, DynNode, EdgeOf, Extent, FnDecl, GridSize, InputOf, Io, KnobShape, Knobs, Library, MetaField, NodeType, Out,
    OutputOf, Port, Program, Read, Write,
};
use mr_parts::planted::{self, changing};
use mr_testing::{built, stored_words};

fn apis() -> (&'static str, &'static str) {
    planted::apis(&mr_parts::library())
}

fn words(name: &'static str) -> Port {
    planted::list(name, apis())
}

/// A function of a native API, once a run, reading `reads` at any index, writing its output 0.
fn once(reads: &[usize]) -> FnDecl {
    let reads = reads.iter().map(|&input| Read::Input { input, how: Access::AtAny }).collect();
    FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], apis: vec![apis().0], ..FnDecl::new("give", Domain::Once) }
}

fn component(inputs: Vec<Port>, functions: Vec<FnDecl>, new: fn(&Knobs) -> Box<dyn DynNode>) -> Component {
    Component { inputs, outputs: vec![words("out")], functions, ..Component::new("Planted, of lists.", mr_core::node_maker(new)) }
}

/// The items of every member of its list input 0, in order, after `own`.
struct Merge {
    members: std::ops::Range<usize>,
    own: Vec<u32>,
}

impl DynNode for Merge {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = self.members.clone().flat_map(|k| io.input::<Vec<u32>>(k).clone());
        io.put(0, self.own.iter().copied().chain(given).collect::<Vec<u32>>());
    }
}

/// Marks the node type of `merge` and what stands in its place.
struct Merged;

fn merge() -> Component {
    component(vec![words("in").asynchronous().list().optional()], vec![once(&[0])], |k| Box::new(Merge { members: k.list_in(0), own: vec![] }))
}

/// [`merge`] needing a member.
fn merge_some() -> Component {
    let c = merge();
    Component { inputs: vec![words("in").list()], ..c }
}

/// Of the type of [`merge`], with no list: its one item is 7.
fn merge_none() -> Component {
    component(vec![], vec![once(&[])], |_| Box::new(Merge { members: 0..0, own: vec![7] }))
}

/// The items 40, 27, 13; `none`: no items.
struct Items;

impl DynNode for Items {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, ITEMS.to_vec());
        io.put(1, Vec::<u32>::new());
    }
}

const ITEMS: [u32; 3] = [40, 27, 13];

fn items() -> Component {
    let mut f = once(&[]);
    f.writes.push(Write::Output { port: 1, how: Out::One });
    Component { outputs: vec![words("out"), words("none")], ..component(vec![], vec![f], |_| Box::new(Items)) }
}

/// The number of its run, from 1.
struct Ticks(u32);

impl DynNode for Ticks {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        io.put(0, vec![self.0]);
    }
}

fn ticks() -> Component {
    let mut f = once(&[]);
    f.reads = vec![Read::State];
    f.writes.push(Write::State);
    component(vec![], vec![f], |_| Box::new(Ticks(0)))
}

/// Items over `in`, starting as `first`: `out` v / 2 of each above 1 and `more` v / 3 of each
/// above 2, work that ends; `seen` each.
struct Halves;

fn halves_of(items: &[u32]) -> [Vec<u32>; 2] {
    [2, 3].map(|d| items.iter().filter(|v| **v >= d).map(|v| v / d).collect())
}

impl DynNode for Halves {
    fn call(&mut self, _: usize, io: &mut Io) {
        let items: Vec<u32> = io.input::<Vec<u32>>(0).clone();
        let [half, third] = halves_of(&items);
        io.put(0, half);
        io.put(1, third);
        io.put(2, items);
    }
}

fn halves() -> Component {
    let out = |port, how| Write::Output { port, how };
    let f = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![out(0, Out::Work), out(1, Out::Work), out(2, Out::Emit)],
        apis: vec![apis().0],
        ..FnDecl::new("halve", Domain::Items { input: 0 })
    };
    let outputs = vec![words("out"), words("more"), words("seen")];
    Component { outputs, ..component(vec![words("in").starts_as("first"), words("first").optional()], vec![f], |_| Box::new(Halves)) }
}

fn merged() -> NodeType {
    let list = EdgeOf::of::<Vec<u32>>();
    NodeType {
        doc: "Merges items.",
        is: Some(TypeId::of::<Merged>()),
        inputs: vec![InputOf::new("in", list).had_by_some().needed_by_some().list()],
        outputs: vec![OutputOf::new("out", list)],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}

fn library() -> Library {
    let mut lib = changing::library();
    lib.types_mut().extend([("merged", merged as mr_core::MakeNodeType), ("summed", summed_type)]);
    lib.components_mut().extend([
        ("merge", mr_core::component_of::<Merged>(merge)),
        ("merge_some", mr_core::component_of::<Merged>(merge_some)),
        ("merge_none", mr_core::component_of::<Merged>(merge_none)),
        ("items", mr_core::component_maker(items)),
        ("ticks", mr_core::component_maker(ticks)),
        ("halves", mr_core::component_maker(halves)),
        ("summed", mr_core::component_of::<Summed>(summed)),
        ("summed_text", mr_core::component_of::<Summed>(|| summed_text(0, SUMMED))),
        ("summed_first", mr_core::component_of::<Summed>(|| summed_text(1, SUMMED))),
        ("summed_empty", mr_core::component_of::<Summed>(|| summed_text(2, SUMMED))),
    ]);
    lib
}

fn named<'s>(s: &'s Structure, id: &str, component: &str) -> Node<'s> {
    s.node(component).named(id)
}

/// The structure `wire` makes around the node `m` of `component`, its `out` shown.
fn around(component: &str, wire: impl FnOnce(&Structure, Node)) -> BuiltStructure {
    built(|s| {
        let m = named(s, "m", component);
        wire(s, m);
        s.output(m.out("out")).named("out");
    })
}

/// What `out` holds in each of `runs` runs.
fn runs(g: &BuiltStructure, runs: usize) -> Vec<Vec<u32>> {
    let mut p = Program::compile(g, &library()).unwrap_or_else(|e| panic!("{g}{e:?}"));
    (0..runs).map(|_| stored_words(&mut p).remove("out").expect("shown")).collect()
}

fn refusals(g: &BuiltStructure) -> Vec<String> {
    Program::compile(g, &library()).err().expect("refused").iter().map(ToString::to_string).collect()
}

/// Members named by any numbers are read in the order of the numbers; `read_each` numbers on
/// after those there are; one output may be two members.
#[test]
fn a_list_is_read_in_the_order_of_its_members_numbers() {
    let g = around("merge", |s, m| {
        let (a, t) = (named(s, "a", "items"), named(s, "t", "ticks"));
        m.read("in.5", a.out("out"));
        m.read("in.2", t.out("out"));
        let made = m.read_each("in", [t.out("out"), a.out("none"), t.out("out")]);
        assert_eq!(made.len(), 3);
    });
    let into: Vec<&str> = g.edges.iter().map(|e| e.to.port.as_str()).collect();
    assert_eq!(into, ["in.5", "in.2", "in.6", "in.7", "in.8"]);
    assert_eq!(runs(&g, 2), [vec![1, 40, 27, 13, 1, 1], vec![2, 40, 27, 13, 2, 2]]);
}

/// Declared by `node_type!`, a list's method hands it a member more each time it is called,
/// marked as any value read is; the type says it is a list.
#[test]
fn a_lists_method_hands_it_a_member_more() {
    mod gathers {
        mr_core::node_type! {
            Gathers: "Gathers items.";
            takes { size: Vec<u32> }
            may_take { items: Vec<u32> }
            lists { items }
            gives { out: Vec<u32> }
            form: &[mr_core::MetaField::IS_COMPARED],
        }
    }
    struct Gather;
    impl mr_core::structure::Part for Gather {
        const NAME: &'static str = "gather";
        type Is<'s> = gathers::Gathers<'s>;
    }
    let lists = |t: NodeType| t.inputs.into_iter().filter(|i| i.list).map(|i| i.name).collect::<Vec<_>>();
    assert_eq!(lists(gathers::node_type()), ["items"]);
    let g = built(|s| {
        let (a, x) = (named(s, "a", "items"), s.add(Gather));
        x.size(a.out("none")).items(a.out("out")).items(a.out("out").late());
        s.output(x.out).named("out");
    });
    let into: Vec<(&str, bool)> = g.edges.iter().map(|e| (e.to.port.as_str(), e.late)).collect();
    assert_eq!(into, [("size", false), ("items.0", false), ("items.1", true)]);
}

/// Each member has its own timing: a late one is empty in the first run, then the run before's;
/// an asynchronous one is taken where the list declares it, and refused where it does not.
#[test]
fn each_member_has_its_own_timing() {
    let late = around("merge", |s, m| {
        let t = named(s, "t", "ticks");
        let made = m.read_each("in", [t.out("out"), t.out("out")]);
        made.into_iter().next().expect("two").late();
    });
    assert_eq!(runs(&late, 3), [vec![1], vec![1, 2], vec![2, 3]]);
    let apart = |component: &str| {
        around(component, |s, m| {
            m.read("in.0", named(s, "a", "items").out("out"));
            m.read("in.1", named(s, "t", "ticks").out("out")).asynchronous();
        })
    };
    for got in runs(&apart("merge"), 3) {
        assert!(got.starts_with(&ITEMS) && got.len() <= ITEMS.len() + 1, "{got:?}");
    }
    assert_eq!(refusals(&apart("merge_some")), ["t.out -> m.in.1: mismatched types: m.in.1 does not take an asynchronous edge"]);
}

/// A list with no member runs where its component does without it, and is refused as any input
/// not connected where it needs it.
#[test]
fn a_list_without_members_is_as_its_need_says() {
    let alone = |component: &str| around(component, |_, _| ());
    assert_eq!(runs(&alone("merge"), 1), [Vec::<u32>::new()]);
    assert_eq!(refusals(&alone("merge_some")), ["m: needs input `in`, which is not connected"]);
}

/// An edge into the list itself, two into one member and an iterated one into a member, which
/// starts as nothing, are each refused by name.
#[test]
fn an_edge_enters_a_list_as_one_member() {
    let bare = around("merge", |s, m| _ = m.read("in", named(s, "a", "items").out("out")));
    let why = "a.out -> m.in: `m.in` is a list input: an edge enters it as one of its members (`in.0`, `in.1`)";
    assert_eq!(refusals(&bare), [why]);
    let twice = around("merge", |s, m| {
        m.read("in.0", named(s, "a", "items").out("out"));
        m.read("in.0", named(s, "t", "ticks").out("out"));
    });
    let said = refusals(&twice);
    assert!(said.len() == 1 && said[0].starts_with("t.out -> m.in.0: `m.in.0` takes one edge and `a.out -> m.in.0` binds it already"), "{said:?}");
    let fed_back = around("merge", |s, m| {
        let h = named(s, "h", "halves");
        h.read("first", named(s, "a", "items").out("out"));
        h.read("in", m.out("out"));
        m.read("in.0", h.out("out")).iterated();
    });
    let said = refusals(&fed_back);
    assert!(said.iter().any(|w| w.contains("`m.in.0` is fed back by an iterated edge and its type states no input it starts as")), "{said:?}");
}

/// A component of the type lacking the list, in the place of one having it: its edges stand
/// unread, whatever their number, and the structure is not refused.
#[test]
fn a_component_without_the_list_leaves_its_edges_unread() {
    let of = |component: &str| {
        around(component, |s, m| {
            let a = named(s, "a", "items");
            m.read_each("in", [a.out("out"), a.out("none"), a.out("out")]);
        })
    };
    assert_eq!(runs(&of("merge"), 1)[0].len(), 2 * ITEMS.len());
    assert_eq!(runs(&of("merge_none"), 1), [[7]]);
    let edges = mr_core::meta::taken(&of("merge_none"), &library()).0.edges.len();
    assert_eq!(edges, 0, "each unread");
}

/// `q` reads in every round both what `p` gave in it and what itself gave in the round before
/// (kept by `h`, which starts with no items), merged; and what it gives besides feeds `p`. Nothing
/// is lost: `q` sees what a loop by hand does.
#[test]
fn a_loop_reading_a_merge_loses_nothing_of_either() {
    let g = built(|s| {
        let (a, p, q) = (named(s, "a", "items"), named(s, "p", "halves"), named(s, "q", "halves"));
        let (h, m) = (named(s, "h", "held"), named(s, "m", "merge"));
        p.read("first", a.out("out"));
        p.read("in", q.out("more")).iterated();
        h.read("first", a.out("none"));
        h.read("in", q.out("out")).iterated();
        m.read_each("in", [p.out("out"), h.out("out")]);
        q.read("in", m.out("out"));
        s.output(q.out("seen")).named("out");
    });
    let (mut p, mut held, mut seen): (_, _, Vec<u32>) = (ITEMS.to_vec(), vec![], vec![]);
    let mut rounds = 0;
    while !(p.is_empty() && held.is_empty()) {
        let q = [std::mem::take(&mut halves_of(&p)[0]), held].concat();
        seen.extend(&q);
        [held, p] = halves_of(&q);
        rounds += 1;
    }
    assert!(rounds > 3, "several rounds: {rounds}");
    // An item handed on by one alone would leave the other's out.
    let mut lib = library();
    lib.components_mut().push(("held", mr_core::component_maker(held_back)));
    let mut program = Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    for _ in 0..2 {
        assert_eq!(stored_words(&mut program)["out"], seen);
    }
}

/// What it runs over, handed on: `in`, starting as `first`.
fn held_back() -> Component {
    struct Held;
    impl DynNode for Held {
        fn call(&mut self, _: usize, io: &mut Io) {
            let items = io.input::<Vec<u32>>(0).clone();
            io.put(0, items);
        }
    }
    let mut f = once(&[0]);
    f.domain = Domain::Items { input: 0 };
    f.reads = vec![Read::Input { input: 0, how: Access::AtOwn }];
    component(vec![words("in").starts_as("first"), words("first").optional()], vec![f], |_| Box::new(Held))
}

/// A list is refused where a function would run over it, or as what an input starts as.
#[test]
fn a_list_declared_as_one_value_is_refused() {
    let said = |c: Component| {
        let mut lib = library();
        lib.components_mut().push(("wrong", mr_core::component_maker(move || c.clone())));
        let g = around("wrong", |s, m| _ = m.read("in.0", named(s, "a", "items").out("out")));
        Program::compile(&g, &lib).err().expect("refused").iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
    };
    let over = |domain| {
        let mut c = merge();
        c.functions[0].domain = domain;
        said(c)
    };
    for domain in [Domain::Items { input: 0 }, Domain::Grid(Extent { input: 0, shape: &planted::FLAT })] {
        let why = over(domain);
        assert!(why.contains("`give` runs over its input `in`, a list, which has several values and no one size"), "{why}");
    }
    // Nor is a grid it writes, not running over it, sized by one.
    let size = Extent { input: 0, shape: &planted::FLAT };
    for how in [Out::Whole(size), Out::Scatter(mr_core::Combine::Unique, size)] {
        let mut c = merge();
        c.functions[0].writes = vec![Write::Output { port: 0, how }];
        let why = said(c);
        assert!(why.contains("`give` states the size of a grid from its input `in`, a list, which has several values and no one size"), "{how:?}: {why}");
    }
    let mut c = merge();
    c.inputs.push(words("more").starts_as("in").optional());
    let why = said(c);
    assert!(why.contains("its input `more` starts as `in`, a list"), "{why}");
    // One whose type says otherwise of it.
    let mut lib = library();
    fn plain() -> Component {
        Component { inputs: vec![words("in").optional()], meta: &[("is", "technique")], ..merge() }
    }
    lib.components_mut().push(("plain", mr_core::component_of::<Merged>(plain)));
    let why = mr_core::meta::refused(&lib).join("\n");
    assert!(why.contains("component `plain` of node type `merged`: its input `in` is no list, which its type says it is"), "{why}");
}

/// Marks the node type of `summed`.
struct Summed;

fn summed_type() -> NodeType {
    let readings = EdgeOf::of::<Vec<changing::Reading>>();
    NodeType {
        doc: "Sums readings.",
        is: Some(TypeId::of::<Summed>()),
        inputs: vec![InputOf::new("in", readings).needed_by_some().list()],
        outputs: vec![OutputOf::new("out", readings)],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}

/// Per index the sum of its members' readings there, member k's k + 1 times; `wrong` 1 leaves
/// out the last of several members, 2 gives ones where there is none.
struct Sum {
    members: std::ops::Range<usize>,
    wrong: u32,
}

impl DynNode for Sum {
    fn call(&mut self, _: usize, io: &mut Io) {
        let count = self.members.len() - usize::from(self.wrong == 1 && self.members.len() > 1);
        let mut sums = vec![u32::from(self.wrong == 2 && count == 0); changing::MANY];
        for k in 0..count {
            let given = io.input::<Vec<changing::Reading>>(self.members.start + k);
            sums.iter_mut().zip(given).for_each(|(s, r)| *s += (k as u32 + 1) * r.0);
        }
        io.put(0, sums.into_iter().map(changing::Reading).collect::<Vec<_>>());
    }
}

/// The reference.
fn summed() -> Component {
    let port = |name| Port { name, ..changing::source().outputs[0].clone() };
    let known = || {
        let all = |r: u32| given(vec![changing::Reading(r); changing::MANY]);
        let expect = |r: u32| vec![Some(Expect::stored(vec![changing::Reading(r); changing::MANY]))];
        let frames = vec![
            Frame { inputs: vec![by_member(vec![("0", all(5)), ("1", all(7))])], expect: expect(19) },
            Frame { inputs: vec![by_member(vec![("0", all(1)), ("1", all(3))])], expect: expect(7) },
        ];
        let alone = vec![Frame { inputs: vec![None], expect: expect(0) }];
        vec![Known { name: "two members", at: vec![], frames }, Known { name: "no member", at: vec![], frames: alone }]
    };
    Component {
        inputs: vec![port("in").list().optional()],
        outputs: vec![port("out")],
        functions: vec![once(&[0])],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known),
        ..Component::new("Planted: its members' readings summed.", mr_core::node_maker(|k| Box::new(Sum { members: k.list_in(0), wrong: 0 })))
    }
}

/// A row of [`changing::MANY`].
static ROW: KnobShape = KnobShape::new(|_| [changing::MANY as u32, 1]);

/// The same in text, over a row, its members read at the call's own index.
fn summed_text(wrong: u32, code: &'static str) -> Component {
    let f = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("sum", Domain::Grid(GridSize::Knobs(&ROW)))
    };
    Component {
        functions: vec![f],
        code: vec![(apis().1, code)],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        new: mr_core::node_maker(move |k| Box::new(Sum { members: k.list_in(0), wrong })),
        ..summed()
    }
}

const SUMMED: &str = "
fn $self.sum(px: vec2<u32>, extent: vec2<u32>,
$each in
    v#: u32,
$end
) -> u32 {
    var sum = 0u;
$each in
    sum += (#u + 1u) * v#;
$end
    return sum;
}
";

/// A type with a list is compared with its reference with two members, each fed by a value of its
/// own, and with none: the technique in text exact, one leaving the second member out and one
/// wrong without members each found.
#[test]
fn a_list_is_checked_with_members_and_without() {
    let _keep = mr_core::Keep::new();
    let lib = library();
    let refused = mr_core::meta::refused(&lib);
    assert!(!refused.iter().any(|w| w.contains("summed")), "{refused:?}");
    let sampling = mr_core::check::Sampling { seeds: vec![1], frames: 2, ways: 8 };
    let equal = |name: &str| -> Vec<(String, bool)> {
        let scores = mr_core::check::check(&lib, name, &sampling).into_iter().filter(|s| !s.outcome.as_ref().is_err_and(|e| e.unreachable));
        scores.map(|s| (s.placement.clone(), s.outcome.as_ref().map(|i| i.total > 0 && i.equal == i.total).unwrap_or_else(|e| panic!("{s}: {e:?}")))).collect()
    };
    let exact = equal("summed_text");
    assert!(!exact.is_empty() && exact.iter().all(|s| s.1), "{exact:?}");
    let native = |name: &str| equal(name).into_iter().filter(|s| s.0.contains(apis().0)).any(|s| !s.1);
    assert!(native("summed_first"), "the second member left out is found");
    assert!(native("summed_empty"), "ones without members are found");
}

/// Structures sampled over a library with lists compile or are refused by reason, members bound
/// among them.
#[test]
fn lists_are_sampled_by_their_members() {
    let lib = library();
    let mut bound = [0; 2];
    for seed in 0..60 {
        let g = mr_core::sample::sample_from(&lib, "merge", seed).expect("listed");
        for e in g.edges.iter().filter(|e| e.to.node == "n0") {
            let (list, k) = mr_core::lists::member(&e.to.port).unwrap_or_else(|| panic!("{}", e.to));
            assert_eq!(list, "in");
            bound[k] += 1;
        }
    }
    assert!(bound.iter().all(|n| *n > 0), "{bound:?}");
}
