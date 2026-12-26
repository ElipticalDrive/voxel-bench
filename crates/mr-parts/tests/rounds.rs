//! Rounds of iterated edges, with planted components (scalar objects and wgsl code), on the CPU
//! and, where a GPU opens, in wgsl, equal.
//!
//! Each kind of write read after the rounds joins as stated: emitted items one after the
//! other, a unique scatter each index from the round that wrote it, one value at its own index
//! and state the last round's (`tree`: items are ids of a binary tree, each emitting its two
//! children while they fit the grid). A nearest-wins scatter read after the rounds keeps the
//! nearest over all rounds, through the keys its writer hands (`spot`, planted with scalar
//! code: unfused, built by the scalar API, and in wgsl, each equal to a loop by hand); a node
//! that does not hand them when asked fails the frame saying so. Its writer split, across the
//! CPU and the GPU or over a work group, in every round or outside any, the grid is the same.
//!
//! A scatter combined as its element's type states (`sum`: planted types summing as `u32` and
//! as `f32`), alone and read after the rounds, unfused and built by the scalar API, equals a
//! plain loop; a type stating a combine the scalar API's extension lacks is refused, naming the
//! type and the API. In wgsl, the rounds joined on the device, it equals the CPU's within the
//! rounding of sums in any order; an ordered combine is refused there by name. Split across
//! the CPU and the GPU, each share scattering into the whole grid, the shares' grids join by the
//! same combine into the grid of one unit. Elements of several words whose combine is word by
//! word (`mix`: colours and pairs of whole numbers) sum in wgsl as on the CPU, one not stated
//! so is refused.
//!
//! Cycles sharing functions run as one block until none of their iterated edges carries
//! items (`step`: an item v emits v / 2 and v / 3, so every cycle shrinks to nothing): two
//! iterated edges closing the same function, one cycle inside another, two cycles partly
//! overlapping; each equal to a hand-rolled loop of the rule. An iterated edge carrying one
//! value per item is a type mismatch.
//!
//! Open functions read after the rounds run over their node's state as the last round left it
//! (`tally`: counts its calls over the rounds; its open count equals its stored total).
use mr_testing::unopened;
use std::collections::HashMap;

use mr_core::{
    Access, Combine, Component, Domain, DynNode, EdgeOf, Extent, FnDecl, GridSize, BuiltStructure, InputOf, Io, MetaField, NodeType, Options, Out, OutputOf,
    Port, Program, Read, Write,
};
use mr_parts::planted;
use mr_core::structure::{Gate, Node, Structure};
use mr_testing::built;

/// The grid `tree` scatters into: one row of `N`.
const N: u32 = 64;
/// The items `seed` gives.
const SEEDS: [u32; 3] = [40, 27, 13];

fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

/// A list of words: one `u32` per element.
fn list(name: &'static str) -> Port {
    planted::list(name, apis())
}

/// A list the rounds feed, which starts as the input `start`.
fn fed(name: &'static str, start: &'static str) -> Port {
    list(name).starts_as(start)
}

fn component(inputs: Vec<Port>, outputs: Vec<Port>, functions: Vec<FnDecl>, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, wgsl: &'static str) -> Component {
    Component {
        inputs,
        outputs,
        functions,
        code: if wgsl.is_empty() { vec![] } else { vec![(apis().1, wgsl)] },
        ..Component::new("A planted round.", mr_core::node_maker(new))
    }
}

fn decl(name: &'static str, domain: Domain, reads: Vec<Read>, writes: Vec<Write>) -> FnDecl {
    FnDecl { reads, writes, apis: vec![apis().0, apis().1], ..FnDecl::new(name, domain) }
}

const fn at(input: usize, how: Access) -> Read {
    Read::Input { input, how }
}

const fn out(port: usize, how: Out) -> Write {
    Write::Output { port, how }
}

const fn flat(input: usize) -> GridSize {
    Extent { input, shape: &planted::FLAT }
}

/// The seed items, the tree's root, the grid's size and the seed items again.
struct Seed;

impl DynNode for Seed {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, SEEDS.to_vec());
        io.put(1, vec![2u32]);
        io.put(2, vec![N, 1]);
        io.put(3, SEEDS.to_vec());
    }
}

fn seed() -> Component {
    let mut f = decl("seed", Domain::Once, vec![], vec![out(0, Out::One), out(1, Out::One), out(2, Out::One), out(3, Out::One)]);
    f.apis = vec![apis().0];
    component(vec![], vec![list("out"), list("root"), list("size"), list("more")], vec![f], |_| Box::new(Seed), "")
}

/// Items over `in` (tree ids): `next` its children 2v, 2v + 1 while 2v + 1 < the grid's
/// width, `seen` v, `mark[v]` = 7v + 1 (unique), `last` 2v + 1 per item, and calls counted in
/// the state; once: `total` the count.
struct Tree {
    calls: u32,
    nearest: bool,
}

/// What `tree` writes for item `v` in a grid `n` wide: children, mark, last.
fn tree_of(v: u32, n: u32) -> (Vec<u32>, u32, u32) {
    let kids = if 2 * v + 1 < n { vec![2 * v, 2 * v + 1] } else { vec![] };
    (kids, 7 * v + 1, 2 * v + 1)
}

impl DynNode for Tree {
    fn call(&mut self, function: usize, io: &mut Io) {
        if function == 1 {
            io.put(4, vec![self.calls]);
            return;
        }
        let items: &Vec<u32> = io.input(0);
        let n = io.extent[0];
        let (mut next, mut seen, mut mark, mut last) = (vec![], vec![], vec![0; n as usize], vec![]);
        let mut near = vec![0; n as usize];
        for &v in items {
            let (kids, m, l) = tree_of(v, n);
            next.extend(kids);
            seen.push(v);
            mark[v as usize] = m;
            last.push(l);
            near[(v % 8) as usize] = v;
            self.calls += 1;
        }
        io.put(0, next);
        io.put(1, seen);
        io.put(2, mark);
        io.put(3, last);
        if self.nearest {
            io.put(5, near);
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.calls]]
    }
}

const TREE: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.state: array<atomic<u32>>;
fn $self.grow(i: u32, count: u32, area: vec2<u32>, v: u32) -> u32 {
    if (2u * v + 1u < area.x) {
        $emit.next(2u * v);
        $emit.next(2u * v + 1u);
    }
    $emit.seen(v);
    $scatter.mark(v, 0.0, 7u * v + 1u);
    atomicAdd(&$self.state[0], 1u);
    return 2u * v + 1u;
}
fn $self.total() -> u32 {
    return atomicLoad(&$self.state[0]);
}
";

fn tree_decls(nearest: bool) -> (Vec<Port>, Vec<FnDecl>) {
    let mut writes = vec![
        out(3, Out::One),
        out(0, Out::Work),
        out(1, Out::Emit),
        out(2, Out::Scatter(Combine::Unique, flat(1))),
        Write::State,
    ];
    let mut outputs = vec![list("next"), list("seen"), planted::divided::<planted::EveryNth>(list("mark")), list("last"), list("total")];
    if nearest {
        writes.push(out(5, Out::Scatter(Combine::Nearest, flat(1))));
        outputs.push(list("near"));
    }
    let grow = decl("grow", Domain::Items { input: 0 }, vec![at(0, Access::AtOwn), Read::State], writes);
    let total = decl("total", Domain::Once, vec![Read::State], vec![out(4, Out::One)]);
    (outputs, vec![grow, total])
}

fn tree() -> Component {
    let (outputs, functions) = tree_decls(false);
    component(vec![fed("in", "first"), list("size"), list("first").optional()], outputs, functions, |_| Box::new(Tree { calls: 0, nearest: false }), TREE)
}

/// `tree` with a nearest-wins scatter `near` (v at v % 8, distance v), on the CPU only.
fn tree_near() -> Component {
    let (outputs, mut functions) = tree_decls(true);
    for f in &mut functions {
        f.apis = vec![apis().0];
    }
    component(vec![fed("in", "first"), list("size"), list("first").optional()], outputs, functions, |_| Box::new(Tree { calls: 0, nearest: true }), "")
}

/// Items over `in`, `more` (optional) read at any index (its count m): `a` v / 2 for v >= 2,
/// `b` v / 3 for v >= 3, `seen` 100v + m, `last` v + m per item.
struct Step;

/// What `step` writes for item `v` beside `m` more: a, b, seen, last.
fn step_of(v: u32, m: u32) -> (Option<u32>, Option<u32>, u32, u32) {
    ((v >= 2).then_some(v / 2), (v >= 3).then_some(v / 3), 100 * v + m, v + m)
}

impl DynNode for Step {
    fn call(&mut self, _: usize, io: &mut Io) {
        let items: &Vec<u32> = io.input(0);
        let m = io.input_if::<Vec<u32>>(1).map_or(0, |b| b.len() as u32);
        let (mut a, mut b, mut seen, mut last) = (vec![], vec![], vec![], vec![]);
        for &v in items {
            let (x, y, s, l) = step_of(v, m);
            a.extend(x);
            b.extend(y);
            seen.push(s);
            last.push(l);
        }
        io.put(0, a);
        io.put(1, b);
        io.put(2, seen);
        io.put(3, last);
    }
}

const STEP: &str = "
fn $self.step(i: u32, count: u32, area: vec2<u32>, v: u32) -> u32 {
    let m = $count.more;
    if (v >= 2u) { $emit.a(v / 2u); }
    if (v >= 3u) { $emit.b(v / 3u); }
    $emit.seen(100u * v + m);
    return v + m;
}
";

fn step() -> Component {
    let f = decl(
        "step",
        Domain::Items { input: 0 },
        vec![at(0, Access::AtOwn), at(1, Access::AtAny)],
        vec![out(3, Out::One), out(0, Out::Work), out(1, Out::Work), out(2, Out::Emit)],
    );
    component(
        vec![fed("in", "first"), fed("more", "more_first").optional(), list("first").optional(), list("more_first").optional()],
        vec![list("a"), list("b"), list("seen"), list("last")],
        vec![f],
        |_| Box::new(Step),
        STEP,
    )
}

/// The node type of `step` and `step_once`, for the test swapping them: `in` and what starts it
/// are in some of its components.
struct Steps;

fn steps() -> NodeType {
    let words = EdgeOf::of::<Vec<u32>>();
    let some = |name| InputOf::new(name, words).had_by_some().needed_by_some();
    NodeType {
        doc: "Steps items.",
        is: Some(std::any::TypeId::of::<Steps>()),
        inputs: ["in", "more", "first", "more_first"].map(some).into(),
        outputs: ["a", "b", "seen", "last"].map(|name| OutputOf::new(name, words)).into(),
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}

/// `step` of one round: it runs over `first` and has no input fed back.
fn step_once() -> Component {
    Component { inputs: vec![list("first"), list("more").optional()], ..step() }
}

/// `step` with one emitted output of no stored form (the same type, so it binds alike):
/// its `a` (`BARE` 0) or its `seen` (2). Scalar only: a value with no stored form is native.
fn step_bare<const BARE: usize>() -> Component {
    let mut c = step();
    c.outputs[BARE] = Port::of::<Vec<u32>>(c.outputs[BARE].name);
    c.functions[0].apis = vec![apis().0];
    c.code = vec![];
    c
}

fn lift() -> Component {
    let f = decl("lift", Domain::Grid(flat(1)), vec![at(0, Access::AtOwn)], vec![out(0, Out::One)]);
    let v = planted::divided::<planted::EveryNth>(list("v"));
    let mut c = component(vec![list("m"), list("size")], vec![v], vec![f], |_| Box::new(planted::Lift), LIFT);
    c.code.push((apis().0, planted::LIFT));
    c
}

const LIFT: &str = "
fn $self.lift(px: vec2<u32>, extent: vec2<u32>, m: u32) -> u32 {
    return m;
}
";

fn spot() -> Component {
    let f = decl(
        "spot",
        Domain::Grid(flat(1)),
        vec![at(0, Access::AtOwn)],
        vec![out(0, Out::Scatter(Combine::Nearest, flat(1)))],
    );
    let mut c = component(vec![list("v"), list("size")], vec![list("near")], vec![f], |_| Box::new(planted::Spot), SPOT);
    c.code.push((apis().0, planted::SPOT));
    c
}

/// As [`planted::spot`].
const SPOT: &str = "
fn $self.spot(px: vec2<u32>, extent: vec2<u32>, v: u32) {
    if (v != 0u) {
        $scatter.near(v % 8u, f32((v * 37u) % 61u) + f32(v) / 1024.0, v);
    }
}
";

/// Over the planted grid: `v` = (5 i + 2) % 53, its scalar code [`planted::ramp_grid`].
fn ramp() -> Component {
    let f = decl("ramp_grid", Domain::Grid(flat(0)), vec![], vec![out(0, Out::One)]);
    let mut c = component(vec![list("size")], vec![planted::divided::<planted::EveryNth>(list("v"))], vec![f], |_| Box::new(planted::RampGrid), RAMP);
    c.code.push((apis().0, planted::RAMP_GRID));
    c
}

const RAMP: &str = "
fn $self.ramp_grid(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return ((px.y * extent.x + px.x) * 5u + 2u) % 53u;
}
";

/// As [`planted::sum`]: each v summed into `count` and `weight` as their types state.
fn sum() -> Component {
    let stated = |port| out(port, Out::Scatter(Combine::Stated, flat(1)));
    let f = decl("sum", Domain::Grid(flat(1)), vec![at(0, Access::AtOwn)], vec![stated(0), stated(1)]);
    let outputs = vec![planted::elements::<planted::Count>("count", apis(), "u32"), planted::elements::<planted::Weight>("weight", apis(), "f32")];
    let mut c = component(vec![list("v"), list("size")], outputs, vec![f], |_| Box::new(planted::Sum), SUM);
    c.code.push((apis().0, planted::SUM));
    c
}

/// As [`planted::sum`].
const SUM: &str = "
fn $self.sum(px: vec2<u32>, extent: vec2<u32>, v: u32) {
    $scatter.count(v % 8u, 0.0, v);
    $scatter.weight(v % 8u, 0.0, f32(v) / 4.0);
}
";

/// As [`planted::mix`]: as `sum`, and colours and pairs of whole numbers summed too.
fn mix() -> Component {
    let stated = |port| out(port, Out::Scatter(Combine::Stated, flat(1)));
    let f = decl("mix", Domain::Grid(flat(1)), vec![at(0, Access::AtOwn)], vec![stated(0), stated(1), stated(2)]);
    let outputs = vec![
        planted::elements::<planted::Count>("count", apis(), "u32"),
        planted::elements::<planted::Tint>("tint", apis(), "Vec3"),
        planted::elements::<planted::Pair>("pair", apis(), "vec2<u32>"),
    ];
    let mut c = component(vec![list("v"), list("size")], outputs, vec![f], |_| Box::new(planted::Mix), MIX);
    c.code.push((apis().0, planted::MIX));
    c
}

/// As [`planted::mix`].
const MIX: &str = "
fn $self.mix(px: vec2<u32>, extent: vec2<u32>, v: u32) {
    let f = f32(v);
    $scatter.count(v % 8u, 0.0, v);
    $scatter.tint(v % 8u, 0.0, Vec3(f * 0.1, f * 0.7, f * 1.3));
    $scatter.pair(v % 8u, 0.0, vec2<u32>(v, v * v));
}
";

/// `mix` whose `pair` is of a type stating its sum as of the whole element.
fn lumped() -> Component {
    let mut c = mix();
    c.outputs[2] = planted::elements::<planted::Lump>("pair", apis(), "vec2<u32>");
    c
}

/// The size of the frame `square` gives.
const SQUARE: [u32; 2] = [8, 8];

/// Once: `size` [`SQUARE`].
struct Square;

impl DynNode for Square {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, SQUARE.to_vec());
    }
}

fn square() -> Component {
    let mut f = decl("square", Domain::Once, vec![], vec![out(0, Out::One)]);
    f.apis = vec![apis().0];
    component(vec![], vec![list("size")], vec![f], |_| Box::new(Square), "")
}

/// `c` over the frame its input `input` sizes, row by row, where it was over the flat grid.
fn over_frame(mut c: Component, input: usize) -> Component {
    c.functions[0].domain = Domain::Grid(Extent { input, shape: &planted::FRAME });
    c
}

/// `sum` whose `count` is of a type stating a combine no API's extension holds.
fn stray() -> Component {
    let mut c = sum();
    c.outputs[0] = planted::elements::<planted::Stray>("count", apis(), "u32");
    c
}

/// `sum` whose `count` is of a type stating its combine ordered.
fn ordered_sum() -> Component {
    let mut c = sum();
    c.outputs[0] = planted::elements::<planted::Ordered>("count", apis(), "u32");
    c
}

/// `pass` reading `sum`'s counts as its grid.
fn pass_counts() -> Component {
    let mut c = pass();
    c.inputs[1] = planted::elements::<planted::Count>("grid", apis(), "u32");
    c
}

/// Items over `in`, `grid` read at any index (only so that it is read first): `out` each item.
struct Pass;

impl DynNode for Pass {
    fn call(&mut self, _: usize, io: &mut Io) {
        let items: &Vec<u32> = io.input(0);
        io.put(0, items.clone());
    }
}

const PASS: &str = "
fn $self.pass(i: u32, count: u32, area: vec2<u32>, v: u32) {
    if ($count.grid == 0xffffffffu) { return; }
    $emit.out(v);
}
";

/// A filter stating its items as work that ends when fed back: it is fed back only in cycles
/// whose work `tree` ends.
fn pass() -> Component {
    let f = decl("pass", Domain::Items { input: 0 }, vec![at(0, Access::AtOwn), at(1, Access::AtAny)], vec![out(0, Out::Work)]);
    component(vec![list("in"), list("grid")], vec![list("out")], vec![f], |_| Box::new(Pass), PASS)
}

/// `pass` stating plainly emitted items: a filter whose output type equals its input's.
fn filter() -> Component {
    let mut c = pass();
    c.functions[0].writes = vec![out(0, Out::Emit)];
    c.inputs[0].starts_as = Some("first");
    c.inputs.push(list("first").optional());
    c
}

/// Open functions of `tally`: its count of calls.
type Counted = std::sync::Arc<dyn Fn(u32) -> u32 + Send + Sync>;

/// Items over `in` (tree ids): `next` their children as `tree`'s in a grid `N` wide, calls
/// counted in the state; once: `total` the count; open: `count` the count (plus its argument).
struct Tally(u32);

impl DynNode for Tally {
    fn call(&mut self, function: usize, io: &mut Io) {
        match function {
            0 => {
                let items: &Vec<u32> = io.input(0);
                let next: Vec<u32> = items.iter().flat_map(|&v| tree_of(v, N).0).collect();
                self.0 += items.len() as u32;
                io.put(0, next);
            }
            1 => io.put(1, vec![self.0]),
            _ => {
                let calls = self.0;
                io.put::<Counted>(2, std::sync::Arc::new(move |x| calls + x));
            }
        }
    }
}

fn tally() -> Component {
    let mut grow = decl("grow", Domain::Items { input: 0 }, vec![at(0, Access::AtOwn), Read::State], vec![out(0, Out::Work), Write::State]);
    let mut total = decl("total", Domain::Once, vec![Read::State], vec![out(1, Out::One)]);
    let mut count = decl("count", Domain::Open, vec![Read::State], vec![out(2, Out::Callable)]);
    for f in [&mut grow, &mut total, &mut count] {
        f.apis = vec![apis().0];
    }
    component(vec![fed("in", "first"), list("first").optional()], vec![list("next"), list("total"), Port::of::<Counted>("count")], vec![grow, total, count], |_| Box::new(Tally(0)), "")
}

/// Hands on what the open functions it takes give for 0.
struct Ask;

impl DynNode for Ask {
    fn call(&mut self, _: usize, io: &mut Io) {
        let f = io.input::<Counted>(0).clone();
        io.put(0, vec![f(0)]);
    }
}

fn ask() -> Component {
    let mut f = decl("ask", Domain::Once, vec![at(0, Access::Calls)], vec![out(0, Out::One)]);
    f.apis = vec![apis().0];
    component(vec![Port::of::<Counted>("f")], vec![list("out")], vec![f], |_| Box::new(Ask), "")
}

fn library() -> mr_core::Library {
    let mut lib = mr_parts::library();
    lib.components_mut().extend([("seed", mr_core::component_maker(seed)), ("tree", mr_core::component_maker(tree)), ("tree_near", mr_core::component_maker(tree_near)), ("step", mr_core::component_maker(step)), ("lift", mr_core::component_maker(lift)), ("spot", mr_core::component_maker(spot)), ("pass", mr_core::component_maker(pass)), ("filter", mr_core::component_maker(filter)), ("tally", mr_core::component_maker(tally)), ("ask", mr_core::component_maker(ask)), ("step_bare_a", mr_core::component_maker(step_bare::<0>)), ("step_bare_seen", mr_core::component_maker(step_bare::<2>))]);
    lib.components_mut().extend([("ramp", mr_core::component_maker(ramp)), ("sum", mr_core::component_maker(sum)), ("stray", mr_core::component_maker(stray)), ("ordered_sum", mr_core::component_maker(ordered_sum)), ("mix", mr_core::component_maker(mix)), ("lumped", mr_core::component_maker(lumped)), ("square", mr_core::component_maker(square)), ("ramp_frame", mr_core::component_maker(|| over_frame(ramp(), 0))), ("sum_frame", mr_core::component_maker(|| over_frame(sum(), 1))), ("spot_frame", mr_core::component_maker(|| over_frame(spot(), 1))), ("pass_counts", mr_core::component_maker(pass_counts))]);
    lib
}

/// `g` with the planted nodes (all but the seed) in unit `gpu` if `gpu`.
fn structure(g: &BuiltStructure, gpu: bool) -> BuiltStructure {
    let mut g = g.clone();
    if gpu {
        mr_testing::on_gpu(&mut g, |n| n.component != "seed");
    }
    g
}

/// The node `id` of `component`.
fn named<'s>(s: &'s Structure, id: &str, component: &str) -> Node<'s> {
    s.node(component).named(id)
}

/// The output `port` of `node` shown under `name`.
fn shows<'s>(s: &'s Structure, name: &str, node: Node<'s>, port: &str) {
    s.output(node.out(port)).named(name);
}

/// The seed `s` and the tree `t` of `component` fed its root and size, its `next` fed back.
fn seeded_tree<'s>(s: &'s Structure, component: &str) -> (Node<'s>, Node<'s>) {
    let (seed, t) = (named(s, "s", "seed"), named(s, "t", component));
    t.read("first", seed.out("root"));
    t.read("size", seed.out("size"));
    t.read("in", t.out("next")).iterated();
    (seed, t)
}

/// [`seeded_tree`], what it gives after the rounds shown.
fn shown_tree(component: &str) -> BuiltStructure {
    built(|s| {
        let (_, t) = seeded_tree(s, component);
        for port in ["seen", "mark", "last", "total"] {
            shows(s, port, t, port);
        }
    })
}

/// Every output of each of `frames` frames, every list sorted (emitted items land in any order
/// on the GPU), on the CPU and, where a GPU opens, in wgsl: the CPU's, after asserting the
/// GPU's equal.
fn run(g: &BuiltStructure, frames: usize) -> Vec<HashMap<String, Vec<u32>>> {
    run_with(g, frames, Options::default())
}

/// As [`run`], compiled with `options`.
fn run_with(g: &BuiltStructure, frames: usize, options: Options) -> Vec<HashMap<String, Vec<u32>>> {
    let lib = library();
    let all = |p: &mut Program| -> Vec<HashMap<String, Vec<u32>>> {
        (0..frames)
            .map(|_| {
                let got = p.next_stored().unwrap_or_else(|f| panic!("{f}"));
                got.into_iter()
                    .map(|(n, w, _)| {
                        let mut w = w.to_vec();
                        if !["mark", "near"].contains(&n.as_str()) {
                            w.sort();
                        }
                        (n, w)
                    })
                    .collect()
            })
            .collect()
    };
    let cpu = all(&mut Program::compile_with(&structure(g, false), &lib, options).unwrap_or_else(|e| panic!("{e:?}")));
    match Program::compile_with(&structure(g, true), &lib, options) {
        Err(e) if unopened(&e) => eprintln!("no GPU: wgsl skipped"),
        made => {
            let gpu = all(&mut made.unwrap_or_else(|e| panic!("{e:?}")));
            assert_eq!(cpu, gpu, "wgsl differs from the CPU");
        }
    }
    cpu
}

fn sorted(mut v: Vec<u32>) -> Vec<u32> {
    v.sort();
    v
}

#[test]
fn each_write_read_after_the_rounds_joins_by_its_combine() {
    // By hand: rounds of the tree's levels from its root until one emits no children.
    let (mut items, mut seen, mut mark, mut last, mut calls) = (vec![2u32], vec![], vec![0u32; N as usize], vec![], 0);
    loop {
        let mut next = vec![];
        last.clear();
        for &v in &items {
            let (kids, m, l) = tree_of(v, N);
            next.extend(kids);
            seen.push(v);
            mark[v as usize] = m;
            last.push(l);
            calls += 1;
        }
        if next.is_empty() {
            break;
        }
        items = next;
    }
    assert!(last.len() > 1 && seen.len() > last.len() + 2, "several rounds: {seen:?}");
    let frames = run(&shown_tree("tree"), 2);
    for (k, got) in frames.iter().enumerate() {
        assert_eq!(got["seen"], sorted(seen.clone()), "emitted items: every round's");
        assert_eq!(got["mark"], mark, "a unique scatter: each index from the round writing it");
        assert_eq!(got["last"], sorted(last.clone()), "one value at its own index: the last round's");
        assert_eq!(got["total"], [calls * (k as u32 + 1)], "state: as the last round left it");
    }
    // Each read alone, the others joined over no rounds: the same.
    for port in ["seen", "mark", "last", "total"] {
        let mut one = shown_tree("tree");
        one.outputs.retain(|o| o.0 == port);
        for (got, all) in run(&one, 2).iter().zip(&frames) {
            assert_eq!((got.len(), &got[port]), (1, &all[port]), "`{port}` alone");
        }
    }
    // A node not handing its nearest-wins scatter's keys when asked fails the frame.
    let mut near = shown_tree("tree_near");
    mr_testing::show(&mut near, "near", "t.near");
    let mut p = Program::compile(&structure(&near, false), &library()).unwrap_or_else(|e| panic!("{e:?}"));
    let failure = p.next_values().expect_err("failed").to_string();
    assert!(failure.contains("t did not hand the keys of its nearest-wins scatter `near`"), "{failure}");
}

/// Each round's marks of the tree, lifted into a grid, spotted nearest-wins into `near`, which the
/// work fed on reads: `spot` lies in the cycle; the edge from the lifted grid fused or apart.
fn spotted_rounds(fuse: bool) -> BuiltStructure {
    built(|s| {
        let (seed, t, l) = (named(s, "s", "seed"), named(s, "t", "tree"), named(s, "l", "lift"));
        let (p, g) = (named(s, "p", "spot"), named(s, "g", "pass"));
        t.read("first", seed.out("root"));
        for node in [t, l, p] {
            node.read("size", seed.out("size"));
        }
        l.read("m", t.out("mark"));
        let v = p.read("v", l.out("v"));
        if fuse { v.fuse() } else { v.apart() };
        g.read("in", t.out("next"));
        g.read("grid", p.out("near"));
        t.read("in", g.out("out")).iterated();
        shows(s, "near", p, "near");
    })
}

/// By hand: every round's marks of [`spotted_rounds`], the nearest at each index over all of them.
fn nearest_by_hand() -> Vec<u32> {
    let (mut items, mut best, mut near) = (vec![2u32], vec![None::<f32>; N as usize], vec![0u32; N as usize]);
    let mut rounds = 0;
    while !items.is_empty() {
        rounds += 1;
        let mut next = vec![];
        for &v in &items {
            let (kids, m, _) = tree_of(v, N);
            next.extend(kids);
            let (i, d) = planted::spot_of(m);
            if best[i as usize].is_none_or(|b| d < b) {
                best[i as usize] = Some(d);
                near[i as usize] = m;
            }
        }
        items = next;
    }
    assert!(rounds > 3);
    near
}

#[test]
fn a_nearest_wins_scatter_read_after_the_rounds_keeps_the_nearest_over_all_rounds() {
    let near = nearest_by_hand();
    assert_eq!(run(&spotted_rounds(false), 2), vec![HashMap::from([("near".to_string(), near.clone())]); 2], "unfused");
    let wait = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    let fused = Program::compile_with(&structure(&spotted_rounds(true), false), &library(), wait).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(fused.edges().iter().any(|e| e.edge.starts_with("l.v") && e.how == mr_core::EdgeHow::Fused), "{:?}", fused.edges());
    assert_eq!(run_with(&spotted_rounds(true), 2, wait), vec![HashMap::from([("near".to_string(), near)]); 2], "built");
}

/// Each v of a ramp summed by `c` (`sum` or a variant), the edge fused or apart.
fn ramped(c: &str, fuse: bool) -> BuiltStructure {
    built(|s| {
        let (seed, r, p) = (named(s, "s", "seed"), named(s, "r", "ramp"), named(s, "p", c));
        r.read("size", seed.out("size"));
        p.read("size", seed.out("size"));
        let v = p.read("v", r.out("v"));
        if fuse { v.fuse() } else { v.apart() };
        for port in shown(c) {
            shows(s, port, p, port);
        }
    })
}

/// The outputs of the summing component `c`.
fn shown(c: &str) -> &'static [&'static str] {
    match c {
        "mix" | "lumped" => &["count", "tint", "pair"],
        _ => &["count", "weight"],
    }
}

/// Each round's marks of the tree, lifted into a grid, summed in the cycle, which the work fed
/// on reads; the edge from the lifted grid fused or apart.
fn summed_rounds(c: &str, fuse: bool) -> BuiltStructure {
    built(|s| {
        let (seed, t, l) = (named(s, "s", "seed"), named(s, "t", "tree"), named(s, "l", "lift"));
        let (p, g) = (named(s, "p", c), named(s, "g", "pass_counts"));
        t.read("first", seed.out("root"));
        for node in [t, l, p] {
            node.read("size", seed.out("size"));
        }
        l.read("m", t.out("mark"));
        let v = p.read("v", l.out("v"));
        if fuse { v.fuse() } else { v.apart() };
        g.read("in", t.out("next"));
        g.read("grid", p.out("count"));
        t.read("in", g.out("out")).iterated();
        for port in shown(c) {
            shows(s, port, p, port);
        }
    })
}

/// By hand, a plain loop summing every value at its index: what [`ramped`] and
/// [`summed_rounds`] show, and how many values each sums.
fn sums_by_hand() -> [(HashMap<String, Vec<u32>>, usize); 2] {
    let summed = |values: Vec<u32>| {
        let (mut count, mut weight) = (vec![0u32; N as usize], vec![0f32; N as usize]);
        for &v in &values {
            let (i, c, w) = planted::sum_of(v);
            count[i as usize] += c.0;
            weight[i as usize] += w.0;
        }
        let weight = weight.into_iter().map(f32::to_bits).collect();
        (HashMap::from([("count".to_string(), count), ("weight".to_string(), weight)]), values.len())
    };
    let (mut items, mut marks) = (vec![2u32], vec![]);
    while !items.is_empty() {
        // A round's grid: each item's mark at its index, zero elsewhere.
        marks.extend(std::iter::repeat_n(0, N as usize - items.len()));
        items = items.iter().flat_map(|&v| {
            let (kids, m, _) = tree_of(v, N);
            marks.push(m);
            kids
        }).collect();
    }
    [summed((0..N).map(|i| (5 * i + 2) % 53).collect()), summed(marks)]
}

/// The outputs of the next frame of `p`, by name.
fn next_words(p: &mut Program) -> HashMap<String, Vec<u32>> {
    p.next_stored().unwrap_or_else(|f| panic!("{f}")).into_iter().map(|(n, w, _)| (n, w.to_vec())).collect()
}

#[test]
fn a_scatter_combined_as_its_type_states_folds_alone_and_over_the_rounds() {
    let [alone, rounds] = sums_by_hand();
    let wait = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    let lib = library();
    for fuse in [false, true] {
        for (structure, (expected, _), what) in [(ramped("sum", fuse), &alone, "alone"), (summed_rounds("sum", fuse), &rounds, "after the rounds")] {
            let mut p = Program::compile_with(&structure, &lib, wait).unwrap_or_else(|e| panic!("{e:?}"));
            let fused = p.edges().iter().any(|e| e.edge.contains(".v") && e.how == mr_core::EdgeHow::Fused);
            assert_eq!(fused, fuse, "{what}: {:?}", p.edges());
            for _ in 0..2 {
                assert_eq!(&next_words(&mut p), expected, "{what}, fused {fuse}: equal to a plain loop");
            }
        }
    }
    // A type stating a combine the scalar API's extension lacks is refused, naming both.
    let refused = format!("{:?}", Program::compile(&ramped("stray", false), &lib).map(|_| ()).expect_err("refused"));
    let stray = planted::elements::<planted::Stray>("count", apis(), "u32").category_name();
    let named = format!("of `{stray}`, which combines by `nowhere`; the extension of API `{}` holds no code of it", apis().0);
    assert!(refused.contains(&named), "{refused}");
}

#[test]
fn a_scatter_combined_as_its_type_states_on_the_device_is_the_cpu_sum_within_its_bound() {
    // Alone and read after the rounds, these joined on the device (or, asked, on the host),
    // fused or apart, against the CPU's: the whole numbers' sum equal, the floats' within the
    // rounding of sums of `n` values in any order (n - 1 steps of the sum's size each).
    let _keep = mr_core::Keep::new();
    let wait = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    let lib = library();
    for fuse in [false, true] {
        for (structure, (_, n), what) in [(ramped("sum", fuse), sums_by_hand()[0].clone(), "alone"), (summed_rounds("sum", fuse), sums_by_hand()[1].clone(), "after the rounds")] {
            let cpu = next_words(&mut Program::compile_with(&structure, &lib, wait).unwrap_or_else(|e| panic!("{e:?}")));
            let mut downloaded = vec![];
            for join_on_device in [true, false] {
                let options = Options { join_on_device, ..wait };
                let mut p = match Program::compile_with(&self::structure(&structure, true), &lib, options) {
                    Err(e) if unopened(&e) => return eprintln!("no GPU: wgsl skipped"),
                    made => made.unwrap_or_else(|e| panic!("{e:?}")),
                };
                for _ in 0..2 {
                    let gpu = next_words(&mut p);
                    assert_eq!(gpu["count"], cpu["count"], "{what}, fused {fuse}: the counts");
                    for (k, (g, c)) in gpu["weight"].iter().zip(&cpu["weight"]).enumerate() {
                        let (g, c) = (f32::from_bits(*g), f32::from_bits(*c));
                        let bound = (n - 1) as f32 * f32::EPSILON * c.abs();
                        assert!((g - c).abs() <= bound, "{what}, fused {fuse}: weight {k}: {g} on the GPU, {c} on the CPU");
                    }
                }
                downloaded.push(p.downloaded());
            }
            if what == "after the rounds" {
                assert!(downloaded[0] < downloaded[1], "{what}: joined on the device, less read back: {downloaded:?}");
            }
        }
    }
    // An ordered combine is refused by wgsl, which lands values in any order, by name.
    let refused = format!("{:?}", Program::compile(&structure(&ramped("ordered_sum", false), true), &lib).map(|_| ()).expect_err("refused"));
    assert!(refused.contains("the combine `u32 sum` is ordered, and wgsl lands values in any order"), "{refused}");
}

#[test]
fn elements_of_several_words_summed_on_the_device_are_the_cpu_sum_word_by_word() {
    // Alone and after the rounds (joined on the device or the host): many colours and pairs of
    // whole numbers added into 8 places of the grid. Whole numbers equal to the bit, each
    // colour's channel within the rounding of a sum of `n` positive values in any order.
    let _keep = mr_core::Keep::new();
    let wait = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    let lib = library();
    for fuse in [false, true] {
        let ns = sums_by_hand().map(|(_, n)| n);
        for (structure, n, what) in [(ramped("mix", fuse), ns[0], "alone"), (summed_rounds("mix", fuse), ns[1], "after the rounds")] {
            let cpu = next_words(&mut Program::compile_with(&structure, &lib, wait).unwrap_or_else(|e| panic!("{e:?}")));
            assert!(cpu["tint"].iter().filter(|w| **w != 0).count() >= 8 * 3, "{what}: colours landed");
            for join_on_device in [true, false] {
                let options = Options { join_on_device, ..wait };
                let mut p = match Program::compile_with(&self::structure(&structure, true), &lib, options) {
                    Err(e) if unopened(&e) => return eprintln!("no GPU: wgsl skipped"),
                    made => made.unwrap_or_else(|e| panic!("{e:?}")),
                };
                for _ in 0..2 {
                    let gpu = next_words(&mut p);
                    assert_eq!(gpu["count"], cpu["count"], "{what}, fused {fuse}: the counts");
                    assert_eq!(gpu["pair"], cpu["pair"], "{what}, fused {fuse}: the pairs");
                    assert_eq!(gpu["tint"].len(), cpu["tint"].len());
                    for (k, (g, c)) in gpu["tint"].iter().zip(&cpu["tint"]).enumerate() {
                        let (g, c) = (f32::from_bits(*g), f32::from_bits(*c));
                        let bound = (n - 1) as f32 * f32::EPSILON * c.abs();
                        assert!((g - c).abs() <= bound, "{what}, fused {fuse}: word {k}: {g} on the GPU, {c} on the CPU");
                    }
                }
            }
        }
    }
    // A combine of several words not stated word by word is refused by name.
    let refused = format!("{:?}", Program::compile(&structure(&ramped("lumped", false), true), &lib).map(|_| ()).expect_err("refused"));
    assert!(refused.contains("the combine `u32 sum` is not stated word by word"), "{refused}");
    // A scatter of one word is the text it was: the word the value's bits, at its index.
    let p = Program::compile_with(&self::structure(&ramped("sum", false), true), &lib, wait).unwrap_or_else(|e| panic!("{e:?}"));
    let (_, decl) = lib.apis().iter().find(|(n, _)| *n == apis().1).expect("wgsl");
    let backend = (decl.open)((decl.reaches)()[0].device).unwrap_or_else(|e| panic!("{e}"));
    let node = p.plan().nodes.iter().position(|n| n.id == "p").expect("the sum");
    let source = backend.source(p.plan(), node, 0).expect("wgsl text");
    let head = format!("fn n{node}_scatter_0(index: u32, distance: f32, e: u32) {{");
    let body = "    let w = bitcast<u32>(e);\natomicAdd(&sys_grid0[index], w);\n}\n";
    let text = source.split_once(&head).expect("its scatter").1;
    let guard = text.trim_start().split_once('\n').expect("the guard").1;
    assert!(guard.starts_with(body), "{source}");
}

#[test]
fn a_scatter_split_across_devices_joins_the_shares_grids_by_its_combine() {
    let _keep = mr_core::Keep::new();
    let lib = library();
    // A ramp over a frame of several rows, summed by `sum` over the same frame, on one unit and
    // split across the CPU and the GPU (each a share of the cells).
    let frame = |split: bool| {
        built(|s| {
            let (seed, r) = (named(s, "s", "square"), named(s, "r", "ramp_frame"));
            let mut p = s.node("sum_frame").named("p");
            if split {
                p = p.within(s.unit(&["cpu", "gpu"]).named("k")).on(&["cpu", "gpu"]);
            }
            r.read("size", seed.out("size"));
            p.read("size", seed.out("size"));
            p.read("v", r.out("v")).apart();
            shows(s, "count", p, "count");
            shows(s, "weight", p, "weight");
        })
    };
    let one = next_words(&mut Program::compile(&frame(false), &lib).unwrap_or_else(|e| panic!("{e:?}")));
    let n = SQUARE.iter().product::<u32>() as usize;
    let mut p = match Program::compile(&frame(true), &lib) {
        Err(e) if unopened(&e) => return eprintln!("no GPU: wgsl skipped"),
        made => made.unwrap_or_else(|e| panic!("{e:?}")),
    };
    for _ in 0..2 {
        let got = next_words(&mut p);
        assert_eq!(got["count"], one["count"], "the counts of both shares");
        for (k, (g, c)) in got["weight"].iter().zip(&one["weight"]).enumerate() {
            let (g, c) = (f32::from_bits(*g), f32::from_bits(*c));
            assert!((g - c).abs() <= (n - 1) as f32 * f32::EPSILON * c.abs(), "weight {k}: {g} split, {c} on one unit");
        }
    }
}

/// `g` with its node `node` split over `devices`: across them, or where they are one, over a work
/// group of a unit on it for each, what the node reads by the edge `read` (from, to) split before it.
fn shared_out(g: &BuiltStructure, node: &str, read: [&str; 2], devices: [&str; 2]) -> BuiltStructure {
    let mut g = g.clone();
    if devices[0] == devices[1] {
        g.topology.units.extend(devices.iter().enumerate().map(|(k, d)| mr_core::UnitSpec::on(&format!("u{k}"), &[*d])));
        let members = vec!["u0".into(), "u1".into()];
        g.topology.units.push(mr_core::UnitSpec { members, ..mr_core::UnitSpec::on("both", &[]) });
        mr_testing::edge_mut(&mut g, read[0], read[1]).from = mr_testing::end("cut.pieces");
        g.nodes.push(mr_testing::node_of("cut", "split"));
        g.edges.push(mr_testing::link(read[0], "cut.whole"));
    } else {
        g.topology.units.push(mr_core::UnitSpec::on("both", &devices));
        mr_testing::node_mut(&mut g, node).on = devices.iter().map(|d| d.to_string()).collect();
    }
    mr_testing::node_mut(&mut g, node).unit = Some("both".into());
    g
}

/// The program of `g`; none where a device it names does not open.
fn on_devices(g: &BuiltStructure, lib: &mr_core::Library) -> Option<Program> {
    match Program::compile(g, lib) {
        Err(e) if unopened(&e) => None,
        made => Some(made.unwrap_or_else(|e| panic!("{e:?}\n{g}"))),
    }
}

#[test]
fn a_node_split_by_cells_far_apart_in_every_round_gives_what_the_loop_does() {
    let [_, (expected, _)] = sums_by_hand();
    let lib = library();
    let mut ran = 0;
    for devices in [["cpu", "cpu"], ["cpu", "gpu"], ["gpu", "gpu"]] {
        // The grid each round's marks are lifted into, a share of it each device's or member's.
        let mut across = shared_out(&summed_rounds("sum", false), "l", ["t.mark", "l.m"], devices);
        if devices[0] == devices[1] {
            mr_testing::edge_mut(&mut across, "l.v", "p.v").from = mr_testing::end("joined.whole");
            across.nodes.push(mr_testing::node_of("joined", "join"));
            across.edges.push(mr_testing::link("l.v", "joined.pieces"));
        }
        let Some(mut p) = on_devices(&across, &lib) else { continue };
        for _ in 0..2 {
            assert_eq!(next_words(&mut p), expected, "{devices:?}");
            assert!(p.rounds() > 3, "{devices:?}: {} rounds", p.rounds());
        }
        ran += 1;
    }
    assert!(ran > 0, "the host's group runs everywhere");
}

/// A nearest-wins scatter written in shares, across devices or over a work group: read after
/// rounds, which join the joined grids by the keys that won there, and with no round at all.
#[test]
fn a_nearest_wins_scatter_written_in_shares_joins_them_and_the_rounds() {
    let lib = library();
    let once = built(|s| {
        let (seed, r, p) = (named(s, "s", "square"), named(s, "r", "ramp_frame"), named(s, "p", "spot_frame"));
        for node in [r, p] {
            node.read("size", seed.out("size"));
        }
        p.read("v", r.out("v")).apart();
        shows(s, "near", p, "near");
    });
    let one = next_words(&mut Program::compile(&once, &lib).unwrap_or_else(|e| panic!("{e:?}")));
    assert!(one["near"][..8].iter().all(|&v| v > 0), "{one:?}");
    let in_rounds = HashMap::from([("near".to_string(), nearest_by_hand())]);
    let mut ran = 0;
    for devices in [["cpu", "cpu"], ["cpu", "gpu"], ["gpu", "gpu"]] {
        for (g, from, want, least) in [(&once, "r.v", &one, 0), (&spotted_rounds(false), "l.v", &in_rounds, 4)] {
            let Some(mut p) = on_devices(&shared_out(g, "p", [from, "p.v"], devices), &lib) else { continue };
            for _ in 0..2 {
                assert_eq!(&next_words(&mut p), want, "{devices:?}, {from}");
                assert!(p.rounds() >= least, "{devices:?}: {} rounds", p.rounds());
            }
            ran += 1;
        }
    }
    assert!(ran > 0, "the host's group runs everywhere");
}

/// Where an input of the rule's loop comes from: the seed's items or a node's output (node,
/// port: 0 a, 1 b).
#[derive(Clone, Copy)]
enum From {
    Seed,
    Node(usize, usize),
}

/// A node of the hand-rolled loop: its `in` and `more` (each what it starts as, or is alone, and,
/// iterated, the value of the round before).
struct Hand {
    input: (From, Option<From>),
    more: Option<(From, Option<From>)>,
}

/// The rule by hand: the nodes (in an order after what they read in a round) run in rounds,
/// each fed input taking its first value in the first round and its edge's value of the round
/// before after, until no iterated edge carried items. Per node: every round's `seen`, the
/// last round's `last`.
fn by_hand(nodes: &[Hand]) -> Vec<(Vec<u32>, Vec<u32>)> {
    let mut before: Vec<[Vec<u32>; 2]> = vec![[vec![], vec![]]; nodes.len()];
    let mut joined: Vec<(Vec<u32>, Vec<u32>)> = vec![(vec![], vec![]); nodes.len()];
    for round in 0.. {
        let mut now: Vec<[Vec<u32>; 2]> = vec![[vec![], vec![]]; nodes.len()];
        let value = |now: &Vec<[Vec<u32>; 2]>, (first, fed): (From, Option<From>)| match (round, first, fed) {
            (r, _, Some(From::Node(n, p))) if r > 0 => before[n][p].clone(),
            (_, From::Seed, _) => SEEDS.to_vec(),
            (_, From::Node(n, p), _) => now[n][p].clone(),
        };
        for (k, node) in nodes.iter().enumerate() {
            let items = value(&now, node.input);
            let m = node.more.map_or(0, |more| value(&now, more).len() as u32);
            joined[k].1.clear();
            for v in items {
                let (a, b, s, l) = step_of(v, m);
                now[k][0].extend(a);
                now[k][1].extend(b);
                joined[k].0.push(s);
                joined[k].1.push(l);
            }
        }
        let iterated = nodes.iter().flat_map(|n| [Some(n.input), n.more].into_iter().flatten().filter_map(|i| i.1));
        let carried = iterated.into_iter().any(|f| matches!(f, From::Node(n, p) if !now[n][p].is_empty()));
        before = now;
        if !carried {
            break;
        }
    }
    joined.into_iter().map(|(s, l)| (sorted(s), sorted(l))).collect()
}

/// `g`'s step nodes `ids` read after the rounds (`seen` and `last` of each) equal the loop
/// by hand.
fn blocks_as_by_hand(mut g: BuiltStructure, ids: &[&str], hand: &[Hand]) {
    for id in ids {
        for port in ["seen", "last"] {
            mr_testing::show(&mut g, &format!("{id}{port}"), &format!("{id}.{port}"));
        }
    }
    let expected = by_hand(hand);
    assert!(expected.iter().all(|(s, _)| s.len() > SEEDS.len()), "several rounds: {expected:?}");
    let got = run(&g, 1).remove(0);
    for (id, (seen, last)) in ids.iter().zip(expected) {
        assert_eq!(got[&format!("{id}seen")], seen, "{id}.seen, every round's");
        assert_eq!(got[&format!("{id}last")], last, "{id}.last, the last round's");
    }
}

#[test]
fn a_late_start_and_its_iterated_edge_are_each_gated_and_observed() {
    use mr_core::EdgeHow::{Iterated, Late};
    // The first round's value of the frame before, the later rounds' of the round before.
    for (gates, gated) in [([None, None], false), ([Some(1), Some(2)], true)] {
        // A gate of `latency` ms on an edge, where one is asked.
        let g = built(|s| {
            let step = named(s, "s", "step");
            let late = step.read("first", step.out("a")).late();
            let iterated = step.read("in", step.out("a")).iterated();
            for (edge, latency) in [late, iterated].into_iter().zip(gates) {
                if let Some(latency) = latency {
                    edge.gate(Gate::default().knob("latency", latency));
                }
            }
            shows(s, "seen", step, "seen");
        });
        let text = g.to_string();
        let mut p = Program::compile(&g, &library()).unwrap_or_else(|e| panic!("{text}{e:?}"));
        p.next_values().unwrap_or_else(|f| panic!("{text}{f}"));
        let hows: Vec<_> = p.edges().iter().map(|e| e.how.clone()).collect();
        assert_eq!(hows, [Late, Iterated], "{text}");
        for (k, how) in [Late, Iterated].into_iter().enumerate() {
            let of = p.edge_shown(k).unwrap_or_else(|| panic!("{text}edge {k} not made"));
            assert_eq!(of.how, how, "{text}edge {k}: {of:?}");
            assert_eq!(of.gates.len(), gated as usize, "{text}{of:?}");
            assert!(!gated || of.gates[0].contains(&format!("latency={}", k + 1)), "{text}{of:?}");
        }
        // Each observed by itself on the running program.
        for k in [1, 0] {
            p.observe(k, Some("edge")).unwrap_or_else(|e| panic!("{text}{e}"));
            let seen: Vec<_> = p.edges().iter().map(|e| e.observed.is_some()).collect();
            assert_eq!(seen, [k == 0, k == 1], "{text}");
            p.observe(k, None).unwrap_or_else(|e| panic!("{text}{e}"));
        }
    }
}

#[test]
fn a_fed_input_starting_as_what_another_input_reads_takes_its_own() {
    // `in` and `more` both read the seed items; `in` is fed `a` from the second round on,
    // `more` keeps the seed items (m = 3) in every round.
    let structure = built(|s| {
        let (seed, step) = (named(s, "s0", "seed"), named(s, "s", "step"));
        step.read("first", seed.out("out"));
        step.read("more", seed.out("out"));
        step.read("in", step.out("a")).iterated();
        shows(s, "seen", step, "seen");
        shows(s, "last", step, "last");
    });
    let (mut items, mut seen, mut last) = (SEEDS.to_vec(), vec![], vec![]);
    let m = SEEDS.len() as u32;
    while !items.is_empty() {
        let mut next = vec![];
        for &v in &items {
            let (a, _, s, _) = step_of(v, m);
            next.extend(a);
            seen.push(s);
        }
        // The last round's `last` is what the slot holds after the rounds.
        last = items.iter().map(|&v| step_of(v, m).3).collect();
        items = next;
    }
    for frame in run(&structure, 2) {
        assert_eq!(frame["seen"], sorted(seen.clone()));
        assert_eq!(frame["last"], sorted(last.clone()));
    }
}

/// A component lacking the fed input, put where one having it closed a cycle, runs once over
/// what is bound: the iterated edge stands unread there, closes no rounds and is not refused.
#[test]
fn a_component_without_the_fed_input_leaves_the_iterated_edge_unread() {
    let mut lib = library();
    lib.types_mut().push(("steps", steps));
    lib.components_mut().retain(|c| c.0 != "step");
    lib.components_mut().extend([("step", mr_core::component_of::<Steps>(step)), ("step_once", mr_core::component_of::<Steps>(step_once))]);
    let of = |component: &str| {
        let g = built(|s| {
            let (seed, x) = (named(s, "s", "seed"), named(s, "x", component));
            x.read("first", seed.out("out"));
            x.read("in", x.out("a")).iterated();
            shows(s, "seen", x, "seen");
        });
        let mut p = Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{e:?}"));
        mr_testing::stored_words(&mut p).remove("seen").expect("shown")
    };
    let once: Vec<u32> = SEEDS.map(|v| step_of(v, 0).2).into();
    assert!(of("step").len() > once.len() && of("step").starts_with(&once), "several rounds");
    assert_eq!(of("step_once"), once);
}

/// A step `x` closing its function twice: `in` and `more` each iterated from its own output,
/// `in` starting as a seed's `out`, `more` as the seed's output `more`.
fn closed_twice<'s>(s: &'s Structure, more: &str) -> Node<'s> {
    let (seed, x) = (named(s, "s", "seed"), named(s, "x", "step"));
    x.read("first", seed.out("out"));
    x.read("more_first", seed.out(more));
    x.read("in", x.out("a")).iterated();
    x.read("more", x.out("b")).iterated();
    x
}

/// q's own cycle inside the cycle through p and q, p fed by a seed: p and q.
fn nested_cycles(s: &Structure) -> (Node<'_>, Node<'_>) {
        let (seed, p, q) = (named(s, "s", "seed"), named(s, "p", "step"), named(s, "q", "step"));
        p.read("first", seed.out("out"));
        q.read("first", p.out("a"));
        q.read("in", q.out("a")).iterated();
        p.read("in", q.out("b")).iterated();
    (p, q)
}

/// p and q close one cycle, q and r another (q in both), p fed by a seed: p, q and r.
fn overlapping_cycles(s: &Structure) -> (Node<'_>, Node<'_>, Node<'_>) {
    let (seed, p) = (named(s, "s", "seed"), named(s, "p", "step"));
    let (q, r) = (named(s, "q", "step"), named(s, "r", "step"));
    p.read("first", seed.out("out"));
    q.read("first", p.out("a"));
    p.read("in", q.out("a")).iterated();
    r.read("in", q.out("b"));
    q.read("in", r.out("a")).iterated();
    (p, q, r)
}

#[test]
fn two_iterated_edges_closing_the_same_function_are_one_block() {
    // `more` starting as the seed's `more`, or as the slot `in` starts as.
    let fed_both = |more: &str| built(|s| _ = closed_twice(s, more));
    let x = || Hand { input: (From::Seed, Some(From::Node(0, 0))), more: Some((From::Seed, Some(From::Node(0, 1)))) };
    blocks_as_by_hand(fed_both("more"), &["x"], &[x()]);
    // Both inputs starting as one slot (the seed items, as `s.more` gives):
    // each still takes its own edge's value from the second round on.
    blocks_as_by_hand(fed_both("out"), &["x"], &[x()]);
}

#[test]
fn a_cycle_inside_another_is_one_block() {
    let structure = built(|s| _ = nested_cycles(s));
    let p = Hand { input: (From::Seed, Some(From::Node(1, 1))), more: None };
    let q = Hand { input: (From::Node(0, 0), Some(From::Node(1, 0))), more: None };
    blocks_as_by_hand(structure, &["p", "q"], &[p, q]);
}

#[test]
fn partly_overlapping_cycles_are_one_block() {
    let structure = built(|s| _ = overlapping_cycles(s));
    let p = Hand { input: (From::Seed, Some(From::Node(1, 0))), more: None };
    let q = Hand { input: (From::Node(0, 0), Some(From::Node(2, 0))), more: None };
    let r = Hand { input: (From::Node(1, 1), None), more: None };
    blocks_as_by_hand(structure, &["p", "q", "r"], &[p, q, r]);
}

#[test]
fn open_functions_read_after_the_rounds_run_over_the_last_rounds_state() {
    let tallied = built(|s| {
        let (seed, t, a) = (named(s, "s", "seed"), named(s, "t", "tally"), named(s, "a", "ask"));
        t.read("first", seed.out("root"));
        t.read("in", t.out("next")).iterated();
        a.read("f", t.out("count"));
        shows(s, "total", t, "total");
        shows(s, "asked", a, "out");
    });
    // By hand: the tree's ids from its root, every round's.
    let (mut items, mut calls) = (vec![2u32], 0);
    while !items.is_empty() {
        calls += items.len() as u32;
        items = items.iter().flat_map(|&v| tree_of(v, N).0).collect();
    }
    assert!(calls > 3, "several rounds: {calls}");
    let mut p = Program::compile(&tallied, &library()).unwrap_or_else(|e| panic!("{e:?}"));
    for k in 1..=3u32 {
        let got = mr_testing::stored_words(&mut p);
        assert_eq!(got["total"], [calls * k], "the stored total: as the last round left the state");
        assert_eq!(got["asked"], got["total"], "the open count equals the stored total");
    }
}

#[test]
fn an_iterated_edge_of_other_than_items_is_a_type_mismatch() {
    let structure = built(|s| {
        let (seed, x) = (named(s, "s", "seed"), named(s, "x", "step"));
        x.read("first", seed.out("out"));
        x.read("in", x.out("last")).iterated();
        shows(s, "seen", x, "seen");
    });
    let r: Vec<String> = Program::compile(&structure, &library()).err().expect("refused").iter().map(ToString::to_string).collect();
    assert_eq!(
        r,
        ["x.last -> x.in: mismatched types: an iterated edge carries a set of items, and x.last (Vec<u32>) is not items emitted"]
    );
}

#[test]
fn an_iterated_edge_from_items_merely_emitted_is_a_type_mismatch() {
    // `filter` emits its items without stating that they end when fed back: bound back to
    // itself, it would never carry nothing.
    let filtered = |fed_back: bool| {
        built(|s| {
            let (seed, x) = (named(s, "s", "seed"), named(s, "x", "filter"));
            x.read(if fed_back { "first" } else { "in" }, seed.out("out"));
            x.read("grid", seed.out("size"));
            if fed_back {
                x.read("in", x.out("out")).iterated();
            }
            shows(s, "out", x, "out");
        })
    };
    let r: Vec<String> = Program::compile(&filtered(true), &library()).err().expect("refused").iter().map(ToString::to_string).collect();
    assert_eq!(
        r,
        ["x.out -> x.in: mismatched types: an iterated edge carries work that ends when fed back, and x.out (Vec<u32>) is items emitted without that statement (Out::Work)"]
    );
    // Wired between a writer and a reader, it runs.
    Program::compile(&filtered(false), &library()).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn rounds_over_values_with_no_stored_form_are_type_mismatches() {
    let reasons = |g: &BuiltStructure| -> Vec<String> {
        Program::compile(g, &library()).err().expect("refused").iter().map(ToString::to_string).collect()
    };
    // The iterated edge's own items.
    // The seed's items through the node `x` of `component`, its `a` fed back, `last` shown.
    let through = |component: &str| {
        built(|s| {
            let (seed, x) = (named(s, "s", "seed"), named(s, "x", component));
            x.read("first", seed.out("out"));
            x.read("in", x.out("a")).iterated();
            shows(s, "last", x, "last");
        })
    };
    let r = reasons(&through("step_bare_a"));
    assert_eq!(
        r,
        ["x.a -> x.in: mismatched types: an iterated edge needs the stored form of its items (the system counts, copies and joins them only through it), and x.a (Vec<u32>) has none"]
    );
    // Items emitted in the rounds and read after them, by another node.
    let read_after = built(|s| {
        let (seed, x, y) = (named(s, "s", "seed"), named(s, "x", "step_bare_seen"), named(s, "y", "pass"));
        x.read("first", seed.out("out"));
        x.read("in", x.out("a")).iterated();
        y.read("in", x.out("seen"));
        y.read("grid", seed.out("size"));
        shows(s, "out", y, "out");
    });
    let r = reasons(&read_after);
    assert_eq!(
        r,
        ["x.seen: mismatched types: read after the rounds of x.a -> x.in, its rounds' values are joined, and the system joins values only through their stored form, of which Vec<u32> has none"]
    );
    // Not read after the rounds, the same node runs.
    let frame = |g: &BuiltStructure| Program::compile(g, &library()).unwrap_or_else(|e| panic!("{e:?}")).next_stored().unwrap_or_else(|f| panic!("{f}"));
    assert_eq!(frame(&through("step_bare_seen"))[0].1, frame(&through("step"))[0].1);
}

/// An API whose values are words runs by rooms and readback whatever its code can do: the
/// words API stating that its code can allocate gives the same frames (emissions outgrowing
/// their room, joins after the rounds).
#[test]
fn a_words_api_stating_that_it_allocates_runs_by_rooms_all_the_same() {
    let mut lib = library();
    let frames = |lib: &mr_core::Library| {
        mr_testing::made(&structure(&shown_tree("tree"), true), lib, mr_core::Options::default()).map(|mut p| {
            (0..2).map(|_| p.next_stored().unwrap_or_else(|f| panic!("{f}")).into_iter().map(|(n, w, _)| (n, { let mut w = w.to_vec(); w.sort(); w })).collect::<Vec<_>>()).collect::<Vec<_>>()
        })
    };
    let Some(plain) = frames(&lib) else {
        eprintln!("no GPU: skipped");
        return;
    };
    for (_, api) in lib.apis_mut() {
        if !api.facts.native {
            api.facts.allocates = true;
        }
    }
    assert_eq!(frames(&lib), Some(plain));
}

#[test]
fn every_edge_of_the_rounds_structures_observed() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let structures = [
        built(|s| {
            let (_, t) = seeded_tree(s, "tree");
            shows(s, "seen", t, "seen");
            shows(s, "mark", t, "mark");
        }),
        built(|s| {
            let x = closed_twice(s, "more");
            shows(s, "xseen", x, "seen");
        }),
        built(|s| {
            let (_, q) = nested_cycles(s);
            shows(s, "qseen", q, "seen");
        }),
        built(|s| {
            let (_, _, r) = overlapping_cycles(s);
            shows(s, "rlast", r, "last");
        }),
    ];
    let mut observed = 0;
    for g in structures {
        for (k, edge) in g.edges.iter().enumerate() {
            // Observed (the iterated edge's source joined after the rounds) = the same source
            // as an output node, every other output unchanged; on the CPU and in wgsl.
            let line = format!("{} -> {}", edge.from, edge.to);
            let mut marked = g.clone();
            marked.edges[k].observe = Some("obs".into());
            let mut shown = g.clone();
            shown.outputs.push(("obs".into(), edge.from.clone()));
            assert_eq!(run(&marked, 2), run(&shown, 2), "{line} observed");
            observed += 1;
        }
    }
    println!("{observed} edges of the rounds structures observed, each = its source as an output node");
}
