//! Every function shape the facts can state runs in wgsl as on the CPU: planted components,
//! each with trivial code in scalar (its Rust object) and wgsl, state combinations of domain,
//! reads and writes, and the GPU's results equal the CPU's (skipped without a GPU). An items
//! function reading one input at its own index and an optional one at any index (connected
//! and not), writing two values at its own index and emitting; a grid function reading at any
//! index and scattering uniquely into two grids beside a nearest-wins scatter; a frame
//! function reading and writing state and an input at any index, writing one value at its own
//! index and emitting; a once function reading that state and an input at any index.
//!
//! The same kinds of readers fed through a pure writer of one value over the same grid (the
//! node objects and their scalar code planted in the library, `mr_parts::planted`), the edge
//! marked `fuse`: compiled fused and built by the scalar API, every output they write equal to
//! the structure's with the edges marked `apart`, a planted mismatch caught, a swap check passing.
//! The grid reader and its writer also in wgsl on the GPU: fused, equal to apart and the CPU.
//! A reader refusing a value it reads (`mr_core::refuse`) fails the frame alike fused into the
//! build and apart: naming it, `refused: REASON`, the program staying failed.
//!
//! Drawn functions (the raster form, on the hardware rasteriser), over stored items and over
//! items counted on the device: a unique scatter beside state and items emitted beyond the
//! first room, and a nearest-wins scatter beside a unique one, equal the CPU's over two
//! frames; values at the function's own index are refused (the form runs per covered pixel),
//! and so is state beside a nearest-wins scatter (which runs the function several times), both
//! as having no implementation in wgsl.
//!
//! A once function stating it reads an input at its own index has no index to read at: refused
//! as a mismatch of facts, alike on the CPU and the GPU.
//!
//! Calls in bands of 64 (a planted items function and a planted grid function, each a running
//! sum within its band, the room shared and waited for) give in wgsl what their node's own code
//! gives on the CPU, word for word; what a band cannot be is refused by name.
use mr_testing::unopened;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use mr_core::{Access, ApiType, Builds, Combine, Component, Domain, DynNode, EdgeHow, Extent, FnDecl, BuiltStructure, Io, Options, Out, Port, Program, Read, Stored, Value, Write};
use mr_parts::planted;
use mr_testing::{built, placed};

const SCREEN: [u32; 2] = [16, 12];
const A: usize = 50;
const B: usize = 23;
const C: usize = 150;

/// The library's native API and its API holding words (whose code the shapes give), by their
fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Vec<u32>>().expect("a list").clone()
}

fn download(w: &[u32], _: Option<Value>, _: u32) -> Value {
    Box::new(w.to_vec())
}

/// A list of words: one `u32` per element.
fn list(name: &'static str) -> Port {
    stored(name).code(apis().0, planted::grid::CODE)
}

/// A list of words over the frame, row by row.
fn frame(name: &'static str) -> Port {
    stored(name).code(apis().0, planted::frame::CODE)
}

fn stored(name: &'static str) -> Port {
    Port::of::<Vec<u32>>(name).stored(Stored {
        types: {
            static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
            TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
        },
        ..Stored::new(1, upload, download)
    })
}

fn decl(name: &'static str, domain: Domain, reads: Vec<Read>, writes: Vec<Write>) -> FnDecl {
    FnDecl { reads, writes, apis: vec![apis().0, apis().1], ..FnDecl::new(name, domain) }
}

fn component(inputs: Vec<Port>, outputs: Vec<Port>, functions: Vec<FnDecl>, new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static, wgsl: &'static str) -> Component {
    Component {
        inputs,
        outputs,
        functions,
        code: if wgsl.is_empty() { vec![] } else { vec![(apis().1, wgsl)] },
        ..Component::new("A planted shape.", mr_core::node_maker(new))
    }
}

const fn at(input: usize, how: Access) -> Read {
    Read::Input { input, how }
}

const fn out(port: usize, how: Out) -> Write {
    Write::Output { port, how }
}

/// The frame (one index per pixel, row by row) stated from input `input`, the seed's `size`.
const fn frame_of(input: usize) -> Extent {
    Extent { input, shape: &planted::FRAME }
}

/// The flat grid (one row of one index per pixel) stated from input `input`.
const fn flat_of(input: usize) -> Extent {
    Extent { input, shape: &planted::FLAT }
}

/// The two lists every shape reads.
struct Seed;

impl DynNode for Seed {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, (0..A as u32).map(|i| (i * 37 + 11) % 97).collect::<Vec<u32>>());
        io.put(1, (0..B as u32).map(|i| (i * 53 + 5) % 89).collect::<Vec<u32>>());
        io.put(2, SCREEN.to_vec());
        io.put(3, (0..C as u32).map(|i| (i * 29 + 3) % 83).collect::<Vec<u32>>());
    }
}

/// The lists every shape reads, the frame's size (width, height) every grid is stated from,
/// and a list longer than two bands.
fn seed() -> Component {
    let writes = (0..4).map(|p| out(p, Out::One)).collect();
    let mut f = decl("seed", Domain::Once, vec![], writes);
    f.apis = vec![apis().0];
    component(vec![], vec![list("a"), list("b"), list("size"), list("c")], vec![f], |_| Box::new(Seed), "")
}

/// Items over `a`, `b` read at any index (optional): `out` = a + b[a % |b|], `twice` = 2 out,
/// `big` the outs divisible by 3.
struct Gather;

impl DynNode for Gather {
    fn call(&mut self, _: usize, io: &mut Io) {
        let a: &Vec<u32> = io.input(0);
        let b = io.input_if::<Vec<u32>>(1);
        let any = |k: u32| b.and_then(|b| b.get(k as usize)).copied().unwrap_or(0);
        let n = b.map_or(0, |b| b.len() as u32);
        let o: Vec<u32> = a.iter().map(|&x| x + if n == 0 { any(0) } else { any(x % n) }).collect();
        let twice = o.iter().map(|v| 2 * v).collect::<Vec<u32>>();
        let big = o.iter().copied().filter(|v| v % 3 == 0).collect::<Vec<u32>>();
        io.put(0, o);
        io.put(1, twice);
        io.put(2, big);
    }
}

const GATHER: &str = "
fn $self.gather(i: u32, count: u32, area: vec2<u32>, a: u32) -> u32 {
    let n = $count.b;
    var k = 0u;
    if (n > 0u) { k = a % n; }
    let v = a + $any.b(k);
    $put.twice(2u * v);
    if (v % 3u == 0u) { $emit.big(v); }
    return v;
}
";

fn gather() -> Component {
    component(
        vec![list("a"), list("b").optional()],
        vec![list("out"), list("twice"), list("big")],
        vec![decl(
            "gather",
            Domain::Items { input: 0 },
            vec![at(0, Access::AtOwn), at(1, Access::AtAny)],
            vec![out(0, Out::One), out(1, Out::One), out(2, Out::Emit)],
        )],
        |_| Box::new(Gather),
        GATHER,
    )
}

/// Over a grid of one per pixel, `b` read at any index: `u1[i]` = b[i % |b|] + 1,
/// `u2[count - 1 - i]` = i + 1, and into `near[i / 4]` the value i + 1 at distance
/// b[i % |b|] % 7, nearest wins (among equally near ones the lowest i).
struct Scatters;

impl DynNode for Scatters {
    fn call(&mut self, _: usize, io: &mut Io) {
        let b: &Vec<u32> = io.input(0);
        let count = (io.extent[0] * io.extent[1]) as usize;
        let mut u1 = vec![0; count];
        let mut u2 = vec![0; count];
        let mut near = vec![0; count];
        let mut best = vec![(u32::MAX, 0usize); count];
        for i in 0..count {
            u1[i] = b[i % b.len()] + 1;
            u2[count - 1 - i] = i as u32 + 1;
            let d = b[i % b.len()] % 7;
            if d < best[i / 4].0 {
                best[i / 4] = (d, i);
                near[i / 4] = i as u32 + 1;
            }
        }
        io.put(0, u1);
        io.put(1, u2);
        io.put(2, near);
    }
}

const SCATTERS: &str = "
fn $self.scatter(px: vec2<u32>, extent: vec2<u32>) {
    let i = px.x;
    let count = extent.x;
    let v = $any.b(i % $count.b);
    $scatter.u1(i, 0.0, v + 1u);
    $scatter.u2(count - 1u - i, 0.0, i + 1u);
    $scatter.near(i / 4u, f32(v % 7u), i + 1u);
}
";

fn scatters() -> Component {
    component(
        vec![list("b"), list("size")],
        vec![list("u1"), list("u2"), list("near")],
        vec![decl(
            "scatter",
            Domain::Grid(flat_of(1)),
            vec![at(0, Access::AtAny)],
            vec![
                out(0, Out::Scatter(Combine::Unique, flat_of(1))),
                out(1, Out::Scatter(Combine::Unique, flat_of(1))),
                out(2, Out::Scatter(Combine::Nearest, flat_of(1))),
            ],
        )],
        |_| Box::new(Scatters),
        SCATTERS,
    )
}

/// State: a base (5) and a count. Over the frame: `out` = b[i % |b|] + base at pixel index i;
/// odd ones emitted (their index) into `odd` and counted. Once: `total` = the count + |b| +
/// b's last.
struct Paint {
    base: u32,
    odd: u32,
}

impl DynNode for Paint {
    fn call(&mut self, function: usize, io: &mut Io) {
        let b: &Vec<u32> = io.input(0);
        if function == 1 {
            let total = self.odd + b.len() as u32 + b[b.len() - 1];
            io.put(2, vec![total]);
            return;
        }
        let mut o = vec![];
        let mut odd = vec![];
        for i in io.indices() {
            let v = b[i as usize % b.len()] + self.base;
            if v % 2 == 1 {
                odd.push(i);
                self.odd += 1;
            }
            o.push(v);
        }
        io.put(0, o);
        io.put(1, odd);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.base, self.odd]]
    }
}

const PAINT: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.state: array<atomic<u32>>;
fn $self.paint(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    let i = px.y * extent.x + px.x;
    let v = $any.b(i % $count.b) + atomicLoad(&$self.state[0]);
    if (v % 2u == 1u) {
        $emit.odd(i);
        atomicAdd(&$self.state[1], 1u);
    }
    return v;
}
fn $self.total() -> u32 {
    let n = $count.b;
    return atomicLoad(&$self.state[1]) + n + $any.b(n - 1u);
}
";

fn paint() -> Component {
    component(
        vec![list("b"), list("size")],
        vec![list("out"), list("odd"), list("total")],
        vec![
            decl(
                "paint",
                Domain::Grid(frame_of(1)),
                vec![at(0, Access::AtAny), Read::State],
                vec![out(0, Out::One), Write::State, out(1, Out::Emit)],
            ),
            decl("total", Domain::Once, vec![Read::State, at(0, Access::AtAny)], vec![out(2, Out::One)]),
        ],
        |_| Box::new(Paint { base: 5, odd: 0 }),
        PAINT,
    )
}

/// A planted component in the native API only, with scalar code `code`.
fn native(inputs: Vec<Port>, outputs: Vec<Port>, mut functions: Vec<FnDecl>, new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static, code: &'static str) -> Component {
    for f in &mut functions {
        f.apis = vec![apis().0];
    }
    Component { code: vec![(apis().0, code)], ..component(inputs, outputs, functions, new, "") }
}

fn ramp() -> Component {
    let f = decl("ramp", Domain::Grid(frame_of(0)), vec![], vec![out(0, Out::One)]);
    native(vec![list("size")], vec![frame("v")], vec![f], |_| Box::new(planted::Ramp), planted::RAMP)
}

/// A planted component in both APIs, with scalar code `scalar` and wgsl code `wgsl`.
fn both(c: Component, wgsl: &'static str) -> Component {
    let mut c = c;
    for f in &mut c.functions {
        f.apis = vec![apis().0, apis().1];
    }
    c.code.push((apis().1, wgsl));
    c
}

const RAMP_GRID: &str = "
fn $self.ramp_grid(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return (px.x * 5u + 2u) % 53u;
}
";

fn ramp_grid() -> Component {
    let f = decl("ramp_grid", Domain::Grid(flat_of(0)), vec![], vec![out(0, Out::One)]);
    both(native(vec![list("size")], vec![list("v")], vec![f], |_| Box::new(planted::RampGrid), planted::RAMP_GRID), RAMP_GRID)
}

fn split_with(new: fn(&mr_core::Knobs) -> Box<dyn DynNode>) -> Component {
    native(
        vec![frame("v"), list("size")],
        vec![frame("lo"), frame("hi"), list("big")],
        vec![decl(
            "split",
            Domain::Grid(frame_of(1)),
            vec![at(0, Access::AtOwn)],
            vec![out(0, Out::One), out(1, Out::One), out(2, Out::Emit)],
        )],
        new,
        planted::SPLIT,
    )
}

/// Refuses one of the values `v` it reads at its own index (`planted::Picky`), its nodes'
/// calls counted in `calls`.
fn picky(calls: Arc<AtomicUsize>) -> Component {
    let f = decl("picky", Domain::Grid(frame_of(1)), vec![at(0, Access::AtOwn)], vec![out(0, Out::One)]);
    let new = move |_: &mr_core::Knobs| -> Box<dyn DynNode> { Box::new(planted::Picky(calls.clone())) };
    native(vec![frame("v"), list("size")], vec![frame("out")], vec![f], new, planted::PICKY)
}

fn split() -> Component {
    split_with(|_| Box::new(planted::Split { skew: 0 }))
}

fn skewed() -> Component {
    split_with(|_| Box::new(planted::Split { skew: 1 }))
}

fn tally() -> Component {
    native(
        vec![frame("v"), list("b"), list("size")],
        vec![frame("out"), list("odd"), list("total")],
        vec![
            decl(
                "tally",
                Domain::Grid(frame_of(2)),
                vec![at(0, Access::AtOwn), at(1, Access::AtAny), Read::State],
                vec![out(0, Out::One), Write::State, out(1, Out::Emit)],
            ),
            decl("total", Domain::Once, vec![Read::State], vec![out(2, Out::One)]),
        ],
        |_| Box::new(planted::Tally { base: 5, odd: 0 }),
        planted::TALLY,
    )
}

/// `tally` whose function takes its arguments in another order than its inputs (planted).
fn tally_swapped() -> Component {
    let mut c = tally();
    c.code = vec![(apis().0, planted::swapped::TALLY)];
    c
}

/// The table type's port (its open functions, in the native API).
fn table_port(name: &'static str) -> Port {
    Port::of::<planted::once::Value>(name).code(apis().0, planted::once::OPEN)
}

/// The provider of a table: an open function reading nothing.
fn table() -> Component {
    let f = decl("table", Domain::Open, vec![], vec![out(0, Out::Callable)]);
    native(vec![], vec![table_port("table")], vec![f], |_| Box::new(planted::once::Giver), planted::once::GIVE)
}

/// An open function of a list (read at any index) and the table it calls, giving a table: the
/// list's input first.
fn relay() -> Component {
    let f = decl("relay", Domain::Open, vec![at(0, Access::AtAny), at(1, Access::Calls)], vec![out(0, Out::Callable)]);
    native(vec![list("b"), table_port("table")], vec![table_port("out")], vec![f], |_| Box::new(planted::relay::Relay), planted::relay::GIVE)
}

/// `relay` whose function takes its arguments in another order than its inputs (planted).
fn relay_swapped() -> Component {
    let mut c = relay();
    c.code = vec![(apis().0, planted::relay::swapped::GIVE)];
    c
}

/// The caller of a table's open functions over once.
fn asker() -> Component {
    let f = decl("ask", Domain::Once, vec![at(0, Access::Calls)], vec![out(0, Out::One)]);
    native(vec![table_port("table")], vec![list("out")], vec![f], |_| Box::new(planted::once::Asker), planted::once::ASK)
}

/// The wgsl of `spread`; `SKEW` added to `u1` (a planted mismatch when not 0).
const SPREAD: &str = "
fn $self.spread(px: vec2<u32>, extent: vec2<u32>, v: u32) {
    let i = px.x;
    let count = extent.x;
    $scatter.u1(i, 0.0, v + $any.b(i % $count.b) + SKEW);
    $scatter.u2(count - 1u - i, 0.0, i + 1u);
    $scatter.near(i / 4u, f32(v), v + 1u);
}
";

fn spread() -> Component {
    both(spread_cpu(), {
        static CODE: OnceLock<String> = OnceLock::new();
        CODE.get_or_init(|| SPREAD.replace("SKEW", "0u"))
    })
}

fn spread_skewed() -> Component {
    both(spread_cpu(), {
        static CODE: OnceLock<String> = OnceLock::new();
        CODE.get_or_init(|| SPREAD.replace("SKEW", "1u"))
    })
}

fn spread_cpu() -> Component {
    native(
        vec![list("v"), list("b"), list("size")],
        vec![list("u1"), list("u2"), list("near")],
        vec![decl(
            "spread",
            Domain::Grid(flat_of(2)),
            vec![at(0, Access::AtOwn), at(1, Access::AtAny)],
            vec![
                out(0, Out::Scatter(Combine::Unique, flat_of(2))),
                out(1, Out::Scatter(Combine::Unique, flat_of(2))),
                out(2, Out::Scatter(Combine::Nearest, flat_of(2))),
            ],
        )],
        |_| Box::new(planted::Spread),
        planted::SPREAD,
    )
}

/// Items over `a`, each emitted on: items counted where they were emitted.
struct Hand;

impl DynNode for Hand {
    fn call(&mut self, _: usize, io: &mut Io) {
        let a = io.input::<Vec<u32>>(0).clone();
        io.put(0, a);
    }
}

const HAND: &str = "
fn $self.hand(i: u32, count: u32, area: vec2<u32>, a: u32) { $emit.v(a); }
";

fn hand() -> Component {
    let f = decl("hand", Domain::Items { input: 0 }, vec![at(0, Access::AtOwn)], vec![out(0, Out::Emit)]);
    component(vec![list("a")], vec![list("v")], vec![f], |_| Box::new(Hand), HAND)
}

/// The pixels (row by row) an item of value `v` covers: one or two of its own row of the
/// frame's 2-pixel blocks, none from the 96th value on.
fn covered(v: u32, extent: [u32; 2]) -> Vec<u32> {
    if v >= 96 {
        return vec![];
    }
    (0..1 + (v & 1)).map(|d| (v / 8) * extent[0] + (v % 8) * 2 + d).collect()
}

const COVER: &str = "
fn $self.draw_cover(i: u32, count: u32, area: vec2<u32>, v: u32) -> vec4<u32> {
    if (v >= 96u) { return vec4<u32>(0u); }
    let x = (v % 8u) * 2u;
    return vec4<u32>(x, v / 8u, x + 1u + (v & 1u), v / 8u + 1u);
}
";

/// Drawn over items `v`, `b` read at any index. At each covered pixel k: `u[k]` = 100 v +
/// b[k % |b|] + base (unique), 2k and 2k + 1 emitted into `odd`, and in the state the pixels
/// counted and v added. Once: `total` = 1000 sum + pixels.
struct Drawn {
    base: u32,
    pixels: u32,
    sum: u32,
}

impl DynNode for Drawn {
    fn call(&mut self, function: usize, io: &mut Io) {
        if function == 1 {
            io.put(2, vec![1000 * self.sum + self.pixels]);
            return;
        }
        let v: &Vec<u32> = io.input(0);
        let b: &Vec<u32> = io.input(1);
        let mut u = vec![0; (io.extent[0] * io.extent[1]) as usize];
        let mut odd = vec![];
        for &v in v {
            for k in covered(v, io.extent) {
                u[k as usize] = 100 * v + b[k as usize % b.len()] + self.base;
                odd.extend([2 * k, 2 * k + 1]);
                self.pixels += 1;
                self.sum += v;
            }
        }
        io.put(0, u);
        io.put(1, odd);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.base, self.pixels, self.sum]]
    }
}

const DRAWN: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.state: array<atomic<u32>>;
fn $self.draw_at(i: u32, count: u32, area: vec2<u32>, v: u32, px: vec2<u32>) {
    let k = px.y * area.x + px.x;
    $scatter.u(k, 0.0, 100u * v + $any.b(k % $count.b) + atomicLoad(&$self.state[0]));
    $emit.odd(2u * k);
    $emit.odd(2u * k + 1u);
    atomicAdd(&$self.state[1], 1u);
    atomicAdd(&$self.state[2], v);
}
fn $self.total() -> u32 {
    return 1000u * atomicLoad(&$self.state[2]) + atomicLoad(&$self.state[1]);
}
";

/// `COVER` followed by `at`, as code that lives as long as the program.
fn raster(at: &'static str) -> &'static str {
    Box::leak(format!("{COVER}{at}").into_boxed_str())
}

fn drawn() -> Component {
    component(
        vec![list("v"), list("b"), list("size")],
        vec![list("u"), list("odd"), list("total")],
        vec![
            decl(
                "draw",
                Domain::Items { input: 0 },
                vec![at(0, Access::AtOwn), at(1, Access::AtAny), Read::State],
                vec![out(0, Out::Scatter(Combine::Unique, frame_of(2))), Write::State, out(1, Out::Emit)],
            ),
            decl("total", Domain::Once, vec![Read::State], vec![out(2, Out::One)]),
        ],
        |_| Box::new(Drawn { base: 5, pixels: 0, sum: 0 }),
        raster(DRAWN),
    )
}

/// Drawn over items `v`. At each covered pixel k: `u[k]` = v + 1 (unique), and into
/// `near[k / 4]` the value v + 1 at distance v, nearest wins.
struct Near;

impl DynNode for Near {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let count = (io.extent[0] * io.extent[1]) as usize;
        let (mut u, mut near) = (vec![0; count], vec![0; count]);
        let mut best = vec![u32::MAX; count];
        for &v in v {
            for k in covered(v, io.extent) {
                u[k as usize] = v + 1;
                let j = k as usize / 4;
                if v < best[j] {
                    best[j] = v;
                    near[j] = v + 1;
                }
            }
        }
        io.put(0, u);
        io.put(1, near);
    }
}

const NEAR: &str = "
fn $self.draw_at(i: u32, count: u32, area: vec2<u32>, v: u32, px: vec2<u32>) {
    let k = px.y * area.x + px.x;
    $scatter.u(k, 0.0, v + 1u);
    $scatter.near(k / 4u, f32(v), v + 1u);
}
";

fn drawn_near_writing(more: Option<Write>) -> Component {
    let mut writes = vec![out(0, Out::Scatter(Combine::Unique, frame_of(1))), out(1, Out::Scatter(Combine::Nearest, frame_of(1)))];
    writes.extend(more);
    let f = decl("draw", Domain::Items { input: 0 }, vec![at(0, Access::AtOwn)], writes);
    component(vec![list("v"), list("size")], vec![list("u"), list("near")], vec![f], |_| Box::new(Near), raster(NEAR))
}

fn drawn_near() -> Component {
    drawn_near_writing(None)
}

fn drawn_near_state() -> Component {
    drawn_near_writing(Some(Write::State))
}

/// A drawn function writing `values` values at its own index.
fn drawn_values(values: usize) -> Component {
    let writes = (0..values).map(|p| out(p, Out::One)).collect();
    let f = decl("draw", Domain::Items { input: 0 }, vec![at(0, Access::AtOwn)], writes);
    let outputs = [list("x"), list("y")].into_iter().take(values).collect();
    let code = raster("fn $self.draw_at(i: u32, count: u32, area: vec2<u32>, v: u32, px: vec2<u32>) {}\n");
    component(vec![list("v"), list("size")], outputs, vec![f], |_| Box::new(Hand), code)
}

fn drawn_one() -> Component {
    drawn_values(1)
}

fn drawn_two() -> Component {
    drawn_values(2)
}

/// A once function stating a read at its own index, which it does not have.
fn once_own() -> Component {
    let f = decl("total", Domain::Once, vec![at(0, Access::AtOwn)], vec![out(0, Out::One)]);
    component(vec![list("v")], vec![list("total")], vec![f], |_| Box::new(Hand), "fn $self.total() {}\n")
}

/// In bands of 64 calls: over the items of `c` (read at any index) `sums[i]` = the sum of
/// `c` over the items of its band up to `i`; over a grid (`grid`), `b` read at any index, of
/// b[i % |b|] + i over the band's indices up to `i` (row by row). The band's running sum.
struct Bands {
    grid: bool,
}

impl DynNode for Bands {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: Vec<u32> = if self.grid {
            assert_eq!(io.count() as u32, io.extent[0] * io.extent[1], "a band is never split");
            let b: &Vec<u32> = io.input(0);
            (0..io.extent[0] * io.extent[1]).map(|i| b[i as usize % b.len()] + i).collect()
        } else {
            io.input::<Vec<u32>>(0).clone()
        };
        let sums = v.chunks(64).flat_map(|band| band.iter().scan(0, |s, &x| {
            *s += x;
            Some(*s)
        }));
        io.put(0, sums.collect::<Vec<u32>>());
    }
}

/// The wgsl of the bands: each call puts its value in the band's room, waits for the band, and
/// sums the room up to its own place.
const BANDS: &str = "
var<workgroup> $self.room: array<u32, 64>;
fn $self.summed(l: u32) -> u32 {
    workgroupBarrier();
    var s = 0u;
    for (var k = 0u; k <= l; k++) { s += $self.room[k]; }
    return s;
}
fn $self.sums(i: u32, count: u32, area: vec2<u32>) -> u32 {
    $self.room[i % 64u] = $any.c(i);
    return $self.summed(i % 64u);
}
";

const BANDS_GRID: &str = "
var<workgroup> $self.room: array<u32, 64>;
fn $self.sums(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    let i = px.y * extent.x + px.x;
    $self.room[i % 64u] = $any.b(i % $count.b) + i;
    workgroupBarrier();
    var s = 0u;
    for (var k = 0u; k <= i % 64u; k++) { s += $self.room[k]; }
    return s;
}
";

/// The function `sums` in bands of `band` over `domain`, reading input 0 as `how`.
fn banded(domain: Domain, how: Access, band: u32) -> FnDecl {
    FnDecl { band, ..decl("sums", domain, vec![at(0, how)], vec![out(0, Out::One)]) }
}

/// [`Bands`] over the items of `c`, in bands of `band`, `c` read as `how`.
fn bands_with(how: Access, band: u32) -> Component {
    let f = banded(Domain::Items { input: 0 }, how, band);
    component(vec![list("c")], vec![list("sums")], vec![f], |_| Box::new(Bands { grid: false }), BANDS)
}

fn bands() -> Component {
    bands_with(Access::AtAny, 64)
}

/// [`Bands`] over a grid of `extent`, the frame or the flat one.
fn bands_over(extent: Extent) -> Component {
    let f = banded(Domain::Grid(extent), Access::AtAny, 64);
    component(vec![list("b"), list("size")], vec![list("sums")], vec![f], |_| Box::new(Bands { grid: true }), BANDS_GRID)
}

/// Facts a band cannot have, each refused by name: no call, a once function, a read at its own
/// index, more calls than wgsl's band, a dynamic form made by the system.
fn bands_none() -> Component {
    bands_with(Access::AtAny, 0)
}

fn bands_once() -> Component {
    let mut c = bands();
    c.functions[0].domain = Domain::Once;
    c
}

fn bands_own() -> Component {
    bands_with(Access::AtOwn, 64)
}

fn bands_wide() -> Component {
    bands_with(Access::AtAny, 512)
}

fn bands_made() -> Component {
    fn made(_: &mut dyn DynNode, _: &mut Io<'_>) -> bool {
        unreachable!("refused before it runs")
    }
    let mut c = bands();
    c.functions[0].dynamic = Some(made);
    c
}

/// Bands drawn in the raster form, which runs per pixel an item covers.
fn bands_drawn() -> Component {
    let f = FnDecl {
        band: 64,
        ..decl("draw", Domain::Items { input: 0 }, vec![at(0, Access::AtAny)], vec![out(0, Out::Scatter(Combine::Unique, frame_of(1)))])
    };
    let at = "fn $self.draw_at(i: u32, count: u32, area: vec2<u32>, px: vec2<u32>) {}\n";
    component(vec![list("v"), list("size")], vec![list("u")], vec![f], |_| Box::new(Hand), raster(at))
}

fn library() -> mr_core::Library {
    let mut lib = mr_parts::library();
    lib.components_mut().extend([
        ("seed", mr_core::component_maker(seed)),
        ("gather", mr_core::component_maker(gather)),
        ("scatters", mr_core::component_maker(scatters)),
        ("paint", mr_core::component_maker(paint)),
        ("ramp", mr_core::component_maker(ramp)),
        ("ramp_grid", mr_core::component_maker(ramp_grid)),
        ("split", mr_core::component_maker(split)),
        ("picky", mr_core::component_maker(|| picky(Arc::default()))),
        ("skewed", mr_core::component_maker(skewed)),
        ("tally", mr_core::component_maker(tally)),
        ("tally_swapped", mr_core::component_maker(tally_swapped)),
        ("table", mr_core::component_maker(table)),
        ("relay", mr_core::component_maker(relay)),
        ("relay_swapped", mr_core::component_maker(relay_swapped)),
        ("asker", mr_core::component_maker(asker)),
        ("spread", mr_core::component_maker(spread)),
        ("spread_skewed", mr_core::component_maker(spread_skewed)),
        ("hand", mr_core::component_maker(hand)),
        ("drawn", mr_core::component_maker(drawn)),
        ("drawn_near", mr_core::component_maker(drawn_near)),
        ("drawn_near_state", mr_core::component_maker(drawn_near_state)),
        ("drawn_one", mr_core::component_maker(drawn_one)),
        ("drawn_two", mr_core::component_maker(drawn_two)),
        ("once_own", mr_core::component_maker(once_own)),
        ("bands", mr_core::component_maker(bands)),
        ("bands_grid", mr_core::component_maker(|| bands_over(frame_of(1)))),
        ("bands_flat", mr_core::component_maker(|| bands_over(flat_of(1)))),
        ("bands_none", mr_core::component_maker(bands_none)),
        ("bands_once", mr_core::component_maker(bands_once)),
        ("bands_own", mr_core::component_maker(bands_own)),
        ("bands_wide", mr_core::component_maker(bands_wide)),
        ("bands_made", mr_core::component_maker(bands_made)),
        ("bands_drawn", mr_core::component_maker(bands_drawn)),
    ]);
    lib
}

fn structure(gpu: bool, gathered: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let seed = s.node("seed").named("s");
        let part = |component: &str, name: &str| placed(s.node(component).named(name), gpu);
        let (g, c, p) = (part("gather", "g"), part("scatters", "c"), part("paint", "p"));
        g.read("a", seed.out("a"));
        c.read("b", seed.out("b"));
        p.read("b", seed.out("b"));
        c.read("size", seed.out("size"));
        p.read("size", seed.out("size"));
        if gathered {
            g.read("b", seed.out("b"));
        }
        for (name, node, port) in [
            ("out", g, "out"),
            ("twice", g, "twice"),
            ("big", g, "big"),
            ("u1", c, "u1"),
            ("u2", c, "u2"),
            ("near", c, "near"),
            ("painted", p, "out"),
            ("odd", p, "odd"),
            ("total", p, "total"),
        ] {
            s.output(node.out(port)).named(name);
        }
    })
}

/// Every output of one frame, emitted ones sorted (they land in any order).
fn outputs(p: &mut Program) -> Vec<(String, Vec<u32>)> {
    let mut got: Vec<(String, Vec<u32>)> = mr_testing::words(p.next_stored().unwrap_or_else(|f| panic!("{f}")));
    for (n, w) in &mut got {
        if ["big", "odd", "sbig", "todd"].contains(&n.as_str()) {
            w.sort();
        }
    }
    got.sort();
    got
}

#[test]
fn every_shape_runs_in_wgsl_as_on_the_cpu() {
    let lib = library();
    for gathered in [true, false] {
        let cpu = outputs(&mut Program::compile(&structure(false, gathered), &lib).unwrap_or_else(|e| panic!("{e:?}")));
        assert_eq!(cpu.len(), 9);
        let total = &cpu.iter().find(|(n, _)| n == "total").unwrap().1;
        assert!(total[0] > B as u32, "some pixels odd: {total:?}");
        let made = Program::compile_with(&structure(true, gathered), &lib, Options::default());
        let mut gpu = match made {
            Err(e) if unopened(&e) => {
                eprintln!("no GPU: skipped");
                return;
            }
            made => made.unwrap_or_else(|e| panic!("{e:?}")),
        };
        let gpu = outputs(&mut gpu);
        for ((n, c), (_, g)) in cpu.iter().zip(&gpu) {
            assert_eq!(c, g, "{n} (b gathered: {gathered})");
        }
        assert_eq!(cpu, gpu);
    }
}

/// The readers fed through pure writers over the same grid, the edges from the writers marked
/// `fuse`, else `apart`; the frame reader writing several values is `split` (or another of its
/// shape), the one gathering over the frame `tally`.
fn fused_structure(fuse: bool, split: &str, tally: &str) -> BuiltStructure {
    built(|s| {
        let (seed, r, rg) = (s.node("seed").named("s"), s.node("ramp").named("r"), s.node("ramp_grid").named("rg"));
        let (sp, t, d) = (s.node(split).named("sp"), s.node(tally).named("t"), s.node("spread").named("d"));
        for (writer, reader) in [(r, sp), (r, t), (rg, d)] {
            let edge = reader.read("v", writer.out("v"));
            if fuse { edge.fuse() } else { edge.apart() };
        }
        t.read("b", seed.out("b"));
        d.read("b", seed.out("b"));
        for node in [r, rg, sp, t, d] {
            node.read("size", seed.out("size"));
        }
        for (name, node, port) in [
            ("lo", sp, "lo"),
            ("hi", sp, "hi"),
            ("sbig", sp, "big"),
            ("tout", t, "out"),
            ("todd", t, "odd"),
            ("total", t, "total"),
            ("u1", d, "u1"),
            ("u2", d, "u2"),
            ("near", d, "near"),
        ] {
            s.output(node.out(port)).named(name);
        }
    })
}

/// Two frames of `g` fused (built before the first frame) against `g` with every edge apart:
/// equal, or the first output that differs.
fn fused_against_apart(lib: &mr_core::Library, split: &str) -> Result<(), String> {
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    let mut fused = Program::compile_with(&fused_structure(true, split, "tally"), lib, wait).unwrap_or_else(|e| panic!("{e:?}"));
    let marked: Vec<&EdgeHow> = fused.edges().iter().filter(|e| ["r.v", "rg.v"].iter().any(|w| e.edge.starts_with(w))).map(|e| &e.how).collect();
    assert_eq!(marked, [&EdgeHow::Fused; 3], "{:?}", fused.edges());
    let mut built: Vec<&str> = fused.builds().iter().map(|b| b.function.as_str()).collect();
    built.sort();
    assert_eq!(built, ["d.spread", "sp.split", "t.tally"]);
    let mut apart = Program::compile(&fused_structure(false, split, "tally"), lib).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(apart.builds().is_empty());
    for frame in 0..2 {
        let (f, a) = (outputs(&mut fused), outputs(&mut apart));
        assert_eq!(f.len(), 9);
        if let Some(((n, x), (_, y))) = f.iter().zip(&a).find(|(x, y)| x != y) {
            return Err(format!("frame {frame}: `{n}` fused {x:?}, apart {y:?}"));
        }
    }
    Ok(())
}

#[test]
fn every_reader_of_a_fused_writer_builds_as_it_runs_apart() {
    let lib = library();
    fused_against_apart(&lib, "split").unwrap();
    // A planted mismatch: the element function of `skewed` differs from its node's object.
    let err = fused_against_apart(&lib, "skewed").expect_err("the mismatch is caught");
    assert!(err.contains("`lo`"), "{err}");
    // Built in the background: compared with the dynamic form on one frame, then swapped in.
    let options = Options { swap_checks: 1, ..Options::default() };
    let mut p = Program::compile_with(&fused_structure(true, "split", "tally"), &lib, options).unwrap();
    outputs(&mut p);
    p.finish_builds();
    assert!(p.build_failures().is_empty(), "{:?}", p.build_failures());
    outputs(&mut p);
    outputs(&mut p);
    let checks: Vec<_> = p.swap_checks().iter().map(|c| (c.function.as_str(), c.equal.clone())).collect();
    // `t.tally` writes state: compared from a copy of the state it started with.
    for f in ["sp.split", "d.spread", "t.tally"] {
        assert!(checks.contains(&(f, Ok(1.0))), "{f}: {checks:?}");
    }
    // Built before the first frame: the dynamic form runs beside on the first frame, the
    // state-writing reader among the compared; the planted mismatch shown as different, the
    // program running on.
    for (split, differs) in [("split", false), ("skewed", true)] {
        let options = Options { builds: Builds::Wait, ..Options::default() };
        let mut p = Program::compile_with(&fused_structure(true, split, "tally"), &lib, options).unwrap();
        outputs(&mut p);
        outputs(&mut p);
        let checks: Vec<_> = p.swap_checks().iter().map(|c| (c.function.clone(), c.runs, c.equal.clone())).collect();
        assert_eq!(checks.len(), 3, "{checks:?}");
        for (f, frames, equal) in checks {
            assert_eq!(frames, 1, "{f}");
            match equal {
                Ok(e) if differs && f == "sp.split" => assert!(e < 1.0, "{f}: {e}"),
                Ok(e) => assert_eq!(e, 1.0, "{f}"),
                Err(why) => panic!("{f} not compared: {why}"),
            }
        }
    }
}

/// A pure writer's reader refusing a value it reads, the edge marked `fuse` (its function
/// built by the scalar API, no swap check running its own object beside) and `apart`: the frame
/// fails alike, naming the reader's calls and the reason as `refused: REASON`, and so does
/// every later frame.
#[test]
fn a_refusal_inside_a_fused_build_fails_the_frame_as_apart() {
    let calls = Arc::<AtomicUsize>::default();
    let mut lib = library();
    let counted = calls.clone();
    lib.components_mut().retain(|(n, _)| *n != "picky");
    lib.components_mut().push(("picky", mr_core::component_maker(move || picky(counted.clone()))));
    let structure = |mark: &str| {
        built(|s| {
            let (seed, r, k) = (s.node("seed").named("s"), s.node("ramp").named("r"), s.node("picky").named("k"));
            let edge = k.read("v", r.out("v"));
            if mark == "fuse" { edge.fuse() } else { edge.apart() };
            r.read("size", seed.out("size"));
            k.read("size", seed.out("size"));
            s.output(k.out("out")).named("o");
        })
    };
    let mut seen = vec![];
    for mark in ["fuse", "apart"] {
        let options = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
        let mut p = Program::compile_with(&structure(mark), &lib, options).unwrap_or_else(|e| panic!("{e:?}"));
        let built: Vec<&str> = p.builds().iter().map(|b| b.function.as_str()).collect();
        assert_eq!(built, if mark == "fuse" { vec!["k.picky"] } else { vec![] }, "{mark}");
        let before = calls.load(Ordering::SeqCst);
        let failure = p.next_stored().map(|_| ()).expect_err("the refused value gave a frame");
        // Fused, the node's own object never ran: the refusal came from the build.
        let ran = calls.load(Ordering::SeqCst) > before;
        assert_eq!(ran, mark == "apart", "{mark}: the node's own object ran: {ran}");
        assert_eq!(failure.reason, format!("refused: {} is not taken", planted::PICKY_REFUSES), "{mark}");
        let again = p.next_stored().map(|_| ()).expect_err("a later frame of a failed program");
        assert_eq!(again, failure, "{mark}: a later frame");
        seen.push(failure);
    }
    assert_eq!(seen[0], seen[1], "fused and apart");
}

/// The grid reader `spread` (or another of its shape) fed by the pure grid writer, the edge
/// marked `mark`, both in unit `gpu` if `gpu`.
fn grid_structure(gpu: bool, mark: &str, spread: &str) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let seed = s.node("seed").named("s");
        let rg = placed(s.node("ramp_grid").named("rg"), gpu);
        let d = placed(s.node(spread).named("d"), gpu);
        let edge = d.read("v", rg.out("v"));
        if mark == "fuse" { edge.fuse() } else { edge.apart() };
        d.read("b", seed.out("b"));
        rg.read("size", seed.out("size"));
        d.read("size", seed.out("size"));
        for port in ["u1", "u2", "near"] {
            s.output(d.out(port)).named(port);
        }
    })
}

#[test]
fn a_grid_reader_of_a_fused_writer_runs_in_wgsl_as_apart_and_on_the_cpu() {
    let lib = library();
    let cpu = outputs(&mut Program::compile(&grid_structure(false, "apart", "spread"), &lib).unwrap_or_else(|e| panic!("{e:?}")));
    let gpu = |mark: &str, spread: &str| mr_testing::made(&grid_structure(true, mark, spread), &lib, Options::default());
    let Some(mut fused) = gpu("fuse", "spread") else {
        eprintln!("no GPU: skipped");
        return;
    };
    let edge = fused.edges().iter().find(|e| e.edge.starts_with("rg.v")).unwrap();
    assert_eq!(edge.how, EdgeHow::Fused, "{:?}", fused.edges());
    let mut apart = gpu("apart", "spread").unwrap();
    for _ in 0..2 {
        let (f, a) = (outputs(&mut fused), outputs(&mut apart));
        assert_eq!(f, a, "fused against apart");
        assert_eq!(f, cpu, "the GPU against the CPU");
    }
    // A planted mismatch: the skewed wgsl differs from the node's own object.
    let skewed = outputs(&mut gpu("fuse", "spread_skewed").unwrap());
    let differs: Vec<&str> = skewed.iter().zip(&cpu).filter(|(g, c)| g != c).map(|(g, _)| g.0.as_str()).collect();
    assert_eq!(differs, ["u1"]);
}

/// The drawn functions over the seed's `a`, handed on as emitted items if `counted`, both in
/// unit `gpu` if `gpu`.
fn drawn_structure(gpu: bool, counted: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let seed = s.node("seed").named("s");
        let items = if counted {
            let h = placed(s.node("hand").named("h"), gpu);
            h.read("a", seed.out("a"));
            h.out("v")
        } else {
            seed.out("a")
        };
        let d = placed(s.node("drawn").named("d"), gpu);
        let n = placed(s.node("drawn_near").named("n"), gpu);
        d.read("v", items.clone());
        n.read("v", items);
        d.read("b", seed.out("b"));
        d.read("size", seed.out("size"));
        n.read("size", seed.out("size"));
        for port in ["u", "odd", "total"] {
            s.output(d.out(port)).named(port);
        }
        s.output(n.out("u")).named("nu");
        s.output(n.out("near")).named("near");
    })
}

#[test]
fn drawn_functions_write_on_the_rasteriser_as_on_the_cpu() {
    let lib = library();
    for counted in [false, true] {
        let mut cpu = Program::compile(&drawn_structure(false, counted), &lib).unwrap_or_else(|e| panic!("{e:?}"));
        let mut gpu = match Program::compile(&drawn_structure(true, counted), &lib) {
            Err(e) if unopened(&e) => {
                eprintln!("no GPU: skipped");
                return;
            }
            made => made.unwrap_or_else(|e| panic!("{e:?}")),
        };
        for frame in 0..2 {
            let (c, g) = (outputs(&mut cpu), outputs(&mut gpu));
            assert_eq!(c.len(), 5);
            let of = |n: &str| &c.iter().find(|o| o.0 == n).unwrap().1;
            // More items than the first room, some pixels nothing covers, nearer items winning.
            assert!(of("odd").len() > 64, "{}", of("odd").len());
            assert!(of("u").contains(&0) && of("total")[0] > 0 && of("near") != of("nu"));
            for ((n, x), (_, y)) in c.iter().zip(&g) {
                assert_eq!(x, y, "frame {frame}, {n} (counted: {counted})");
            }
            assert_eq!(c, g);
        }
    }
}

#[test]
fn what_a_drawn_function_cannot_write_is_refused() {
    let lib = library();
    // A nearest-wins scatter beside other writes in wgsl, which runs such a function several
    // times per call (its stated fact), is a wrong declaration, refused for the node.
    for (component, at, says) in [
        ("drawn_one", "d.draw", "no implementation in wgsl: its code is in the raster form"),
        ("drawn_two", "d.draw", "no implementation in wgsl: its code is in the raster form"),
        (
            "drawn_near_state",
            "d",
            "component `drawn_near_state` declares itself wrongly: `draw` scatters into `near` with Nearest in `wgsl`, which runs such a function several times per call, so it writes nothing but scatters; it writes its state too",
        ),
    ] {
        let g = built(|s| {
            let gpu = s.unit(&["gpu"]);
            let (seed, d) = (s.node("seed").named("s"), s.node(component).named("d").within(gpu));
            d.read("v", seed.out("a"));
            d.read("size", seed.out("size"));
        });
        let e = match Program::compile(&g, &lib) {
            Err(e) if unopened(&e) => {
                eprintln!("no GPU: skipped");
                return;
            }
            made => made.err().unwrap_or_else(|| panic!("{component} compiled")),
        };
        println!("{component}: {}", e[0]);
        assert!(e.len() == 1 && e[0].at == at && e[0].reason.starts_with(says), "{component}: {e:?}");
    }
}

#[test]
fn a_once_function_reading_at_its_own_index_mismatches_its_facts() {
    let lib = library();
    let refused = [false, true].map(|gpu| {
        let g = built(|s| {
            let gpu = gpu.then(|| s.unit(&["gpu"]));
            let (seed, d) = (s.node("seed").named("s"), placed(s.node("once_own").named("d"), gpu));
            d.read("v", seed.out("a"));
        });
        let e = Program::compile(&g, &lib).err().expect("once_own compiled");
        println!("{}", e[0]);
        assert_eq!(e[0].at, "d");
        assert!(
            e[0].reason.contains("mismatch of facts: `total` runs once a run and has no index, but states it reads input `v` at its own index"),
            "{e:?}"
        );
        e[0].reason.clone()
    });
    assert_eq!(refused[0], refused[1], "alike in every API");
}

/// A function taking its arguments in another order than its inputs is named by the type check
/// of every scalar function's build (unfused, none made): the planted `tally_swapped` is, its
/// sibling `tally` and the others of the structure are not.
#[test]
fn a_scalar_function_with_swapped_arguments_is_named() {
    let lib = library();
    let structure = fused_structure(false, "split", "tally_swapped");
    let backend = mr_testing::fusing_backend(&lib).expect("a native API that fuses");
    let program = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let (mut units, mut left) = (vec![], vec![]);
    for node in ["t", "sp", "d"] {
        let (made, not) = backend.sources_of(program.plan(), node);
        units.extend(made);
        left.extend(not);
    }
    assert!(units.iter().any(|(n, _)| n == "t.tally") && units.len() >= 3, "{left:?}");
    let failed = backend.type_checked(&units);
    let names: Vec<&str> = failed.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["t.tally"], "{failed:?}");
}

/// An open function taking its arguments in another order than its inputs is named by the type
/// check of the fused structure's builds, inside the build of its caller (`a.ask`): the same
/// structure with the ordinary `relay` checks, and the swapped one does not.
#[test]
fn an_open_function_with_swapped_arguments_is_named_inside_its_caller() {
    let lib = library();
    let backend = mr_testing::fusing_backend(&lib).expect("a native API that fuses");
    let checked = |relay: &str| {
        let structure = built(|s| {
            let (seed, t) = (s.node("seed").named("s"), s.node("table").named("t"));
            let (r, a) = (s.node(relay).named("r"), s.node("asker").named("a"));
            r.read("b", seed.out("b"));
            r.read("table", t.out("table"));
            a.read("table", r.out("out"));
            s.output(a.out("out")).named("ask");
        });
        let mut program = Program::compile_with(&structure, &lib, Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
        let plan = program.fused_plan();
        program.finish_builds();
        let units: Vec<(String, String)> = ["s", "t", "r", "a"].iter().flat_map(|n| backend.sources_of(&plan, n).0).collect();
        assert!(units.iter().any(|(n, text)| n == "a.ask" && text.contains("relay(")), "{units:?}");
        backend.type_checked(&units).into_iter().map(|(n, _)| n).collect::<Vec<_>>()
    };
    assert_eq!(checked("relay"), Vec::<String>::new());
    assert_eq!(checked("relay_swapped"), ["a.ask"]);
}

/// The bands over items and over the frame, on the CPU or the GPU.
fn bands_structure(gpu: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let seed = s.node("seed").named("s");
        let (i, g) = (placed(s.node("bands").named("i"), gpu), placed(s.node("bands_grid").named("g"), gpu));
        i.read("c", seed.out("c"));
        g.read("b", seed.out("b"));
        g.read("size", seed.out("size"));
        s.output(i.out("sums")).named("items");
        s.output(g.out("sums")).named("grid");
    })
}

/// Calls in bands of 64 sharing room and waiting for each other (a running sum within each
/// band: over 150 items, two whole bands and a part; over the frame of 16 by 12, three bands of
/// four rows each) give in wgsl, one workgroup a band, what their node's own code gives on the
/// CPU, word for word.
#[test]
fn calls_in_bands_run_in_wgsl_as_on_the_cpu() {
    let lib = library();
    let cpu = outputs(&mut Program::compile(&bands_structure(false), &lib).unwrap_or_else(|e| panic!("{e:?}")));
    let items = &cpu.iter().find(|(n, _)| n == "items").expect("items").1;
    assert_eq!(items.len(), C);
    assert!(items[64] < items[63] && items[128] < items[127], "each band sums its own: {items:?}");
    assert_eq!(cpu.iter().find(|(n, _)| n == "grid").expect("grid").1.len(), (SCREEN[0] * SCREEN[1]) as usize);
    let made = Program::compile_with(&bands_structure(true), &lib, Options::default());
    let mut gpu = match made {
        Err(e) if unopened(&e) => {
            eprintln!("no GPU: skipped");
            return;
        }
        made => made.unwrap_or_else(|e| panic!("{e:?}")),
    };
    assert_eq!(cpu, outputs(&mut gpu));
}

/// What a band cannot be is refused before code, naming why: a band of no call, one over a
/// function run once, one reading at its own index, one wider than wgsl's, one whose dynamic
/// form the system would make call by call; a writer in bands fused into its reader, a node in
/// bands put on a work group, and in wgsl a band in the raster form.
#[test]
fn what_a_band_cannot_be_is_refused_by_name() {
    let lib = library();
    let wgsl = apis().1;
    let wide = format!("`sums` runs its calls in bands of 512, and API `{wgsl}` runs bands of at most 256");
    for (component, says) in [
        ("bands_none", "mismatch of facts: `sums` runs its calls in bands of 0 calls"),
        ("bands_once", "mismatch of facts: `sums` runs its calls in bands of 64, and is over Once"),
        ("bands_own", "mismatch of facts: `sums` runs its calls in bands of 64 and reads input `c` at its own index"),
        ("bands_wide", wide.as_str()),
        ("bands_made", "mismatch of facts: `sums` runs its calls in bands of 64, and its dynamic form is made by the system"),
    ] {
        let g = built(|s| {
            let seed = s.node("seed").named("s");
            s.node(component).named("d").read("c", seed.out("c"));
        });
        let e = Program::compile(&g, &lib).err().unwrap_or_else(|| panic!("{component} compiled"));
        println!("{component}: {}", e[0]);
        assert!(e.iter().any(|e| e.at == "d" && e.reason.contains(says)), "{component}: {e:?}");
    }
    let fused = built(|s| {
        let seed = s.node("seed").named("s");
        let (w, d) = (s.node("bands_flat").named("w"), s.node("spread").named("d"));
        w.read("b", seed.out("b"));
        w.read("size", seed.out("size"));
        d.read("v", w.out("sums")).fuse();
        d.read("b", seed.out("b"));
        d.read("size", seed.out("size"));
        s.output(d.out("u1")).named("u1");
    });
    let e = Program::compile(&fused, &lib).err().expect("a band fused into its reader");
    println!("fused: {}", e[0]);
    let why = "the writer `w.sums` runs its calls in bands of 64, which wait for each other";
    assert!(e.iter().any(|e| e.reason.contains(why)), "{e:?}");
    let grouped = built(|s| {
        let seed = s.node("seed").named("s");
        let group = s.work_group(&[s.unit(&["cpu"]), s.unit(&["cpu"])]);
        let d = s.node("bands").named("d").within(group);
        d.read("c", seed.out("c"));
        s.output(d.out("sums")).named("o");
    });
    let said: Vec<String> = Program::refused(&grouped, &lib, Options::default()).iter().map(|e| e.to_string()).collect();
    let why = "is put on a work group, and `sums` runs its calls in bands of 64, which share room";
    assert!(said.iter().any(|r| r.contains(why)), "{said:?}");
    let drawn = built(|s| {
        let gpu = s.unit(&["gpu"]);
        let (seed, d) = (s.node("seed").named("s"), s.node("bands_drawn").named("d").within(gpu));
        d.read("v", seed.out("c"));
        d.read("size", seed.out("size"));
    });
    let e = match Program::compile(&drawn, &lib) {
        Err(e) if unopened(&e) => {
            eprintln!("no GPU: skipped");
            return;
        }
        made => made.err().expect("a band in the raster form compiled"),
    };
    println!("drawn: {}", e[0]);
    let why = "no implementation in wgsl: its code is in the raster form, which runs once per pixel an item covers, and it runs its calls in bands";
    assert!(e.iter().any(|e| e.reason.starts_with(why)), "{e:?}");
}
