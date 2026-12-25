//! Grids sized by their node's own knobs: planted components stating so of the grid a function
//! runs over, of one it scatters into (over a grid and over items) and of one it writes whole
//! give the same words by their node's own code, in scalar code compiled together and in wgsl. A
//! knob set on the running program gives the new size from the next run on, larger, smaller or
//! none (a size of 0 runs nothing and fails nothing); a late edge holding a grid of the size
//! before holds an empty one of the new size, as when the value stating a size changes. Two
//! functions of one node by the same shape are over the same grid, so one fuses the other; of
//! two nodes, or by two shapes, they are not. On a work group the node's grid divides, and its
//! scatters join, as those a value sizes. A shape asking a knob the node has not is refused.
use mr_core::{
    Access, Builds, BuiltStructure, Combine, Component, Domain, DynNode, EdgeHow, FnDecl, GridSize, Io, KnobDecl, KnobShape, Library, Options, Out, Port,
    Program, Read, Write,
};
use mr_parts::planted::{self, laid};
use mr_testing::{built, placed};

/// The grid of a node's knobs, and the same turned.
const GRID: GridSize = GridSize::Knobs(&laid::ACROSS);
const TURNED: GridSize = GridSize::Knobs(&laid::TURNED);

/// The sizes set one after the other: the first, a larger, a smaller, none, one again.
const SIZES: [[u32; 2]; 5] = [[9, 3], [20, 10], [2, 5], [0, 3], [9, 3]];
/// The items scattered.
const ITEMS: u32 = 40;

fn apis() -> (&'static str, &'static str) {
    planted::apis(&mr_parts::library())
}

fn list(name: &'static str) -> Port {
    planted::list(name, apis())
}

/// A list dividing into shares.
fn cut(name: &'static str) -> Port {
    list(name).splits_as_stored(mr_core::Across::Never)
}

const fn own(input: usize) -> Read {
    Read::Input { input, how: Access::AtOwn }
}

const fn out(port: usize, how: Out) -> Write {
    Write::Output { port, how }
}

/// A planted component whose knobs size its grids, with code `scalar` and `wgsl` where not empty.
fn sized(inputs: Vec<Port>, outputs: Vec<Port>, functions: Vec<FnDecl>, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, [scalar, wgsl]: [&'static str; 2]) -> Component {
    let (host, device) = apis();
    let apis = if wgsl.is_empty() { vec![host] } else { vec![host, device] };
    let knob = |name, default| KnobDecl { name, default: Some(default), doc: "Planted.", ..Default::default() };
    Component {
        inputs,
        outputs,
        knobs: vec![knob("across", SIZES[0][0] as f64), knob("down", SIZES[0][1] as f64), knob("start", 100.0)],
        functions: functions.into_iter().map(|f| FnDecl { apis: apis.clone(), ..f }).collect(),
        code: [(host, scalar), (device, wgsl)].into_iter().filter(|c| !c.1.is_empty()).collect(),
        ..Component::new("Planted, over a grid its knobs size.", mr_core::node_maker(new))
    }
}

/// [`mr_parts::planted::laid`].
const LAID: &str = "
fn $self.lay(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return u32($knob.start) + px.y * extent.x + px.x;
}
fn $self.tilt(px: vec2<u32>, extent: vec2<u32>, v: u32) -> u32 {
    $scatter.u(px.x * extent.y + px.y, 0.0, v);
    return 2u * v + px.x;
}
";

/// `tilt` over the grid `over`.
fn laid_over(over: GridSize) -> Component {
    let functions = vec![
        FnDecl { writes: vec![out(0, Out::One)], ..FnDecl::new("lay", Domain::Grid(GRID)) },
        FnDecl {
            reads: vec![own(0)],
            writes: vec![out(1, Out::One), out(2, Out::Scatter(Combine::Unique, TURNED))],
            ..FnDecl::new("tilt", Domain::Grid(over))
        },
    ];
    sized(vec![list("x")], vec![list("v"), list("w"), list("u")], functions, |k| Box::new(laid::Laid::new(k)), [laid::CODE, LAID])
}

/// Items over `a`, each into the grid of the knobs: `v` at i holds a + 1, where i is in the grid.
struct Strewn;

impl DynNode for Strewn {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mut v = vec![0; (io.extent[0] * io.extent[1]) as usize];
        for &a in io.input::<Vec<u32>>(0) {
            if let Some(v) = v.get_mut(a as usize) {
                *v = a + 1;
            }
        }
        io.put(0, v);
    }
}

const STREWN: &str = "
fn $self.strew(i: u32, count: u32, area: vec2<u32>, a: u32) {
    if (a < area.x * area.y) { $scatter.v(a, 0.0, a + 1u); }
}
";

fn strewn() -> Component {
    let writes = vec![out(0, Out::Scatter(Combine::Unique, GRID))];
    let f = FnDecl { reads: vec![own(0)], writes, ..FnDecl::new("strew", Domain::Items { input: 0 }) };
    sized(vec![cut("a")], vec![list("v")], vec![f], |_| Box::new(Strewn), ["", STREWN])
}

/// Once: the whole grid of the knobs, each value the sum of the indices up to it.
struct Whole;

impl DynNode for Whole {
    fn call(&mut self, _: usize, io: &mut Io) {
        let sums = (0..io.extent[0] * io.extent[1]).scan(0, |sum, i| {
            *sum += i;
            Some(*sum)
        });
        io.put(0, sums.collect::<Vec<u32>>());
    }
}

fn whole() -> Component {
    let f = FnDecl { writes: vec![out(0, Out::Whole(GRID))], ..FnDecl::new("sum", Domain::Once) };
    sized(vec![], vec![list("v")], vec![f], |_| Box::new(Whole), ["", ""])
}

/// Over the grid of its knobs, `last` read at its own index: `v` = last + i + 1.
struct Trail;

impl DynNode for Trail {
    fn call(&mut self, _: usize, io: &mut Io) {
        let last: &Vec<u32> = io.input(0);
        assert_eq!(last.len(), (io.extent[0] * io.extent[1]) as usize, "a late value of another size");
        let v: Vec<u32> = io.indices().map(|i| last[i as usize] + i + 1).collect();
        io.put(0, v);
    }
}

const TRAIL: &str = "
fn $self.trail(px: vec2<u32>, extent: vec2<u32>, last: u32) -> u32 {
    return last + px.y * extent.x + px.x + 1u;
}
";

fn trail() -> Component {
    let f = FnDecl { reads: vec![own(0)], writes: vec![out(0, Out::One)], ..FnDecl::new("trail", Domain::Grid(GRID)) };
    sized(vec![cut("last")], vec![cut("v")], vec![f], |_| Box::new(Trail), ["", TRAIL])
}

/// `lay` alone, its value dividing into shares.
fn plain() -> Component {
    let f = FnDecl { writes: vec![out(0, Out::One)], ..FnDecl::new("lay", Domain::Grid(GRID)) };
    sized(vec![], vec![cut("v")], vec![f], |k| Box::new(laid::Laid::new(k)), ["", ""])
}

/// Once: the items 0..[`ITEMS`], shuffled.
struct Items;

impl DynNode for Items {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, (0..ITEMS).map(|i| i * 7 % ITEMS).collect::<Vec<u32>>());
    }
}

fn items() -> Component {
    let f = FnDecl { writes: vec![out(0, Out::One)], ..FnDecl::new("items", Domain::Once) };
    sized(vec![], vec![cut("a")], vec![f], |_| Box::new(Items), ["", ""])
}

/// `whole` whose shape asks a knob it has not.
fn astray() -> Component {
    static ASTRAY: KnobShape = KnobShape::new(|k| [k.get("wide") as u32, 1]);
    let mut c = whole();
    c.functions[0].writes = vec![out(0, Out::Whole(GridSize::Knobs(&ASTRAY)))];
    c
}

fn library() -> Library {
    let mut lib = mr_parts::library();
    lib.components_mut().extend([
        ("laid", mr_core::component_maker(|| laid_over(GRID))),
        ("laid_turned", mr_core::component_maker(|| laid_over(TURNED))),
        ("strewn", mr_core::component_maker(strewn)),
        ("whole", mr_core::component_maker(whole)),
        ("trail", mr_core::component_maker(trail)),
        ("plain", mr_core::component_maker(plain)),
        ("items", mr_core::component_maker(items)),
        ("astray", mr_core::component_maker(astray)),
    ]);
    lib
}

/// The nodes the knobs size.
const SIZED: [&str; 4] = ["l", "s", "o", "t"];

/// Every planted node once (on the GPU if `gpu`), `tilt` reading what its node's `lay` gives.
fn structure(gpu: bool, fuse: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let part = |component: &str, name: &str| placed(s.node(component).named(name), gpu);
        let (l, w, t, o) = (part("laid", "l"), part("strewn", "s"), part("trail", "t"), s.node("whole").named("o"));
        let edge = l.read("x", l.out("v"));
        if fuse { edge.fuse() } else { edge.apart() };
        w.read("a", s.node("items").named("i").out("a"));
        t.read("last", t.out("v")).late();
        for (name, node, port) in [("lw", l, "w"), ("lu", l, "u"), ("s", w, "v"), ("t", t, "v"), ("o", o, "v")] {
            s.output(node.out(port)).named(name);
        }
    })
}

/// The outputs of [`structure`] at `size`, `trail`'s in its `run`-th run at that size (from 1).
fn expected([w, h]: [u32; 2], run: u32) -> Vec<(&'static str, Vec<u32>, [u32; 2])> {
    let lw = (0..w * h).map(|i| 2 * (100 + i) + i % w).collect();
    let lu = (0..w * h).map(|i| 100 + (i % h) * w + i / h).collect();
    let s = (0..w * h).map(|i| if i < ITEMS { i + 1 } else { 0 }).collect();
    let t = (0..w * h).map(|i| run * (i + 1)).collect();
    let o = (0..w * h).map(|i| i * (i + 1) / 2).collect();
    vec![("lw", lw, [w, h]), ("lu", lu, [h, w]), ("s", s, [w, h]), ("t", t, [w, h]), ("o", o, [w, h])]
}

/// Two runs of `p` at each of [`SIZES`], set live, hold what they should.
fn sizes_set_live(mut p: Program, how: &str) {
    for (k, size) in SIZES.into_iter().enumerate() {
        if k > 0 {
            for node in SIZED {
                p.set_knob(node, "across", size[0] as f64).unwrap();
                p.set_knob(node, "down", size[1] as f64).unwrap();
            }
        }
        for run in 1..=2 {
            let got = p.next_values().unwrap_or_else(|f| panic!("{how}, {size:?}: {f}"));
            for (name, words, grid) in expected(size, run) {
                let o = got.iter().find(|o| o.name == format!("o.{name}")).unwrap();
                assert_eq!((o.words.to_vec(), o.extent), (words, Some(grid)), "{how}, `{name}` at {size:?}, run {run}");
            }
        }
    }
}

fn wait(fuse: bool) -> Options {
    Options { fuse, builds: Builds::Wait, ..Options::default() }
}

/// `g` compiled, its outputs `o.NAME` all of one run; `None` where its devices are not here.
fn whole_frames(mut g: BuiltStructure, options: Options) -> Option<Program> {
    let mut lib = library();
    mr_testing::together(&mut g, &mut lib);
    mr_testing::made(&g, &lib, options)
}

fn how_joined(p: &Program, edge: &str) -> EdgeHow {
    p.edges().iter().find(|e| e.edge == edge).unwrap_or_else(|| panic!("{:?}", p.edges())).how.clone()
}

#[test]
fn a_grid_its_knobs_size_is_the_same_in_every_api_and_follows_a_knob_set_live() {
    let _keep = mr_core::Keep::new();
    for (gpu, fuse) in [(false, false), (false, true), (true, false), (true, true)] {
        let how = format!("gpu {gpu}, fused {fuse}");
        let Some(p) = whole_frames(structure(gpu, fuse), wait(fuse)) else {
            eprintln!("no GPU: skipped");
            continue;
        };
        assert_eq!(how_joined(&p, "l.v -> l.x") == EdgeHow::Fused, fuse, "{how}: {:?}", p.edges());
        sizes_set_live(p, &how);
    }
}

#[test]
fn grids_of_two_nodes_knobs_or_of_two_shapes_are_not_one_to_fusion() {
    let lib = library();
    let said = |g: &BuiltStructure, edge: &str| {
        let p = mr_testing::made(g, &lib, wait(true)).expect("on the CPU");
        p.edges().iter().find(|e| e.edge == edge).unwrap_or_else(|| panic!("{:?}", p.edges())).to_string()
    };
    let between = built(|s| {
        let (a, b) = (s.node("plain").named("a"), s.node("laid").named("b"));
        b.read("x", a.out("v"));
        s.output(b.out("w")).named("w");
    });
    let two = said(&between, "a.v -> b.x");
    assert!(two.contains("the writer `a.lay` is not over the same grid: each node's own knobs size its grid, and two nodes' knobs are apart"), "{two}");
    let turned = built(|s| {
        let b = s.node("laid_turned").named("b");
        b.read("x", b.out("v"));
        s.output(b.out("w")).named("w");
    });
    let shapes = said(&turned, "b.v -> b.x");
    assert!(shapes.ends_with("the writer `b.lay` is not over the same grid)"), "{shapes}");
}

/// A grid the knobs size divided over a work group, and one its shares scatter into joined, are
/// what one unit gives, also after the size is set live.
#[test]
fn a_grid_its_knobs_size_divides_over_a_work_group() {
    let divided = built(|s| {
        let join = s.node("join").named("join");
        join.read("pieces", s.node("plain").named("n").within(two(s)).out("v"));
        s.output(join.out("whole")).named("v");
    });
    let joined = built(|s| {
        let cut = s.node("split").named("cut");
        cut.read("whole", s.node("items").named("i").out("a"));
        let n = s.node("strewn").named("n").within(two(s));
        n.read("a", cut.out("pieces"));
        s.output(n.out("v")).named("v");
    });
    let lib = library();
    let values: [fn(u32) -> u32; 2] = [|i| 100 + i, |i| if i < ITEMS { i + 1 } else { 0 }];
    for (g, value) in [divided, joined].into_iter().zip(values) {
        let mut p = mr_testing::made(&g, &lib, wait(true)).expect("on the CPU");
        for size @ [w, h] in SIZES {
            p.set_knob("n", "across", w as f64).unwrap();
            p.set_knob("n", "down", h as f64).unwrap();
            let got: Vec<(String, Vec<u32>)> = mr_testing::words(p.next_stored().unwrap_or_else(|f| panic!("{size:?}: {f}")));
            assert_eq!(got, [("v".to_string(), (0..w * h).map(value).collect::<Vec<u32>>())], "{size:?}");
        }
    }
}

/// A work group of two units of one core each.
fn two<'s>(s: &'s mr_core::Structure) -> mr_core::structure::Unit<'s> {
    let units: Vec<_> = (0..2).map(|k| s.unit(&["cpu"]).cores(1).named(&format!("u{k}"))).collect();
    s.work_group(&units).named("all")
}

#[test]
fn a_shape_asking_a_knob_its_node_has_not_is_refused() {
    let g = built(|s| {
        s.output(s.node("astray").named("a").out("v")).named("v");
    });
    let refused = Program::compile(&g, &library()).err().expect("refused");
    let why = "`sum` states a grid's size from its node's knobs, which fails at their defaults: knob `wide` not declared";
    assert!(refused.iter().any(|e| e.reason.contains(why)), "{refused:?}");
}
