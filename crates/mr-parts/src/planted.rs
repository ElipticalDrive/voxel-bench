//! Shapes planted by this crate's tests (`tests/shapes.rs`, `tests/rounds.rs`), compiled into the library only
//! with the feature `planted` (the crate's own tests turn it on), so that code the scalar API
//! builds can call them as it calls parts' code; and a time limit of a test ([`within`]). Not
//! parts: no directory, in no list of the library; the tests declare the components around these
//! node objects.
// The scalar convention passes the carried value (`&Vec<u32>`) and one argument per read and write.
#![allow(clippy::ptr_arg, clippy::too_many_arguments)]

use std::sync::{OnceLock, mpsc};
use std::time::Duration;

use mr_core::{ApiType, DynNode, Io, Port, Stored, Value};

/// Runs `test` on a thread of its own and fails with what it fails with, or, where it takes
/// longer than `limit`, at that: a wait within one of its frames that no check between two frames
/// ends. Then, its thread left where it waits, `free` lets go of whatever the test holds back,
/// as when it ends.
pub fn within(limit: Duration, free: impl FnOnce(), test: impl FnOnce() + Send + 'static) {
    let (ended, end) = mpsc::channel::<()>();
    // Named as the test's thread, so what is said of it names the test.
    let name = std::thread::current().name().unwrap_or("").to_string();
    let thread = std::thread::Builder::new().name(name).spawn(move || {
        // Dropped once the test ended, however it did.
        let _ended = ended;
        test();
    });
    let thread = thread.expect("a thread for the test");
    let late = end.recv_timeout(limit) == Err(mpsc::RecvTimeoutError::Timeout);
    free();
    assert!(!late, "the test still waits after {limit:?}");
    if let Err(panic) = thread.join() {
        std::panic::resume_unwind(panic);
    }
}

/// The planted flat grid stated from a size's words (width, height): one row of one index per
/// pixel.
pub static FLAT: mr_core::Shape = mr_core::Shape::new(|words| {
    match words {
        [w, h, ..] => [w * h, 1],
        _ => [0, 1],
    }
});

/// The planted frame stated from a size's words: one index per pixel, row by row.
pub static FRAME: mr_core::Shape = mr_core::Shape::new(|words| {
    match words {
        [w, h, ..] => [*w, *h],
        _ => [0, 0],
    }
});

/// The number of indices of a grid of `extent`.
fn count(extent: [u32; 2]) -> usize {
    extent[0] as usize * extent[1] as usize
}

/// Scalar code of a list of `u32` over a grid or of items (`Vec<u32>`, indexed by `i`).
pub mod grid {
    pub const CODE: &str = concat!(module_path!(), "::{at, collect, scattered}");

    #[inline]
    pub fn at(v: &Vec<u32>, i: usize) -> &u32 {
        &v[i]
    }

    #[inline]
    pub fn collect(list: Vec<u32>) -> Vec<u32> {
        list
    }

    #[inline]
    pub fn scattered(extent: [u32; 2], mut f: impl FnMut(u32) -> Option<u32>) -> Vec<u32> {
        (0..super::count(extent) as u32).map(|k| f(k).unwrap_or(0)).collect()
    }
}

/// A port of a list of words, one `u32` per element, in the APIs `native` (its scalar code
/// [`grid`]'s) and `device`.
pub fn list(name: &'static str, (native, device): (&'static str, &'static str)) -> Port {
    static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
    let upload = |v: &Value| v.downcast_ref::<Vec<u32>>().expect("a list").clone();
    let download = |w: &[u32], _: Option<Value>, _: u32| -> Value { Box::new(w.to_vec()) };
    Port::of::<Vec<u32>>(name)
        .stored(Stored {
            types: TYPES.get_or_init(|| [ApiType { api: device, name: "u32", decls: "" }]),
            ..Stored::new(1, upload, download)
        })
        .code(native, grid::CODE)
}

/// A division of a [`list`] into shares ([`divided`]).
pub trait Division: 'static {
    /// [`mr_core::Split::NAME`].
    const NAME: &'static str;
    /// [`mr_core::Split::shares`].
    fn shares(extent: [u32; 2], members: usize) -> Vec<mr_core::Cells>;
}

/// Of n members, each every n-th cell: no two cells of a share touch.
pub struct EveryNth;

impl Division for EveryNth {
    const NAME: &'static str = "every n-th";
    fn shares([w, h]: [u32; 2], members: usize) -> Vec<mr_core::Cells> {
        (0..members).map(|k| mr_core::Cells::new((k as u32..w * h).step_by(members).map(|i| i..i + 1))).collect()
    }
}

/// How a list divides as `D` says, a piece reading any distance into its neighbours.
struct By<D>(std::marker::PhantomData<D>);

impl<D: Division> mr_core::Split for By<D> {
    const NAME: &'static str = D::NAME;
    type Value = Vec<u32>;
    type Piece = Vec<u32>;
    const REACH: mr_core::Across = mr_core::Across::Anywhere;
    fn count(v: &Vec<u32>) -> usize {
        v.len()
    }
    fn shares(extent: [u32; 2], members: usize) -> Vec<mr_core::Cells> {
        D::shares(extent, members)
    }
    fn piece(v: &Vec<u32>, cells: &mr_core::Cells) -> Vec<u32> {
        cells.of(v, 1).flatten().copied().collect()
    }
    fn join(pieces: Vec<(mr_core::Cells, Vec<u32>)>, _: Option<Vec<u32>>) -> Vec<u32> {
        mr_core::split::joined(pieces, 1)
    }
}

/// `port`, a [`list`], dividing as `D` says too.
pub fn divided<D: Division>(port: Port) -> Port {
    port.splits::<By<D>>()
}

/// Scalar code of a list of `u32` over a grid, row by row (read at its own index, and written).
pub mod frame {
    pub const CODE: &str = concat!(module_path!(), "::{at, collect}");

    #[inline]
    pub fn at(v: &Vec<u32>, i: usize) -> &u32 {
        &v[i]
    }

    #[inline]
    pub fn collect(list: Vec<u32>) -> Vec<u32> {
        list
    }
}

/// Pure, over the frame: `v` = (7 i + 3) % 61 at pixel index i.
pub struct Ramp;

pub const RAMP: &str = concat!(module_path!(), "::{ramp}");

#[inline]
pub fn ramp(_: &Ramp, px: [u32; 2], extent: [u32; 2]) -> u32 {
    ((px[1] * extent[0] + px[0]) * 7 + 3) % 61
}

impl DynNode for Ramp {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: Vec<u32> = io.indices().map(|i| (i * 7 + 3) % 61).collect();
        io.put(0, v);
    }
}

/// A reader of two members, each in another member of the one value it reads.
pub mod nested {
    use mr_core::{DynNode, Io};

    /// The carried value of the one member.
    pub struct A(pub Vec<u32>);

    /// The carried value of the other.
    pub struct B(pub Vec<u32>);

    /// The reader's node: which of its inputs is each member.
    pub struct Nested {
        pub a: usize,
        pub b: usize,
    }

    pub const CODE: &str = concat!(module_path!(), "::{nested}");

    /// `v` + 100 a + 10000 b, of each list the word at the index, the list repeated.
    #[inline]
    pub fn nested(_: &Nested, px: [u32; 2], extent: [u32; 2], v: &u32, a: &A, b: &B) -> u32 {
        let i = (px[1] * extent[0] + px[0]) as usize;
        v + 100 * a.0[i % a.0.len()] + 10_000 * b.0[i % b.0.len()]
    }

    impl DynNode for Nested {
        fn call(&mut self, _: usize, io: &mut Io) {
            let (v, a, b): (&Vec<u32>, _, _) = (io.input(1), io.input(self.a), io.input(self.b));
            let own = |[x, y]: [u32; 2]| &v[(y * io.extent[0] + x) as usize];
            let out: Vec<u32> = io.places().map(|px| nested(self, px, io.extent, own(px), a, b)).collect();
            io.put(0, out);
        }
    }
}

/// Pure, over the planted grid: `v` = (5 i + 2) % 53.
pub struct RampGrid;

pub const RAMP_GRID: &str = concat!(module_path!(), "::{ramp_grid}");

#[inline]
pub fn ramp_grid(_: &RampGrid, px: [u32; 2], _: [u32; 2]) -> u32 {
    (px[0] * 5 + 2) % 53
}

impl DynNode for RampGrid {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: Vec<u32> = io.indices().map(|i| (i * 5 + 2) % 53).collect();
        io.put(0, v);
    }
}

/// Over the frame, `v` read at its own index: `lo` = v + 1 (returned), `hi` = 3 v, `big` the
/// v divisible by 3. Its element function adds `skew` to `lo`, its own object does not (a
/// planted mismatch when not 0).
pub struct Split {
    pub skew: u32,
}

pub const SPLIT: &str = concat!(module_path!(), "::{split}");

#[inline]
pub fn split(node: &Split, _: [u32; 2], _: [u32; 2], v: &u32, hi: &mut Vec<u32>, big: &mut Vec<u32>) -> u32 {
    hi.push(3 * v);
    if v.is_multiple_of(3) {
        big.push(*v);
    }
    v + 1 + node.skew
}

impl DynNode for Split {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let v: Vec<u32> = io.indices().map(|i| v[i as usize]).collect();
        let lo: Vec<u32> = v.iter().map(|v| v + 1).collect();
        let hi: Vec<u32> = v.iter().map(|v| 3 * v).collect();
        let big: Vec<u32> = v.iter().copied().filter(|v| v.is_multiple_of(3)).collect();
        io.put(0, lo);
        io.put(1, hi);
        io.put(2, big);
    }
}

/// State: a base and a count. Over the frame, `v` at its own index and `b` at any: `out` =
/// v + b[i % |b|] + base at pixel index i; the odd ones' indices emitted into `odd` and
/// counted. Once: `total` = the count; asked for a third function, the count set to 0.
pub struct Tally {
    pub base: u32,
    pub odd: u32,
}

pub const TALLY: &str = concat!(module_path!(), "::{tally}");

#[inline]
pub fn tally(node: &mut Tally, px: [u32; 2], extent: [u32; 2], v: &u32, b: &Vec<u32>, odd: &mut Vec<u32>) -> u32 {
    let i = px[1] * extent[0] + px[0];
    let out = v + b[i as usize % b.len()] + node.base;
    if out % 2 == 1 {
        odd.push(i);
        node.odd += 1;
    }
    out
}

/// [`tally`] with its two inputs' arguments the other way round (`b` before `v`: the scalar
/// API passes them in input order, so a build of it does not compile).
pub mod swapped {
    pub const TALLY: &str = concat!(module_path!(), "::{tally}");

    #[inline]
    pub fn tally(node: &mut super::Tally, px: [u32; 2], extent: [u32; 2], b: &Vec<u32>, v: &u32, odd: &mut Vec<u32>) -> u32 {
        super::tally(node, px, extent, v, b, odd)
    }
}

impl DynNode for Tally {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 1 {
            io.put(2, vec![self.odd]);
            return;
        }
        if f == 2 {
            self.odd = 0;
            return;
        }
        let v: &Vec<u32> = io.input(0);
        let b: &Vec<u32> = io.input(1);
        let (mut out, mut odd) = (vec![], vec![]);
        for i in io.indices() {
            let o = v[i as usize] + b[i as usize % b.len()] + self.base;
            if o % 2 == 1 {
                odd.push(i);
                self.odd += 1;
            }
            out.push(o);
        }
        io.put(0, out);
        io.put(1, odd);
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.base, self.odd]]
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        [self.base, self.odd] = [words[0][0], words[0][1]];
    }
}

/// Over the planted grid, `v` at its own index and `b` at any: `u1[i]` = v + b[i % |b|],
/// `u2[count - 1 - i]` = i + 1 (both unique), and into `near[i / 4]` the value v + 1 at
/// distance v, nearest wins (no two equally near in one group of four).
pub struct Spread;

pub const SPREAD: &str = concat!(module_path!(), "::{spread}");

#[inline]
pub fn spread(
    _: &Spread,
    px: [u32; 2],
    extent: [u32; 2],
    v: &u32,
    b: &Vec<u32>,
    u1: &mut Vec<(u32, f32, u32)>,
    u2: &mut Vec<(u32, f32, u32)>,
    near: &mut Vec<(u32, f32, u32)>,
) {
    let (i, count) = (px[0], extent[0]);
    u1.push((i, 0.0, v + b[i as usize % b.len()]));
    u2.push((count - 1 - i, 0.0, i + 1));
    near.push((i / 4, *v as f32, v + 1));
}

impl DynNode for Spread {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let b: &Vec<u32> = io.input(1);
        let count = count(io.extent);
        let (mut u1, mut u2, mut near) = (vec![0; count], vec![0; count], vec![0; count]);
        let mut best = vec![u32::MAX; count];
        for i in 0..count {
            u1[i] = v[i] + b[i % b.len()];
            u2[count - 1 - i] = i as u32 + 1;
            if v[i] < best[i / 4] {
                best[i / 4] = v[i];
                near[i / 4] = v[i] + 1;
            }
        }
        io.put(0, u1);
        io.put(1, u2);
        io.put(2, near);
    }
}

/// Two functions over a grid the node's own knobs size (`across`, `down`), `start` its first
/// value: `lay` gives v = start + i (i the index in order); `tilt`, reading v at its own index,
/// w = 2 v + column, and scatters v into u, `down` wide and `across` high, at (row, column).
pub mod laid {
    use mr_core::{DynNode, Io, KnobShape, Knobs};

    pub const CODE: &str = concat!(module_path!(), "::{lay, tilt}");

    /// `across` wide, `down` high.
    pub static ACROSS: KnobShape = KnobShape::new(|k| [k.get("across") as u32, k.get("down") as u32]);
    /// `down` wide, `across` high.
    pub static TURNED: KnobShape = KnobShape::new(|k| [k.get("down") as u32, k.get("across") as u32]);

    pub struct Laid(pub u32);

    impl Laid {
        pub fn new(k: &Knobs) -> Laid {
            Laid(k.get("start") as u32)
        }
    }

    #[inline]
    pub fn lay(node: &Laid, px: [u32; 2], extent: [u32; 2]) -> u32 {
        node.0 + px[1] * extent[0] + px[0]
    }

    #[inline]
    pub fn tilt(_: &Laid, px: [u32; 2], extent: [u32; 2], v: &u32, u: &mut Vec<(u32, f32, u32)>) -> u32 {
        u.push((px[0] * extent[1] + px[1], 0.0, *v));
        2 * v + px[0]
    }

    impl DynNode for Laid {
        fn call(&mut self, f: usize, io: &mut Io) {
            let extent = io.extent;
            if f == 0 {
                let v: Vec<u32> = io.places().map(|px| lay(self, px, extent)).collect();
                return io.put(0, v);
            }
            let (v, mut landed): (&Vec<u32>, _) = (io.input(0), vec![]);
            let at = |px: [u32; 2]| &v[(px[1] * extent[0] + px[0]) as usize];
            let w: Vec<u32> = io.places().map(|px| tilt(self, px, extent, at(px), &mut landed)).collect();
            let mut u = vec![0; super::count(extent)];
            landed.into_iter().for_each(|(i, _, v)| u[i as usize] = v);
            io.put(1, w);
            io.put(2, u);
        }
    }
}

/// Over a grid, `m` read at its own index: `v` = m (returned).
pub struct Lift;

pub const LIFT: &str = concat!(module_path!(), "::{lift}");

#[inline]
pub fn lift(_: &Lift, _: [u32; 2], _: [u32; 2], m: &u32) -> u32 {
    *m
}

impl DynNode for Lift {
    fn call(&mut self, _: usize, io: &mut Io) {
        let m: &Vec<u32> = io.input(0);
        let v: Vec<u32> = io.indices().filter_map(|i| m.get(i as usize).copied()).collect();
        io.put(0, v);
    }
}

/// Over the frame, `v` read at its own index: `out` = v + 1, refusing (`mr_core::refuse`) a `v`
/// equal to [`PICKY_REFUSES`], in its element function as in its own object, with the same reason.
/// It counts the calls of its own object (not of its element function).
pub struct Picky(pub std::sync::Arc<std::sync::atomic::AtomicUsize>);

pub const PICKY: &str = concat!(module_path!(), "::{picky}");

/// The value `picky` refuses.
pub const PICKY_REFUSES: u32 = 3;

/// The reason `picky` refuses `v` with.
fn picky_refuses(v: u32) -> String {
    format!("{v} is not taken")
}

#[inline]
pub fn picky(_: &Picky, _: [u32; 2], _: [u32; 2], v: &u32) -> u32 {
    if *v == PICKY_REFUSES {
        mr_core::refuse(picky_refuses(*v));
    }
    v + 1
}

impl DynNode for Picky {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let v: &Vec<u32> = io.input(0);
        let mut out = Vec::new();
        for &v in io.indices().filter_map(|i| v.get(i as usize)) {
            if v == PICKY_REFUSES {
                mr_core::refuse(picky_refuses(v));
            }
            out.push(v + 1);
        }
        io.put(0, out);
    }
}

/// Where `spot` puts a nonzero `v`: index v % 8 at distance (37 v mod 61) + v / 1024 (no two
/// values equally near).
pub fn spot_of(v: u32) -> (u32, f32) {
    (v % 8, ((v * 37) % 61) as f32 + v as f32 / 1024.0)
}

/// Over a grid, `v` read at its own index: each nonzero v into `near` at [`spot_of`], nearest
/// wins, over the cells it covers; its keys handed where the system asks.
pub struct Spot;

pub const SPOT: &str = concat!(module_path!(), "::{spot}");

#[inline]
pub fn spot(_: &Spot, _: [u32; 2], _: [u32; 2], v: &u32, near: &mut Vec<(u32, f32, u32)>) {
    if *v != 0 {
        let (i, d) = spot_of(*v);
        near.push((i, d, *v));
    }
}

impl DynNode for Spot {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let count = count(io.extent);
        let (mut near, mut best) = (vec![0; count], vec![None; count]);
        for &v in io.indices().filter_map(|i| v.get(i as usize)).filter(|&&v| v != 0) {
            let (i, d) = spot_of(v);
            if best[i as usize].is_none_or(|b| d < b) {
                best[i as usize] = Some(d);
                near[i as usize] = v;
            }
        }
        io.put(0, near);
        if io.wants_keys(0) {
            io.put_keys(0, &best);
        }
    }
}

/// A node with calls dropped: `drop` sees the function about to be called and says whether
/// the call is dropped; every other call, and everything else, passed to the node inside.
pub struct Dropping {
    pub inner: Box<dyn DynNode>,
    pub drop: Box<dyn FnMut(usize) -> bool + Send>,
}

impl DynNode for Dropping {
    fn call(&mut self, function: usize, io: &mut Io) {
        if !(self.drop)(function) {
            self.inner.call(function, io);
        }
    }
    fn words_version(&self) -> u64 {
        self.inner.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.inner.words()
    }
    fn words_since(&self, since: u64) -> Vec<Option<Vec<u32>>> {
        self.inner.words_since(since)
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        self.inner.grow(read)
    }
    fn grow_reads(&self) -> Vec<usize> {
        self.inner.grow_reads()
    }
    fn refusal_reads(&self) -> Vec<usize> {
        self.inner.refusal_reads()
    }
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        self.inner.refused(read)
    }
    fn takes_words(&self) -> bool {
        self.inner.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.inner.take_words(words);
    }
}

/// `lib` with component `name` replaced, under its own name, by one taking the check's seed (a knob
/// `seed`, which every check sets) and dropping the calls of its function `function` that `drops`
/// says: given that seed and how many calls of it came before.
pub fn dropping(mut lib: mr_core::Library, name: &str, function: usize, drops: fn(u32, usize) -> bool) -> mr_core::Library {
    let make = &mut lib.components_mut().iter_mut().find(|(n, _)| *n == name).expect("listed").1;
    let original = make.clone();
    *make = mr_core::component_maker(move || {
        let mut c = original();
        if !c.knobs.iter().any(|k| k.name == "seed") {
            c.knobs.push(mr_core::KnobDecl { name: "seed", default: Some(0.0), doc: "the check's seed", ..Default::default() });
        }
        let new = c.new.clone();
        c.new = mr_core::node_maker(move |k| {
            let (seed, mut calls) = (k.get("seed") as u32, 0);
            let drop = move |f| {
                calls += (f == function) as usize;
                f == function && drops(seed, calls - 1)
            };
            Box::new(Dropping { inner: new(k), drop: Box::new(drop) })
        });
        c
    });
    lib
}

/// Planted types stating parts given on demand, and the node objects and scalar code of the
/// components using them (`tests/parts.rs`). `One<T>`: a word `v` and the part `twice` (2 v + 1)
/// held where `T` is [`W`]; `Two<A, B>`: `v` and the parts `a` (3 v) and `b` (v + 100). The
/// extra work of each part is counted in the [`Counts`] its providers are made with; `()`
/// holds nothing and computes nothing: its closure is never called, so not in code built with
/// it.
pub mod parts {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use mr_core::{DynNode, Io, Knobs};

    /// Values of part `twice`, `a` and `b` computed so far by the providers made with them.
    #[derive(Debug, Default)]
    pub struct Counts {
        pub twice: AtomicU64,
        pub a: AtomicU64,
        pub b: AtomicU64,
    }

    /// A part held (one word, [`W`]) or not (`()`).
    pub trait Opt: Copy + Default + std::fmt::Debug + PartialEq + Send + Sync + 'static {
        const WORDS: usize;
        /// The part, its value computed by `f` only where held.
        fn make(f: impl FnOnce() -> u32) -> Self;
        /// Its word; 0 where not held.
        fn word(self) -> u32;
        /// As another holding: the part kept where both hold it.
        fn to<O: Opt>(self) -> O {
            O::make(|| self.word())
        }
    }

    /// A part held: its word.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct W(pub u32);

    impl Opt for () {
        const WORDS: usize = 0;
        #[inline]
        fn make(_: impl FnOnce() -> u32) {}
        #[inline]
        fn word(self) -> u32 {
            0
        }
    }

    impl Opt for W {
        const WORDS: usize = 1;
        #[inline]
        fn make(f: impl FnOnce() -> u32) -> W {
            W(f())
        }
        #[inline]
        fn word(self) -> u32 {
            self.0
        }
    }

    /// An element as words.
    pub trait Elem: Copy + Default + Send + Sync + 'static {
        const WORDS: usize;
        fn write(&self, out: &mut Vec<u32>);
        fn read(words: &[u32]) -> Self;
    }

    fn put<T: Opt>(t: T, out: &mut Vec<u32>) {
        if T::WORDS == 1 {
            out.push(t.word());
        }
    }

    /// The part at `words[*at]` where held, `at` moved past it.
    fn take<T: Opt>(words: &[u32], at: &mut usize) -> T {
        T::make(|| {
            *at += 1;
            words[*at - 1]
        })
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct One<T> {
        pub v: u32,
        pub twice: T,
    }

    impl<T: Opt> Elem for One<T> {
        const WORDS: usize = 1 + T::WORDS;
        fn write(&self, out: &mut Vec<u32>) {
            out.push(self.v);
            put(self.twice, out);
        }
        fn read(w: &[u32]) -> Self {
            let mut at = 1;
            One { v: w[0], twice: take(w, &mut at) }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Two<A, B> {
        pub v: u32,
        pub a: A,
        pub b: B,
    }

    impl<P: Opt, Q: Opt> Elem for Two<P, Q> {
        const WORDS: usize = 1 + P::WORDS + Q::WORDS;
        fn write(&self, out: &mut Vec<u32>) {
            out.push(self.v);
            put(self.a, out);
            put(self.b, out);
        }
        fn read(w: &[u32]) -> Self {
            let mut at = 1;
            let a = take(w, &mut at);
            Two { v: w[0], a, b: take(w, &mut at) }
        }
    }

    /// Scalar code of a grid of elements of one holding (`Vec<E>`, row by row).
    macro_rules! grid {
        ($name:ident, $e:ty, $parted:ident, $to:ident) => {
            pub mod $name {
                pub const CODE: &str = concat!(module_path!(), "::{at, len, collect, narrow, to}");
                pub use super::$to as to;
                /// [`super::narrowed`] of its type.
                pub fn narrow(v: &mr_core::Value, taken: u32) -> mr_core::Value {
                    super::narrowed::<super::$parted>(v, taken)
                }
                #[inline]
                pub fn at(v: &Vec<$e>, i: usize) -> &$e {
                    &v[i]
                }
                #[inline]
                pub fn len(v: &Vec<$e>) -> usize {
                    v.len()
                }
                #[inline]
                pub fn collect(list: Vec<$e>) -> Vec<$e> {
                    list
                }
            }
        };
    }
    grid!(one0, super::One<()>, Ones, to_one);
    grid!(one1, super::One<super::W>, Ones, to_one);
    grid!(two0, super::Two<(), ()>, Twos, to_two);
    grid!(two1, super::Two<super::W, ()>, Twos, to_two);
    grid!(two2, super::Two<(), super::W>, Twos, to_two);
    grid!(two3, super::Two<super::W, super::W>, Twos, to_two);

    /// The element `e` as one holding `D`.
    pub fn to_one<T: Opt, D: Opt>(e: &One<T>) -> One<D> {
        One { v: e.v, twice: e.twice.to() }
    }

    /// The element `e` as one holding `R` and `S`.
    pub fn to_two<P: Opt, Q: Opt, R: Opt, S: Opt>(e: &Two<P, Q>) -> Two<R, S> {
        Two { v: e.v, a: e.a.to(), b: e.b.to() }
    }

    /// A type with parts (at most two, each held or not) whose value holding `A` and `B` is
    /// `Of<A, B>` (a part it lacks ignored), for the one [`narrowed`] of every planted type.
    pub trait Parted {
        type Of<A: Opt, B: Opt>: 'static + Send + Sync;
        /// `v`, held as `A` and `B`, as one held as `P` and `Q`: the parts both hold kept.
        fn to<A: Opt, B: Opt, P: Opt, Q: Opt>(v: &Self::Of<A, B>) -> Self::Of<P, Q>;
    }

    /// The value of `T` in `v` (holding any set) holding the parts set in `taken` (bit 0: its
    /// first part, bit 1: its second), for built code whose reader takes fewer parts than the
    /// value holds.
    pub fn narrowed<T: Parted>(v: &mr_core::Value, taken: u32) -> mr_core::Value {
        fn from<T: Parted, A: Opt, B: Opt, P: Opt, Q: Opt>(v: &mr_core::Value) -> Option<T::Of<P, Q>> {
            v.downcast_ref::<T::Of<A, B>>().map(T::to::<A, B, P, Q>)
        }
        fn held<T: Parted, P: Opt, Q: Opt>(v: &mr_core::Value) -> mr_core::Value {
            let of = from::<T, (), (), P, Q>(v)
                .or_else(|| from::<T, W, (), P, Q>(v))
                .or_else(|| from::<T, (), W, P, Q>(v))
                .or_else(|| from::<T, W, W, P, Q>(v));
            Box::new(of.expect("a value of its type"))
        }
        match taken & 3 {
            0 => held::<T, (), ()>(v),
            1 => held::<T, W, ()>(v),
            2 => held::<T, (), W>(v),
            _ => held::<T, W, W>(v),
        }
    }

    /// Grids of [`One`], its part `twice`.
    pub struct Ones;

    impl Parted for Ones {
        type Of<A: Opt, B: Opt> = Vec<One<A>>;
        fn to<A: Opt, B: Opt, P: Opt, Q: Opt>(v: &Vec<One<A>>) -> Vec<One<P>> {
            v.iter().map(to_one).collect()
        }
    }

    /// Grids of [`Two`], its parts `a` and `b`.
    pub struct Twos;

    impl Parted for Twos {
        type Of<A: Opt, B: Opt> = Vec<Two<A, B>>;
        fn to<A: Opt, B: Opt, P: Opt, Q: Opt>(v: &Vec<Two<A, B>>) -> Vec<Two<P, Q>> {
            v.iter().map(to_two).collect()
        }
    }

    /// The base word at pixel `px` of a grid `extent` wide.
    #[inline]
    pub fn base(px: [u32; 2], extent: [u32; 2]) -> u32 {
        ((px[1] * extent[0] + px[0]) * 7 + 3) % 61
    }

    /// A node object running `run` (chosen by what its ports hold when made), counting the
    /// parts it computes in its [`Counts`].
    pub struct Run(pub fn(&Run, &mut Io), pub Arc<Counts>);

    impl DynNode for Run {
        fn call(&mut self, _: usize, io: &mut Io) {
            (self.0)(self, io)
        }
    }

    /// A node object running `run`, computing no part.
    fn uncounted(run: fn(&Run, &mut Io)) -> Box<dyn DynNode> {
        Box::new(Run(run, Arc::default()))
    }

    // ---- Providers.

    pub const GIVE: &str = concat!(module_path!(), "::{give}");

    /// Over the frame: `v` = [`base`], `twice` on demand.
    #[inline]
    pub fn give<T: Opt>(r: &Run, px: [u32; 2], extent: [u32; 2]) -> One<T> {
        let v = base(px, extent);
        One {
            v,
            twice: T::make(|| {
                r.1.twice.fetch_add(1, Ordering::Relaxed);
                2 * v + 1
            }),
        }
    }

    fn give_run<T: Opt>(r: &Run, io: &mut Io) {
        let extent = io.extent;
        let v: Vec<One<T>> = io.places().map(|px| give::<T>(r, px, extent)).collect();
        io.put(0, v);
    }

    /// The provider of `One` over the frame, its output 0 holding what its knobs say, counting
    /// in `counts`.
    pub fn new_give(k: &Knobs, counts: &Arc<Counts>) -> Box<dyn DynNode> {
        Box::new(Run(if k.output_holds(0, "twice") { give_run::<W> } else { give_run::<()> }, counts.clone()))
    }

    pub const GIVE_TWO: &str = concat!(module_path!(), "::{give_two}");

    /// Over the frame: `v` = [`base`], `a` and `b` on demand.
    #[inline]
    pub fn give_two<P: Opt, Q: Opt>(r: &Run, px: [u32; 2], extent: [u32; 2]) -> Two<P, Q> {
        let v = base(px, extent);
        Two {
            v,
            a: P::make(|| {
                r.1.a.fetch_add(1, Ordering::Relaxed);
                3 * v
            }),
            b: Q::make(|| {
                r.1.b.fetch_add(1, Ordering::Relaxed);
                v + 100
            }),
        }
    }

    fn give_two_run<P: Opt, Q: Opt>(r: &Run, io: &mut Io) {
        let extent = io.extent;
        let v: Vec<Two<P, Q>> = io.places().map(|px| give_two::<P, Q>(r, px, extent)).collect();
        io.put(0, v);
    }

    /// The provider of `Two`, counting in `counts`.
    pub fn new_give_two(k: &Knobs, counts: &Arc<Counts>) -> Box<dyn DynNode> {
        let run = match (k.output_holds(0, "a"), k.output_holds(0, "b")) {
            (false, false) => give_two_run::<(), ()>,
            (true, false) => give_two_run::<W, ()>,
            (false, true) => give_two_run::<(), W>,
            (true, true) => give_two_run::<W, W>,
        };
        Box::new(Run(run, counts.clone()))
    }

    // ---- A passer: input 1 (`x`, after `size`) at its own index, as its output holds it.

    pub const PASS: &str = concat!(module_path!(), "::{pass}");

    #[inline]
    pub fn pass<I: Opt, O: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], x: &One<I>) -> One<O> {
        One { v: x.v, twice: x.twice.to() }
    }

    fn pass_run<I: Opt, O: Opt>(_: &Run, io: &mut Io) {
        let v: Vec<One<O>> = io.input::<Vec<One<I>>>(1).iter().map(|x| One { v: x.v, twice: x.twice.to() }).collect();
        io.put(0, v);
    }

    pub fn new_pass(k: &Knobs) -> Box<dyn DynNode> {
        uncounted(match (k.input_holds(1, "twice"), k.output_holds(0, "twice")) {
            (true, true) => pass_run::<W, W>,
            (true, false) => pass_run::<W, ()>,
            _ => pass_run::<(), ()>,
        })
    }

    // ---- Readers of input 1 (`x`) at its own index, writing a word over the frame.

    pub const PLAIN: &str = concat!(module_path!(), "::{plain}");

    /// `v`; reads no part.
    #[inline]
    pub fn plain<T: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], x: &One<T>) -> u32 {
        x.v
    }

    pub const SUM: &str = concat!(module_path!(), "::{sum}");

    /// `v` + `twice` (0 where not held: read only with a feature off).
    #[inline]
    pub fn sum<T: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], x: &One<T>) -> u32 {
        x.v + x.twice.word()
    }

    /// With the planted feature `shine`, [`lit`]; without (its input `glow` not read),
    /// [`unlit::lit`].
    pub const LIT: &str = concat!("$with shine\n", module_path!(), "::{lit}\n$else\n", module_path!(), "::unlit::{lit}\n$end\n");

    pub mod unlit {
        use super::{One, Opt, Run};

        /// `v` (+ `twice` where held).
        #[inline]
        pub fn lit<T: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], x: &One<T>, _: Option<&Vec<u32>>) -> u32 {
            x.v + x.twice.word()
        }
    }

    /// [`sum`] of a reader with an optional input `glow` it does not use.
    #[inline]
    pub fn lit<T: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], x: &One<T>, _: Option<&Vec<u32>>) -> u32 {
        x.v + x.twice.word()
    }

    fn read_run<T: Opt>(io: &mut Io, f: fn(&One<T>) -> u32) {
        let v: Vec<u32> = io.input::<Vec<One<T>>>(1).iter().map(f).collect();
        io.put(0, v);
    }

    pub fn new_plain(k: &Knobs) -> Box<dyn DynNode> {
        uncounted(if k.input_holds(1, "twice") { |_, io| read_run::<W>(io, |x| x.v) } else { |_, io| read_run::<()>(io, |x| x.v) })
    }

    pub fn new_sum(k: &Knobs) -> Box<dyn DynNode> {
        uncounted(if k.input_holds(1, "twice") {
            |_, io| read_run::<W>(io, |x| x.v + x.twice.word())
        } else {
            |_, io| read_run::<()>(io, |x| x.v)
        })
    }

    /// `sum` reading input 1 at any index (its index's element, zero past the end): for an
    /// asynchronous edge, whose value may be empty.
    fn any_run<T: Opt>(_: &Run, io: &mut Io) {
        let extent = io.extent;
        let x = io.input::<Vec<One<T>>>(1);
        let v: Vec<u32> = io.places()
            .map(|[c, r]| x.get((r * extent[0] + c) as usize).map_or(0, |x| x.v + x.twice.word()))
            .collect();
        io.put(0, v);
    }

    pub fn new_any(k: &Knobs) -> Box<dyn DynNode> {
        uncounted(if k.input_holds(1, "twice") { any_run::<W> } else { any_run::<()> })
    }

    pub const READ_A: &str = concat!(module_path!(), "::{read_a}");

    /// `v` + `a`; reads the part `a` only.
    #[inline]
    pub fn read_a<P: Opt, Q: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], x: &Two<P, Q>) -> u32 {
        x.v + x.a.word()
    }

    fn read_two_run<P: Opt, Q: Opt>(_: &Run, io: &mut Io) {
        let v: Vec<u32> = io.input::<Vec<Two<P, Q>>>(1).iter().map(|x| x.v + x.a.word()).collect();
        io.put(0, v);
    }

    pub fn new_read_a(k: &Knobs) -> Box<dyn DynNode> {
        uncounted(match (k.input_holds(1, "a"), k.input_holds(1, "b")) {
            (false, false) => read_two_run::<(), ()>,
            (true, false) => read_two_run::<W, ()>,
            (false, true) => read_two_run::<(), W>,
            (true, true) => read_two_run::<W, W>,
        })
    }

    pub const READ_BOTH_A: &str = concat!(module_path!(), "::{read_both_a}");

    /// `v` + `a` of both inputs; reads the part `a` of each only.
    #[inline]
    pub fn read_both_a<P: Opt, Q: Opt, R: Opt, S: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], x: &Two<P, Q>, y: &Two<R, S>) -> u32 {
        x.v + x.a.word() + y.v + y.a.word()
    }

    /// `v` + `a` of each element of input `i`, holding any set.
    fn words_a(io: &Io, i: usize) -> Vec<u32> {
        fn of<P: Opt, Q: Opt>(v: &mr_core::Value) -> Option<Vec<u32>> {
            Some(v.downcast_ref::<Vec<Two<P, Q>>>()?.iter().map(|x| x.v + x.a.word()).collect())
        }
        let v = io.value(i).expect("an input bound");
        of::<(), ()>(v).or_else(|| of::<W, ()>(v)).or_else(|| of::<(), W>(v)).or_else(|| of::<W, W>(v)).expect("elements of Two")
    }

    fn read_both_run(_: &Run, io: &mut Io) {
        let v = words_a(io, 1).iter().zip(words_a(io, 2)).map(|(x, y)| x + y).collect::<Vec<u32>>();
        io.put(0, v);
    }

    /// Its code asks whether each input holds `a` (so takes it where held), reading it as held.
    pub fn new_read_both_a(k: &Knobs) -> Box<dyn DynNode> {
        let _ = (k.input_holds(1, "a"), k.input_holds(2, "a"));
        uncounted(read_both_run)
    }

    pub const TAKE_NONE: &str = concat!(module_path!(), "::{take_none}");

    /// `v`; its code takes an element holding no part, and no other.
    #[inline]
    pub fn take_none(_: &Run, _: [u32; 2], _: [u32; 2], x: &Two<(), ()>) -> u32 {
        x.v
    }

    /// [`take_none`]'s node object: it never asks what its input holds.
    pub fn new_take_none(_: &Knobs) -> Box<dyn DynNode> {
        uncounted(|_, io| {
            let x = two0::narrow(io.value(1).expect("an input bound"), 0);
            let x = x.downcast_ref::<Vec<Two<(), ()>>>().expect("narrowed");
            io.put(0, x.iter().map(|x| x.v).collect::<Vec<u32>>());
        })
    }

    pub const BESIDE: &str = concat!(module_path!(), "::{beside}");

    /// The word `w` + `v` + the parts of `y` its code takes.
    #[inline]
    pub fn beside<P: Opt, Q: Opt>(_: &Run, _: [u32; 2], _: [u32; 2], w: &u32, y: &Two<P, Q>) -> u32 {
        w + y.v + y.a.word() + y.b.word()
    }

    /// Takes the parts `TAKEN` of input 2: the others count 0.
    fn beside_run<const TAKEN: u32>(_: &Run, io: &mut Io) {
        let y = narrowed::<Twos>(io.value(2).expect("an input bound"), TAKEN);
        let y = narrowed::<Twos>(&y, 3);
        let y = y.downcast_ref::<Vec<Two<W, W>>>().expect("narrowed");
        let v = io.input::<Vec<u32>>(1).iter().zip(y).map(|(w, y)| w + y.v + y.a.0 + y.b.0).collect::<Vec<u32>>();
        io.put(0, v);
    }

    /// [`beside`]'s node object, asking for `a` of input 2, and for `b` where `both`.
    pub fn new_beside(k: &Knobs, both: bool) -> Box<dyn DynNode> {
        let _ = (k.input_holds(2, "a"), both && k.input_holds(2, "b"));
        uncounted(if both { beside_run::<3> } else { beside_run::<1> })
    }

    pub const ITEM_PICK: &str = concat!(module_path!(), "::{item_pick}");

    /// Over items: `v` + what the table `p` gives at the item's index; its code takes an item
    /// holding no part, and no other.
    #[inline]
    pub fn item_pick<P: super::once::Pick + ?Sized>(_: &Run, i: u32, _: u32, _: [u32; 2], x: &One<()>, p: &P) -> u32 {
        x.v + p.pick(i)
    }

    /// [`item_pick`]'s node object: it never asks what its items hold.
    pub fn new_item_pick(_: &Knobs) -> Box<dyn DynNode> {
        uncounted(|r, io| {
            let x = one0::narrow(io.value(0).expect("an input bound"), 0);
            let x = x.downcast_ref::<Vec<One<()>>>().expect("narrowed");
            let p: &super::once::Value = io.input(1);
            let count = x.len() as u32;
            let v = (0..).zip(x).map(|(i, x)| item_pick(r, i, count, [0, 0], x, &**p)).collect::<Vec<u32>>();
            io.put(0, v);
        })
    }

    // ---- Open functions: `look(i)`, the element `give` gives at index i of a grid.

    /// The open functions of a `Look` value holding `T`.
    pub trait Look<T>: Send + Sync {
        fn look(&self, i: u32, extent: [u32; 2]) -> One<T>;
    }

    /// Gives as [`give`] does, whatever set is asked, counting in its node's [`Counts`].
    pub struct Looker(Arc<Counts>);

    impl<T: Opt> Look<T> for Looker {
        fn look(&self, i: u32, extent: [u32; 2]) -> One<T> {
            give(&Run(|_, _| {}, self.0.clone()), [i % extent[0].max(1), i / extent[0].max(1)], extent)
        }
    }

    /// A reference to one is asked (built code holds a provider's own value so).
    impl<T, L: Look<T> + ?Sized> Look<T> for &L {
        fn look(&self, i: u32, extent: [u32; 2]) -> One<T> {
            (**self).look(i, extent)
        }
    }

    /// What an edge of `Look` holding `T` carries.
    pub type Looks<T> = Arc<dyn Look<T>>;

    /// A `Look` holding `S` asked as one holding `D`.
    struct Looking<S>(Looks<S>);

    impl<S: Opt, D: Opt> Look<D> for Looking<S> {
        fn look(&self, i: u32, extent: [u32; 2]) -> One<D> {
            let one = self.0.look(i, extent);
            One { v: one.v, twice: one.twice.to() }
        }
    }

    /// Scalar code of the type `Look` states: its `narrow` and its dynamic form `open`.
    pub const LOOK_CODE: &str = concat!(module_path!(), "::{look::narrow, look::open}");

    /// The `narrow` of a `Look` and its dynamic form.
    pub mod look {
        /// [`super::narrowed`] of a `Look`.
        pub fn narrow(v: &mr_core::Value, taken: u32) -> mr_core::Value {
            super::narrowed::<super::Lookers>(v, taken)
        }

        /// The carried `Look` holding `T` as its dynamic form.
        #[inline]
        pub fn open<T: super::Opt>(v: &super::Looks<T>) -> &dyn super::Look<T> {
            &**v
        }
    }

    /// Values of [`Look`], its part `twice`: one asked as another holding is wrapped.
    pub struct Lookers;

    impl Parted for Lookers {
        type Of<A: Opt, B: Opt> = Looks<A>;
        fn to<A: Opt, B: Opt, P: Opt, Q: Opt>(v: &Looks<A>) -> Looks<P> {
            let same = (v as &dyn std::any::Any).downcast_ref::<Looks<P>>().cloned();
            same.unwrap_or_else(|| Arc::new(Looking(v.clone())) as Looks<P>)
        }
    }

    fn looks_run<T: Opt>(r: &Run, io: &mut Io) {
        io.put(0, Arc::new(looks(r)) as Looks<T>);
    }

    /// Scalar code of the provider of `Look`.
    pub const LOOKS: &str = concat!(module_path!(), "::{looks}");

    /// The open functions [`new_looks`] gives: of every set.
    pub fn looks(r: &Run) -> Looker {
        Looker(r.1.clone())
    }

    /// Scalar code of a provider of `Look` against the convention: its open functions fixed to
    /// the set holding `twice`.
    pub const LOOKS_FIXED: &str = concat!(module_path!(), "::{fixed::looks}");

    /// The open functions of [`LOOKS_FIXED`].
    pub mod fixed {
        /// [`super::looks`] answering with `twice` alone.
        pub struct Fixed(super::Looker);

        impl super::Look<super::W> for Fixed {
            fn look(&self, i: u32, extent: [u32; 2]) -> super::One<super::W> {
                self.0.look(i, extent)
            }
        }

        pub fn looks(r: &super::Run) -> Fixed {
            Fixed(super::looks(r))
        }
    }

    /// The provider of `Look` (its function 0 writes the open output 0), counting in `counts`.
    pub fn new_looks(k: &Knobs, counts: &Arc<Counts>) -> Box<dyn DynNode> {
        Box::new(Run(if k.output_holds(0, "twice") { looks_run::<W> } else { looks_run::<()> }, counts.clone()))
    }

    /// Scalar code of a reader of `Look` and of `Two`.
    pub const SAMPLE_PLAIN_A: &str = concat!(module_path!(), "::{sample_plain_a}");

    /// `v` of the element `x` gives at index `px`, taking no part, + `v` + `a` of `y`.
    #[inline]
    pub fn sample_plain_a<L, P, Q>(_: &Run, px: [u32; 2], extent: [u32; 2], x: &L, y: &Two<P, Q>) -> u32
    where
        L: Look<()> + ?Sized,
        P: Opt,
        Q: Opt,
    {
        x.look(px[1] * extent[0] + px[0], extent).v + y.v + y.a.word()
    }

    /// Scalar code of a reader of `Look` taking `twice`, and of `Two`.
    pub const SAMPLE_SUM_A: &str = concat!(module_path!(), "::{sample_sum_a}");

    /// `v` + `twice` of the element `x` gives at index `px`, + `v` + `a` of `y`.
    #[inline]
    pub fn sample_sum_a<L, P, Q>(_: &Run, px: [u32; 2], extent: [u32; 2], x: &L, y: &Two<P, Q>) -> u32
    where
        L: Look<W> + ?Sized,
        P: Opt,
        Q: Opt,
    {
        let e = x.look(px[1] * extent[0] + px[0], extent);
        e.v + e.twice.word() + y.v + y.a.word()
    }

    /// [`sample_sum_a`]'s node object: it asks whether `x` holds `twice` and `y` holds `a`.
    pub fn new_sample_sum_a(k: &Knobs) -> Box<dyn DynNode> {
        let _ = (k.input_holds(1, "twice"), k.input_holds(2, "a"));
        uncounted(|_, io| {
            let extent = io.extent;
            let (x, y) = (io.input::<Looks<W>>(1).clone(), words_a(io, 2));
            let at = |[c, r]: [u32; 2]| r * extent[0] + c;
            let sum = |e: One<W>| e.v + e.twice.word();
            let v: Vec<u32> = io.places().map(|p| sum(x.look(at(p), extent)) + y[at(p) as usize]).collect();
            io.put(0, v);
        })
    }

    /// Takes no part of `x` (its value narrowed as built code narrows it), `a` of `y`.
    fn sample_plain_a_run(_: &Run, io: &mut Io) {
        let extent = io.extent;
        let x = look::narrow(io.value(1).expect("an input bound"), 0);
        let x = x.downcast_ref::<Looks<()>>().expect("narrowed");
        let y = words_a(io, 2);
        let at = |[c, r]: [u32; 2]| r * extent[0] + c;
        let v: Vec<u32> = io.places().map(|p| x.look(at(p), extent).v + y[at(p) as usize]).collect();
        io.put(0, v);
    }

    /// [`sample_plain_a`]'s node object: it asks whether `y` holds `a`, never what `x` holds.
    pub fn new_sample_plain_a(k: &Knobs) -> Box<dyn DynNode> {
        let _ = k.input_holds(2, "a");
        uncounted(sample_plain_a_run)
    }

    fn sample_run<T: Opt>(io: &mut Io, f: fn(One<T>) -> u32) {
        let extent = io.extent;
        let x = io.input::<Looks<T>>(1).clone();
        let v: Vec<u32> = io.places().map(|[c, r]| f(x.look(r * extent[0] + c, extent))).collect();
        io.put(0, v);
    }

    /// A reader of `Look` over the frame, calling `look` at its own index: `v` (`sum`: + `twice`).
    pub fn new_sample(k: &Knobs, sum: bool) -> Box<dyn DynNode> {
        uncounted(match (k.input_holds(1, "twice"), sum) {
            (true, false) => |_, io| sample_run::<W>(io, |x| x.v),
            (true, true) => |_, io| sample_run::<W>(io, |x| x.v + x.twice.word()),
            (false, _) => |_, io| sample_run::<()>(io, |x| x.v),
        })
    }
}

/// Open functions called from a function over `Domain::Once` (`tests/elements_once.rs`): a
/// table giving `pick(k)` = `7 k + 3`, a caller asking it twice once a frame, and a caller
/// asking it so once a frame into its state, which its function over items reads.
pub mod once {
    use std::sync::Arc;

    use mr_core::{DynNode, Io};

    use crate::indirect::{self, Indirect};

    /// The open functions of the table type.
    pub trait Pick {
        fn pick(&self, k: u32) -> u32;
    }

    /// What an edge of the table type carries.
    pub type Value = Arc<dyn Pick + Send + Sync>;

    impl<T: Pick + ?Sized> Pick for &T {
        #[inline]
        fn pick(&self, k: u32) -> u32 {
            (**self).pick(k)
        }
    }

    impl<T: Pick + ?Sized> Pick for Arc<T> {
        #[inline]
        fn pick(&self, k: u32) -> u32 {
            (**self).pick(k)
        }
    }

    impl<T: Pick> Pick for Indirect<T> {
        fn pick(&self, k: u32) -> u32 {
            self.tick();
            self.0.pick(k)
        }
    }

    /// The carried value as its dynamic form.
    #[inline]
    pub fn open(v: &Value) -> &(dyn Pick + Send + Sync) {
        &**v
    }

    pub const OPEN: &str = concat!(module_path!(), "::{open}");

    /// The provider's own value.
    pub struct Table;

    impl Pick for Table {
        #[inline]
        fn pick(&self, k: u32) -> u32 {
            7 * k + 3
        }
    }

    /// The provider's node.
    pub struct Giver;

    pub const GIVE: &str = concat!(module_path!(), "::{table}");

    /// The table, for code built together and the node's own `call` alike.
    #[inline]
    pub fn table(_: &Giver) -> Table {
        Table
    }

    impl DynNode for Giver {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put::<Value>(0, indirect::shared(table(self), io.open_calls()));
        }
    }

    /// Another table, asked through the one it reads: `2 pick(k)`.
    pub struct Twice<P>(P);

    impl<P: Pick> Pick for Twice<P> {
        #[inline]
        fn pick(&self, k: u32) -> u32 {
            2 * self.0.pick(k)
        }
    }

    /// The node giving a table made of the one it reads.
    pub struct Relay;

    pub const RELAY: &str = concat!(module_path!(), "::{twice}");

    /// The table made of `p`, for code built together and the node's own `call` alike.
    #[inline]
    pub fn twice<P: Pick>(_: &Relay, p: P) -> Twice<P> {
        Twice(p)
    }

    impl DynNode for Relay {
        fn call(&mut self, _: usize, io: &mut Io) {
            let p: Value = io.input::<Value>(0).clone();
            io.put::<Value>(0, indirect::shared(twice(self, p), io.open_calls()));
        }
    }

    /// The node of a caller of two tables.
    pub struct Both;

    pub const BOTH: &str = concat!(module_path!(), "::{both}");

    /// What it makes of them: `pick(5)` of the one plus `pick(7)` of the other.
    #[inline]
    pub fn both<P: Pick + ?Sized, Q: Pick + ?Sized>(_: &Both, p: &P, q: &Q) -> u32 {
        p.pick(5) + q.pick(7)
    }

    impl DynNode for Both {
        fn call(&mut self, _: usize, io: &mut Io) {
            let (p, q): (&Value, &Value) = (io.input(0), io.input(1));
            let v = both(self, &**p, &**q);
            io.put::<Vec<u32>>(0, vec![v]);
        }
    }

    /// The caller's node.
    pub struct Asker;

    pub const ASK: &str = concat!(module_path!(), "::{ask}");

    /// What the caller makes of its table: `pick(5) + pick(7)`.
    #[inline]
    pub fn ask<P: Pick + ?Sized>(_: &Asker, p: &P) -> u32 {
        p.pick(5) + p.pick(7)
    }

    impl DynNode for Asker {
        fn call(&mut self, _: usize, io: &mut Io) {
            let p: &Value = io.input(0);
            let v = ask(self, &**p);
            io.put::<Vec<u32>>(0, vec![v]);
        }
    }

    /// The node of a caller of a table and of another that may be missing.
    pub struct Maybe;

    /// The same code with the feature the second table exists with (`shine`) and without it.
    pub const MAYBE: &str = concat!("$with shine\n", module_path!(), "::{maybe}\n$else\n", module_path!(), "::{maybe}\n$end\n");

    /// What it makes of them: `pick(5)` of the one plus `pick(7)` of the other, 1 without it.
    #[inline]
    pub fn maybe<P: Pick + ?Sized, Q: Pick + ?Sized>(_: &Maybe, p: &P, q: Option<&Q>) -> u32 {
        p.pick(5) + q.map_or(1, |q| q.pick(7))
    }

    impl DynNode for Maybe {
        fn call(&mut self, _: usize, io: &mut Io) {
            let (p, q): (&Value, Option<&Value>) = (io.input(0), io.input_if(1));
            let v = maybe(self, &**p, q.map(open));
            io.put::<Vec<u32>>(0, vec![v]);
        }
    }

    /// The hoisting caller's node: its state `pick(5) + pick(7)`, made once a frame, read per
    /// item.
    #[derive(Default)]
    pub struct Hoister {
        base: u32,
        version: u64,
    }

    pub const HOIST: &str = concat!(module_path!(), "::{prime, each}");

    /// Once a frame: its state from the table alone.
    #[inline]
    pub fn prime<P: Pick + ?Sized>(node: &mut Hoister, p: &P) {
        let base = ask(&Asker, p);
        if base != node.base {
            node.base = base;
            node.version += 1;
        }
    }

    /// Per item `k`: `base + k`, the table read through its state only.
    #[inline]
    pub fn each(node: &Hoister, _: u32, _: u32, _: [u32; 2], k: &u32) -> u32 {
        node.base + k
    }

    impl DynNode for Hoister {
        fn call(&mut self, f: usize, io: &mut Io) {
            if f == 0 {
                let p: Value = io.input::<Value>(0).clone();
                prime(self, &*p);
            } else {
                let ks: &Vec<u32> = io.input(1);
                let count = ks.len() as u32;
                let v = ks.iter().enumerate().map(|(i, k)| each(self, i as u32, count, [count, 1], k)).collect();
                io.put::<Vec<u32>>(0, v);
            }
        }
        fn words_version(&self) -> u64 {
            self.version
        }
        fn words(&self) -> Vec<Vec<u32>> {
            vec![vec![self.base]]
        }
        fn takes_words(&self) -> bool {
            true
        }
        fn take_words(&mut self, words: Vec<Vec<u32>>) {
            self.base = words.first().and_then(|w| w.first()).copied().unwrap_or(0);
            self.version += 1;
        }
    }

    /// The items the hoisting caller runs over: `0..n`.
    pub struct Count(pub u32);

    impl DynNode for Count {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put::<Vec<u32>>(0, (0..self.0).collect());
        }
    }
}

/// Open functions made from a list and another's open functions (`relay`), and the same with
/// its two arguments the other way round (`swapped`: the scalar API passes them in input order,
/// so the build of a caller of it does not compile).
pub mod relay {
    use mr_core::{DynNode, Io};

    use super::once::{Pick, Value};
    use crate::indirect;

    /// The relay's node.
    pub struct Relay;

    pub const GIVE: &str = concat!(module_path!(), "::{relay}");

    /// Its table: the table it relays shifted by the list's first word.
    pub struct Shifted(pub u32);

    impl Pick for Shifted {
        #[inline]
        fn pick(&self, k: u32) -> u32 {
            self.0 + k
        }
    }

    /// The table `p` gives at 1, and `b`'s first word, shifted.
    #[inline]
    pub fn relay<P: Pick + ?Sized>(_: &Relay, b: &Vec<u32>, p: &P) -> Shifted {
        Shifted(p.pick(1) + b[0])
    }

    impl DynNode for Relay {
        fn call(&mut self, _: usize, io: &mut Io) {
            let b: Vec<u32> = io.input::<Vec<u32>>(0).clone();
            let p: Value = io.input::<Value>(1).clone();
            io.put::<Value>(0, indirect::shared(relay(self, &b, &*p), io.open_calls()));
        }
    }

    pub mod swapped {
        use super::{Pick, Relay, Shifted};

        pub const GIVE: &str = concat!(module_path!(), "::{relay}");

        #[inline]
        pub fn relay<P: Pick + ?Sized>(node: &Relay, p: &P, b: &Vec<u32>) -> Shifted {
            super::relay(node, b, p)
        }
    }
}

/// A planted component supporting two planted features inside itself, written once for every
/// set of them (`tests/parts.rs`): its input `x` plus, made with `shine`, twice its input `glow`
/// and, made with `gleam`, 100 times its input `gleam` (each input existing only with its
/// feature, read at the pixel's own index).
pub mod glint {
    use mr_core::{Chosen, DynNode, ElementPart, Io, Knobs, Members, TypePart};

    /// The feature `shine`: its value the pixel's `glow`.
    pub struct Shine;

    impl ElementPart for Shine {
        const PART: TypePart = TypePart { name: "shine", doc: "planted", needs: &[] };
        type Value = u32;
        const NONE: u32 = 0;
    }

    /// The feature `gleam`: its value the pixel's `gleam`.
    pub struct Gleam;

    impl ElementPart for Gleam {
        const PART: TypePart = TypePart { name: "gleam", doc: "planted", needs: &[] };
        type Value = u32;
        const NONE: u32 = 0;
    }

    /// The node, made with the features it holds.
    pub struct Glint(Chosen<holds::Features>);

    /// Its value at a pixel of input `x`, made with the features `F` at their values there.
    #[inline]
    pub fn glint<F: Members>(_: &Glint, _: [u32; 2], _: [u32; 2], x: &u32, f: F) -> u32 {
        x + f.get::<Shine>().map_or(0, |g| 2 * g) + f.get::<Gleam>().map_or(0, |g| 100 * g)
    }
    crate::featured::featured!(glint<>(node: &Glint, px: [u32; 2], extent: [u32; 2], x: &u32)
        -> u32; [shine: Shine => glow: &u32, gleam: Gleam => gleam: &u32]);

    /// Its scalar code: the element function its node's features choose.
    pub const CODE: &str = crate::featured::featured_code!("glint"; [shine, gleam]);

    /// Scalar code choosing by one, two and three features, as `featured_code!` writes it
    /// (`tests/features.rs`): each feature adds as much as the one before it.
    pub const GROWN: [&str; 3] = [
        crate::featured::featured_code!("glint"; [shine]),
        crate::featured::featured_code!("glint"; [shine, gleam]),
        crate::featured::featured_code!("glint"; [shine, gleam, glare]),
    ];

    impl DynNode for Glint {
        fn call(&mut self, _: usize, io: &mut Io) {
            let x: &Vec<u32> = io.input(1);
            let glow = self.0.holds::<Shine>().then(|| io.input::<Vec<u32>>(2));
            let gleam = self.0.holds::<Gleam>().then(|| io.input::<Vec<u32>>(3));
            let at = |i: usize| self.0.with::<Shine>(|| glow.expect("held")[i]).with::<Gleam>(|| gleam.expect("held")[i]);
            let out: Vec<u32> = (0..x.len()).map(|i| glint(self, [0; 2], [0; 2], &x[i], at(i))).collect();
            io.put(0, out);
        }
    }

    /// Its node, made with the features its knobs say.
    pub fn new(k: &Knobs) -> Box<dyn DynNode> {
        Box::new(Glint(mr_core::made_with::<holds::Features>(k)))
    }
}

/// A planted view (`tests/view_features.rs`, `tests/features.rs`): a list of words whose type
/// states the planted features `shine` and `gleam` as parts its input node requests by its knobs
/// (`input v : Vec<Sight<0>> shine=1`), each set held its own Rust type ([`Sight`], `B` the bits
/// held: bit 0 `shine`, bit 1 `gleam`), stored as one `u32` per element for the API holding
/// words named where the port is made.
pub mod sight {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    use mr_core::{ApiType, InputKnob, KnobDecl, Parts, Port, Stored, TypePart, Value};

    /// A knob of the view needing recompilation: it changes no value, the nodes asking it
    /// ([`mr_core::Knobs::recompiled`]) are made by it.
    pub const PRECISION: InputKnob = InputKnob {
        knob: KnobDecl { name: "precision", default: Some(8.0), doc: "planted", range: Some((8.0, 24.0)), step: 1.0, ..KnobDecl::NONE },
        apply: |_, _, _| {},
        member: "",
        recompiles: true,
        widens: false,
    };

    /// A view holding the stated parts whose bits are `B`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Sight<const B: u32>(pub u32);

    pub fn sight_upload<const B: u32>(v: &Value) -> Vec<u32> {
        v.downcast_ref::<Vec<Sight<B>>>().expect("a sight").iter().map(|s| s.0).collect()
    }

    pub fn sight_download<const B: u32>(w: &[u32], _: Option<Value>, _: u32) -> Value {
        Box::new(w.iter().map(|&x| Sight::<B>(x)).collect::<Vec<Sight<B>>>())
    }

    /// The parts the type states, in the order of their bits.
    pub const SIGHT_PARTS: &[TypePart] = &[
        TypePart { name: "shine", doc: "planted", needs: &[] },
        TypePart { name: "gleam", doc: "planted", needs: &[] },
        TypePart { name: "glint", doc: "planted", needs: &[] },
    ];

    /// The views in `v` (holding any set) holding the parts whose bits are set in `taken`, for built
    /// code whose reader takes fewer parts than the value holds.
    pub fn narrow(v: &mr_core::Value, taken: u32) -> Value {
        fn of<const B: u32>(v: &Value) -> Option<Vec<u32>> {
            Some(v.downcast_ref::<Vec<Sight<B>>>()?.iter().map(|s| s.0).collect())
        }
        let words = of::<0>(v)
            .or_else(|| of::<1>(v))
            .or_else(|| of::<2>(v))
            .or_else(|| of::<3>(v))
            .or_else(|| of::<4>(v))
            .or_else(|| of::<5>(v))
            .or_else(|| of::<6>(v))
            .or_else(|| of::<7>(v))
            .expect("a view");
        match taken & 7 {
            0 => sight_download::<0>(&words, None, 0),
            1 => sight_download::<1>(&words, None, 0),
            2 => sight_download::<2>(&words, None, 0),
            3 => sight_download::<3>(&words, None, 0),
            4 => sight_download::<4>(&words, None, 0),
            5 => sight_download::<5>(&words, None, 0),
            6 => sight_download::<6>(&words, None, 0),
            _ => sight_download::<7>(&words, None, 0),
        }
    }

    /// The view `e` as one holding the parts whose bits are `B`.
    pub fn to<const A: u32, const B: u32>(e: &Sight<A>) -> Sight<B> {
        Sight(e.0)
    }

    /// The stored type of the API `words` (one `u32`), made once per API.
    fn types(words: &'static str) -> &'static [ApiType] {
        static MADE: OnceLock<Mutex<HashMap<&'static str, &'static [ApiType]>>> = OnceLock::new();
        let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        made.entry(words).or_insert_with(|| Box::leak(Box::new([ApiType { api: words, name: "u32", decls: "" }])))
    }

    /// The port of `Vec<Sight<B>>`, stored for the API `words`, its `narrow` stated for the
    /// native API `native`.
    pub fn sight_of<const B: u32>(native: &'static str, words: &'static str) -> Port {
        Port::of::<Vec<Sight<B>>>("")
            .code(native, concat!(module_path!(), "::{narrow, to}"))
            .stored(Stored {
                types: types(words),
                input_knobs: &[PRECISION],
                ..Stored::new(1, sight_upload::<B>, sight_download::<B>)
            })
    }

    /// The port of the type holding the parts whose bits are `held`, stored for the API `words`
    /// (its `narrow` stated for the native API `native`).
    pub fn sight_variant(native: &'static str, words: &'static str, held: u32) -> Port {
        let port = match held {
            0 => sight_of::<0>(native, words),
            1 => sight_of::<1>(native, words),
            2 => sight_of::<2>(native, words),
            3 => sight_of::<3>(native, words),
            4 => sight_of::<4>(native, words),
            5 => sight_of::<5>(native, words),
            6 => sight_of::<6>(native, words),
            _ => sight_of::<7>(native, words),
        };
        let variant = mr_core::variant(move |held| sight_variant(native, words, held));
        port.parts(Parts { parts: SIGHT_PARTS, variant, stated: &["shine", "gleam", "glint"], members: false, input_knobs: &[] })
    }

    /// A port named `name` of the view as declared (holding none), stored for the API `words`
    /// (its `narrow` stated for the native API `native`).
    pub fn sight(name: &'static str, native: &'static str, words: &'static str) -> Port {
        Port { name, ..sight_variant(native, words, 0) }
    }
}

/// A node over the frame whose code asks the knob needing recompilation `precision`
/// ([`mr_core::Knobs::recompiled`]): its value at every index is the knob's value its view
/// brings, chosen when the node is made; its scalar code names it `Asked::<$knob.precision>`.
pub mod asked {
    use mr_core::{DynNode, Io, Knobs};

    /// The node, made with the knob's value.
    pub struct Asker(pub u32);

    /// The code of one value of the knob.
    pub struct Asked<const P: u32>;

    pub const CODE: &str = concat!(module_path!(), "::{Asked::<$knob.precision>::asked}");

    impl<const P: u32> Asked<P> {
        #[inline]
        pub fn asked(_: &Asker, _: [u32; 2], _: [u32; 2]) -> u32 {
            P
        }
    }

    impl DynNode for Asker {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put(0, vec![self.0; io.count()]);
        }
    }

    /// A node over the frame adding 5 to its input `x` (its third), asking no knob.
    pub struct Plain;

    pub const PLAIN: &str = concat!(module_path!(), "::{plain}");

    #[inline]
    pub fn plain(_: &Plain, _: [u32; 2], _: [u32; 2], x: &u32) -> u32 {
        x + 5
    }

    impl DynNode for Plain {
        fn call(&mut self, _: usize, io: &mut Io) {
            let x: Vec<u32> = io.input::<Vec<u32>>(2).iter().map(|x| x + 5).collect();
            io.put(0, x);
        }
    }

    /// Its node, made with the value of `precision` reaching it (0 where none does).
    pub fn new(k: &Knobs) -> Box<dyn DynNode> {
        Box::new(Asker(k.recompiled("precision").unwrap_or(0.0) as u32))
    }
}

/// Over the frame, ten times its input `last` (its third) plus its input `x` (its second): what a
/// value over a late edge began as is read off its digits.
pub mod tens {
    use mr_core::{DynNode, Io};

    /// The node.
    pub struct Tens;

    pub const CODE: &str = concat!(module_path!(), "::{tens}");

    pub const TEXT: &str = "
fn $self.tens(px: vec2<u32>, extent: vec2<u32>, x: $type.x, last: $type.last) -> u32 {
    return 10u * last + x;
}
";

    #[inline]
    pub fn tens(_: &Tens, _: [u32; 2], _: [u32; 2], x: &u32, last: &u32) -> u32 {
        10 * last + x
    }

    impl DynNode for Tens {
        fn call(&mut self, _: usize, io: &mut Io) {
            let (x, last): (&Vec<u32>, &Vec<u32>) = (io.input(1), io.input(2));
            let out: Vec<u32> = x.iter().zip(last).map(|(x, l)| 10 * l + x).collect();
            io.put(0, out);
        }
    }
}

/// How a planted writer of a colour makes and reads values of its port's type without naming
/// it: the port's stored form's `upload` and `download` (`mr_core::Stored`), found by the test.
#[derive(Clone, Copy)]
pub struct Words {
    pub upload: fn(&mr_core::Value) -> Vec<u32>,
    pub download: fn(&[u32], Option<mr_core::Value>, u32) -> mr_core::Value,
}

/// The colours `f` gives for each index of the cells the call `io` sees covers, as a value of
/// the port's type.
fn colours(words: Words, io: &Io, f: impl Fn(usize) -> crate::image::Rgb) -> mr_core::Value {
    use mr_core::Element;
    let mut out = vec![];
    io.indices().for_each(|i| f(i as usize).write(&mut out));
    (words.download)(&out, None, 0)
}

/// Over the frame: every value the bare colour [`BRIGHT`], one channel below 0, one between 0
/// and 1, one far above any top; what of it is written is its type's form.
pub struct Bright(pub Words);

/// The colour [`Bright`] gives, bare.
pub const BRIGHT: [f32; 3] = [-1.0, 0.5, 40.0];

pub const BRIGHT_CODE: &str = concat!(module_path!(), "::{bright}");

#[inline]
pub fn bright(_: &Bright, _: [u32; 2], _: [u32; 2]) -> crate::image::Rgb {
    crate::image::Rgb(BRIGHT)
}

impl DynNode for Bright {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = colours(self.0, io, |_| crate::image::Rgb(BRIGHT));
        io.put_value(0, v);
    }
}

/// Over the frame, `c` (its input 1) read at its own index: half of it, bare.
pub struct Half(pub Words);

pub const HALF_CODE: &str = concat!(module_path!(), "::{half}");

#[inline]
pub fn half(_: &Half, _: [u32; 2], _: [u32; 2], c: &crate::image::Rgb) -> crate::image::Rgb {
    crate::image::Rgb(c.map(|x| x * 0.5))
}

impl DynNode for Half {
    fn call(&mut self, _: usize, io: &mut Io) {
        use mr_core::Element;
        let c = (self.0.upload)(io.value(1).expect("its colour"));
        let v = colours(self.0, io, |i| {
            crate::image::Rgb(crate::image::Rgb::read(&c[i * 3..]).map(|x| x * 0.5))
        });
        io.put_value(0, v);
    }
}

/// A node passing every call and every question through to its node `0`, calling `1` first with
/// the index of the function called: a part's own node, watched, timed or made to fail.
pub struct Through<F>(pub Box<dyn DynNode>, pub F);

impl<F: FnMut(usize) + Send + 'static> DynNode for Through<F> {
    fn call(&mut self, function: usize, io: &mut Io) {
        (self.1)(function);
        self.0.call(function, io);
    }
    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        self.0.extents()
    }
    fn hands_on(&self) -> bool {
        self.0.hands_on()
    }
    fn words_version(&self) -> u64 {
        self.0.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.0.words()
    }
    fn words_since(&self, since: u64) -> Vec<Option<Vec<u32>>> {
        self.0.words_since(since)
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        self.0.grow(read)
    }
    fn grow_reads(&self) -> Vec<usize> {
        self.0.grow_reads()
    }
    fn refusal_reads(&self) -> Vec<usize> {
        self.0.refusal_reads()
    }
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        self.0.refused(read)
    }
    fn takes_words(&self) -> bool {
        self.0.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0.take_words(words);
    }
}

/// The first native API of `lib` and its first API of text: the APIs of a planted [`list`].
pub fn apis(lib: &mr_core::Library) -> (&'static str, &'static str) {
    let api = |native: bool| lib.apis().iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    (api(true), api(false))
}

/// A node writing its words at its output 0 when called: a planted size.
pub struct Given(pub Vec<u32>);

impl DynNode for Given {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, self.0.clone());
    }
}

/// A component giving `words` once, pure, in the native API of `apis`, at its output `size` (a
/// planted [`list`]).
pub fn size(words: &'static [u32], apis: (&'static str, &'static str)) -> mr_core::Component {
    let f = mr_core::FnDecl {
        writes: vec![mr_core::Write::Output { port: 0, how: mr_core::Out::One }],
        apis: vec![apis.0],
        ..mr_core::FnDecl::new("size", mr_core::Domain::Once)
    };
    mr_core::Component {
        outputs: vec![list("size", apis)],
        functions: vec![f],
        ..mr_core::Component::new("A planted size.", mr_core::node_maker(move |_| Box::new(Given(words.to_vec()))))
    }
}

/// A pure function over the planted [`frame`] (stated by input 0) in both `apis`, reading the
/// inputs `reads` at its own index and writing output 0.
pub fn over_frame(name: &'static str, reads: &[usize], apis: (&'static str, &'static str)) -> mr_core::FnDecl {
    use mr_core::{Access, Domain, Extent, Out, Read, Write};
    mr_core::FnDecl {
        reads: reads.iter().map(|&input| Read::Input { input, how: Access::AtOwn }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis.0, apis.1],
        ..mr_core::FnDecl::new(name, Domain::Grid(Extent { input: 0, shape: &FRAME }))
    }
}

/// A planted count, its scatter combining by the sum of whole numbers (`u32 sum`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Count(pub u32);

/// A planted weight, its scatter combining by the sum of floats (`f32 sum`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weight(pub f32);

/// A planted element stating a combine no API's extension holds (`nowhere`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stray(pub u32);

/// A planted count whose sum it states as ordered (as though the order values land in
/// mattered).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ordered(pub u32);

/// What a planted element of one word is.
const PLANTED: mr_core::Category = mr_core::Category::new("planted", "A planted element of one word.");

/// A combine named `name` whose empty element is zero.
const fn combined(name: &'static str, ordered: bool) -> Option<mr_core::Combining> {
    Some(mr_core::Combining { name, ordered, each_word: false, empty: &[0] })
}

/// The [`Element`](mr_core::Element) of a planted type of one word, combined as `$combine` says;
/// `$stated` what else it states.
macro_rules! one_word {
    ($t:ident, $combine:expr, $to:expr, $from:expr $(, $stated:item)*) => {
        impl mr_core::Element for $t {
            const WORDS: usize = 1;
            const TYPES: &'static [ApiType] = &[];
            const CATEGORY: mr_core::Category = PLANTED;
            const COMBINE: Option<mr_core::Combining> = $combine;
            $($stated)*
            #[inline]
            fn write(&self, out: &mut Vec<u32>) {
                out.push($to(self.0));
            }
            #[inline]
            fn read(words: &[u32]) -> Self {
                $t($from(words[0]))
            }
        }
    };
}
/// Planted elements of several words: a colour (three `f32`, summed each), a pair of whole
/// numbers (summed each), and that pair stating its sum as of the whole element.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tint(pub [f32; 3]);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pair(pub [u32; 2]);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lump(pub [u32; 2]);

/// The [`Element`](mr_core::Element) of a planted type of `$n` words, each a `$number` named as
/// `$field`, summed by `$sum`, stated word by word if `$each_word`.
macro_rules! several_words {
    ($t:ident, $n:literal, $number:ident, [$(($field:literal, $word:literal)),*], $sum:literal, $each_word:literal, $to:expr, $from:expr) => {
        impl mr_core::Element for $t {
            const WORDS: usize = $n;
            const TYPES: &'static [ApiType] = &[];
            const CATEGORY: mr_core::Category = PLANTED;
            const FIELDS: &'static [mr_core::Field] =
                &[$(mr_core::Field { name: $field, word: $word, number: mr_core::Number::$number }),*];
            const COMBINE: Option<mr_core::Combining> = Some(mr_core::Combining {
                name: $sum,
                ordered: false,
                each_word: $each_word,
                empty: &[0; $n],
            });
            #[inline]
            fn write(&self, out: &mut Vec<u32>) {
                out.extend(self.0.map($to));
            }
            #[inline]
            fn read(words: &[u32]) -> Self {
                $t(std::array::from_fn(|k| $from(words[k])))
            }
        }
    };
}
several_words!(Tint, 3, F32, [("x", 0), ("y", 1), ("z", 2)], "f32 sum", true, f32::to_bits, f32::from_bits);
several_words!(Pair, 2, U32, [("x", 0), ("y", 1)], "u32 sum", true, |v: u32| v, |w: u32| w);
several_words!(Lump, 2, U32, [("x", 0), ("y", 1)], "u32 sum", false, |v: u32| v, |w: u32| w);
one_word!(Count, combined("u32 sum", false), |v: u32| v, |w: u32| w);
one_word!(Weight, combined("f32 sum", false), f32::to_bits, f32::from_bits);
one_word!(Stray, combined("nowhere", false), |v: u32| v, |w: u32| w);
one_word!(Ordered, combined("u32 sum", true), |v: u32| v, |w: u32| w);

/// Scalar code of a list of planted elements over a grid or of items (`Vec<T>`).
pub mod elements {
    use mr_core::Element;

    pub const CODE: &str = concat!(module_path!(), "::{at, scattered}");

    #[inline]
    pub fn at<T>(v: &Vec<T>, i: usize) -> &T {
        &v[i]
    }

    /// At each index what `f` says landed there, else the element of zero words.
    #[inline]
    pub fn scattered<T: Element>(extent: [u32; 2], mut f: impl FnMut(u32) -> Option<T>) -> Vec<T> {
        let zero = vec![0; T::WORDS];
        (0..super::count(extent) as u32).map(|k| f(k).unwrap_or_else(|| T::read(&zero))).collect()
    }
}

/// A port of a list of planted elements `T` (stating `T`'s measure, combine and generators), in the API `native`, its
/// scalar code [`elements`]', and in `device`, its type there named `named`.
pub fn elements<T: mr_core::Element>(name: &'static str, (native, device): (&'static str, &'static str), named: &'static str) -> Port {
    fn upload<T: mr_core::Element>(v: &Value) -> Vec<u32> {
        let mut words = vec![];
        v.downcast_ref::<Vec<T>>().expect("a list of its elements").iter().for_each(|e| e.write(&mut words));
        words
    }
    fn download<T: mr_core::Element>(w: &[u32], _: Option<Value>, _: u32) -> Value {
        Box::new(w.chunks(T::WORDS).map(T::read).collect::<Vec<T>>())
    }
    Port::of::<Vec<T>>(name)
        .stored(Stored {
            types: types(device, named),
            measure: mr_core::measure_of::<T>(),
            fields: T::FIELDS,
            combine: T::COMBINE,
            ..Stored::new(T::WORDS, upload::<T>, download::<T>)
        })
        .code(native, elements::CODE)
        .generators(T::GENERATORS)
}

/// Where `sum` puts `v`: index v % 8, as a count v and a weight v / 4.
pub fn sum_of(v: u32) -> (u32, Count, Weight) {
    (v % 8, Count(v), Weight(v as f32 / 4.0))
}

/// Over a grid, `v` read at its own index: each v of the cells it covers into `count` and
/// `weight` at [`sum_of`], summed as their types state.
pub struct Sum;

pub const SUM: &str = concat!(module_path!(), "::{sum}");

#[inline]
pub fn sum(_: &Sum, _: [u32; 2], _: [u32; 2], v: &u32, count: &mut Vec<(u32, f32, Count)>, weight: &mut Vec<(u32, f32, Weight)>) {
    let (i, c, w) = sum_of(*v);
    count.push((i, 0.0, c));
    weight.push((i, 0.0, w));
}

/// The colour and pair [`Mix`] adds for `v`.
pub fn mix_of(v: u32) -> (Tint, Pair) {
    let f = v as f32;
    (Tint([f * 0.1, f * 0.7, f * 1.3]), Pair([v, v * v]))
}

/// As [`Sum`], each v also into `tint` and `pair`, elements of several words ([`mix_of`]).
pub struct Mix;

pub const MIX: &str = concat!(module_path!(), "::{mix}");

#[inline]
pub fn mix(
    _: &Mix,
    _: [u32; 2],
    _: [u32; 2],
    v: &u32,
    count: &mut Vec<(u32, f32, Count)>,
    tint: &mut Vec<(u32, f32, Tint)>,
    pair: &mut Vec<(u32, f32, Pair)>,
) {
    let (i, c, _) = sum_of(*v);
    let (t, p) = mix_of(*v);
    count.push((i, 0.0, c));
    tint.push((i, 0.0, t));
    pair.push((i, 0.0, p));
}

impl DynNode for Mix {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let n = count(io.extent);
        let (mut counts, mut tints, mut pairs) =
            (vec![Count(0); n], vec![Tint::default(); n], vec![Pair::default(); n]);
        for i in io.indices() {
            let (at, c, _) = sum_of(v[i as usize]);
            let (t, p) = mix_of(v[i as usize]);
            let at = at as usize;
            counts[at].0 += c.0;
            tints[at].0 = std::array::from_fn(|k| tints[at].0[k] + t.0[k]);
            pairs[at].0 = std::array::from_fn(|k| pairs[at].0[k] + p.0[k]);
        }
        io.put(0, counts);
        io.put(1, tints);
        io.put(2, pairs);
    }
}

impl DynNode for Sum {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let count = count(io.extent);
        let (mut counts, mut weights) = (vec![Count(0); count], vec![Weight(0.0); count]);
        for i in io.indices() {
            let (i, c, w) = sum_of(v[i as usize]);
            counts[i as usize].0 += c.0;
            weights[i as usize].0 += w.0;
        }
        io.put(0, counts);
        io.put(1, weights);
    }
}

/// The type named `name` in code of `api` (built in), made once for each.
fn types(api: &'static str, name: &'static str) -> &'static [ApiType] {
    static MADE: std::sync::Mutex<Vec<&'static [ApiType]>> = std::sync::Mutex::new(vec![]);
    let mut made = MADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(t) = made.iter().find(|t| (t[0].api, t[0].name) == (api, name)) {
        return t;
    }
    let t: &'static [ApiType] = Box::leak(Box::new([ApiType { api, name, decls: "" }]));
    made.push(t);
    t
}

/// Node types with all a check needs of one, so that a test of the checks has the same subject,
/// at the same cost, however the library grows ([`library`](changing::library)): a generator of
/// readings ([`SOURCE`](changing::SOURCE): [`MANY`](changing::MANY) numbers, about half of them
/// changed each frame), the reference giving each as a level ([`WHOLE`](changing::WHOLE): a quarter
/// of it, of the frame's readings alone), a technique giving them from its state, set once a
/// frame by its function [`TAKE`](changing::TAKE) ([`KEPT`](changing::KEPT): exact; the more
/// frames' readings it misses, natively, the lower it scores), and the same giving each level
/// [`OFF`](changing::OFF) rounding steps up, as it states ([`ROUNDED`](changing::ROUNDED)). For
/// the measure of how a component settles, three that need time, native ([`TIRING`](changing::TIRING),
/// [`CALMING`](changing::CALMING), [`SUMMED`](changing::SUMMED)), and one going to its result by
/// known steps ([`NEARING`](changing::NEARING)).
pub mod changing {
    use std::any::TypeId;

    use mr_core::known::{Expect, Frame, Known, given};
    use mr_core::{
        Access, Component, Departs, Difference, Domain, DynNode, EdgeOf, Extent, FnDecl, InputOf, Io, KnobDecl, Library, Loss, MetaField, Mode, NodeType, Out, OutputOf, Port, Read,
        Shape, Write,
    };

    use super::{ApiType, PLANTED, apis, dropping, elements};

    pub const SOURCE: &str = "planted_source";
    pub const WHOLE: &str = "planted_whole";
    pub const KEPT: &str = "planted_kept";
    pub const ROUNDED: &str = "planted_rounded";
    pub const GROWING: &str = "planted_growing";
    /// Gives the levels, all of them wrong from its frame [`TIRED`] on.
    pub const TIRING: &str = "planted_tiring";
    pub const TIRED: u32 = 10;
    /// Gives the levels [`EXCITED`] rounding steps up in the first frame of new readings, and half as
    /// many each frame they stay.
    pub const CALMING: &str = "planted_calming";
    pub const EXCITED: u32 = 64;
    /// Adds the readings to its sums of the frame before, through a number holding none past 2^24
    /// exactly; its reference adds them exactly.
    pub const SUMMED: &str = "planted_summed";
    const SUMS: &str = "planted_sums";
    /// Goes an eighth of the way to its amounts each frame, as its reference does; its amounts
    /// ([`AMOUNTS`]) are [`STEP`] more at the next seed, so all it does in eight frames is exact.
    pub const NEARING: &str = "planted_nearing";
    const NEARED: &str = "planted_neared";
    const AMOUNTS: &str = "planted_amounts";
    pub const STEP: u32 = 8u32.pow(7);

    /// The function of [`KEPT`] writing its state.
    pub const TAKE: usize = 0;
    /// How many readings a frame has (the code in text says the number too).
    pub const MANY: usize = 64;
    /// How many rounding steps a level of [`ROUNDED`] is off (its code says the number too).
    pub const OFF: u64 = 3;

    /// The knob of [`GROWING`]: how many rounding steps its levels are off, which it states of
    /// the default and [`STATED`], and not of [`UNSTATED`].
    pub const STEPS_OFF: KnobDecl = KnobDecl {
        name: "off",
        default: Some(1.0),
        doc: "how many rounding steps a level is off",
        modes: &[Mode { value: 1.0, name: "little" }, Mode { value: STATED, name: "more" }, Mode { value: UNSTATED, name: "most" }],
        ..KnobDecl::NONE
    };
    pub const STATED: f64 = 4.0;
    pub const UNSTATED: f64 = 16.0;

    /// A reading: a whole number a quarter of which is exact.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Reading(pub u32);

    /// A level, told from another by rounding steps.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Level(pub f32);

    one_word!(Reading, None, |v: u32| v, |w: u32| w, const GENERATORS: &'static [&'static str] = &[SOURCE];);
    one_word!(Level, None, f32::to_bits, f32::from_bits,
        const MEASURE: Option<fn(&Level, &Level) -> Vec<Difference>> = Some(|a, b| {
            let steps = mr_core::math::rounding_steps(a.0, b.0);
            if a.0.to_bits() == b.0.to_bits() { vec![] } else { vec![Difference { kind: "level", steps: Some(steps) }] }
        }););

    /// An amount, told from another by how much they differ.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Amount(pub u32);

    one_word!(Amount, None, |v: u32| v, |w: u32| w, const GENERATORS: &'static [&'static str] = &[AMOUNTS];,
        const MEASURE: Option<fn(&Amount, &Amount) -> Vec<Difference>> = Some(|a, b| {
            if a == b { vec![] } else { vec![Difference { kind: "amount", steps: Some(a.0.abs_diff(b.0).into()) }] }
        }););

    /// The level of reading `r`, `off` rounding steps up.
    fn level(r: u32, off: u32) -> Level {
        Level(f32::from_bits((r as f32 * 0.25).to_bits() + off))
    }

    struct Source {
        seed: u32,
        frame: i32,
        readings: Vec<u32>,
    }

    impl DynNode for Source {
        fn call(&mut self, _: usize, io: &mut Io) {
            for (i, r) in self.readings.iter_mut().enumerate() {
                let drawn = crate::random::hash3(self.seed, i as i32, self.frame, 0);
                if self.frame == 0 || drawn & 1 == 0 {
                    *r = 1 + (drawn >> 1) % (1 << 20);
                }
            }
            self.frame += 1;
            io.put(0, self.readings.iter().map(|r| Reading(*r)).collect::<Vec<_>>());
        }
    }

    struct Whole;

    impl DynNode for Whole {
        fn call(&mut self, _: usize, io: &mut Io) {
            let levels: Vec<Level> = io.input::<Vec<Reading>>(0).iter().map(|r| level(r.0, 0)).collect();
            io.put(0, levels);
        }
    }

    struct Kept {
        kept: Vec<u32>,
        version: u64,
        off: u32,
    }

    impl DynNode for Kept {
        fn call(&mut self, f: usize, io: &mut Io) {
            if f == TAKE {
                self.kept = io.input::<Vec<Reading>>(0).iter().map(|r| r.0).collect();
                self.version += 1;
                return;
            }
            io.put(0, io.indices().map(|i| level(self.kept[i as usize], self.off)).collect::<Vec<_>>());
        }
        fn words_version(&self) -> u64 {
            self.version
        }
        fn words(&self) -> Vec<Vec<u32>> {
            vec![self.kept.clone()]
        }
    }

    /// The code giving each level `$off` rounding steps up.
    macro_rules! give {
        ($off:expr) => {
            concat!(
                "
@group(0) @binding($bind.0) var<storage, read_write> $self.kept: array<u32>;
fn $self.take() {
    for (var i = 0u; i < 64u; i++) { $self.kept[i] = $any.readings(i); }
}
fn $self.give(px: vec2<u32>, extent: vec2<u32>) -> f32 {
    return bitcast<f32>(bitcast<u32>(f32($self.kept[px.x]) * 0.25) + ",
                $off,
                ");
}
"
            )
        };
    }

    /// One row, an index per reading.
    static EACH: Shape = Shape::new(|words| [words.len() as u32, 1]);

    fn readings() -> Port {
        elements::<Reading>("readings", apis(&crate::library()), "u32")
    }

    fn levels() -> Port {
        elements::<Level>("levels", apis(&crate::library()), "f32")
    }

    fn once(name: &'static str, reads: Vec<Read>, writes: Vec<Write>) -> FnDecl {
        FnDecl { reads, writes, apis: vec![apis(&crate::library()).0], ..FnDecl::new(name, Domain::Once) }
    }

    const ALL: Read = Read::Input { input: 0, how: Access::AtAny };
    const ONE: Write = Write::Output { port: 0, how: Out::One };

    /// The generator [`SOURCE`].
    pub fn source() -> Component {
        Component {
            outputs: vec![readings()],
            knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which readings", ..Default::default() }],
            functions: vec![once("read", vec![Read::State], vec![Write::State, ONE])],
            meta: &[("is", "generator")],
            ..Component::new(
                "Planted: readings, about half of them changed each frame.",
                mr_core::node_maker(|k| Box::new(Source { seed: k.get("seed") as u32, frame: 0, readings: vec![0; MANY] })),
            )
        }
    }

    fn whole() -> Component {
        let known = || {
            let frame = |r: [u32; 3], l: [f32; 3]| Frame {
                inputs: vec![given(r.map(Reading).to_vec())],
                expect: vec![Some(Expect::stored(l.map(Level).to_vec()))],
            };
            let three = |name, r, l| Known { name, at: vec![], frames: vec![frame(r, l)] };
            vec![three("quarters", [4, 6, 1], [1.0, 1.5, 0.25]), three("others", [2, 8, 3], [0.5, 2.0, 0.75])]
        };
        Component {
            inputs: vec![readings()],
            outputs: vec![levels()],
            functions: vec![once("give", vec![ALL], vec![ONE])],
            meta: &[("is", "reference")],
            known: mr_core::known_maker(known),
            ..Component::new("Planted: each reading's level.", mr_core::node_maker(|_| Box::new(Whole)))
        }
    }

    /// The technique [`KEPT`], or with levels `off` by its `code`, stated as `loss`, [`ROUNDED`].
    fn kept(off: u64, code: &'static str, loss: Loss) -> Component {
        let (native, device) = apis(&crate::library());
        let take = FnDecl { apis: vec![native, device], ..once("take", vec![ALL], vec![Write::State]) };
        let give = FnDecl {
            reads: vec![Read::State],
            writes: vec![ONE],
            apis: vec![native, device],
            ..FnDecl::new("give", Domain::Grid(Extent { input: 0, shape: &EACH }))
        };
        Component {
            inputs: vec![readings()],
            outputs: vec![levels()],
            functions: vec![take, give],
            code: vec![(device, code)],
            meta: &[("is", "technique")],
            loss,
            ..Component::new(
                "Planted: the levels of the readings it took last.",
                mr_core::node_maker(move |_| Box::new(Kept { kept: vec![0; MANY], version: 0, off: off as u32 })),
            )
        }
    }

    /// The technique [`GROWING`]: [`KEPT`] with levels off by its knob [`STEPS_OFF`].
    fn growing() -> Component {
        const OFF_BY: &[(&str, u64)] = &[("cpu", STATED as u64), ("gpu", STATED as u64)];
        let loss = Loss::RoundingAt(&[("cpu", 1), ("gpu", 1)], &[(Departs::Knob("off", STATED), OFF_BY)]);
        Component {
            knobs: vec![STEPS_OFF],
            new: mr_core::node_maker(|k| Box::new(Kept { kept: vec![0; MANY], version: 0, off: k.get("off") as u32 })),
            ..kept(0, give!("u32($knob.off)"), loss)
        }
    }

    /// Its frame's number, and the readings of the frame before with how many frames they stayed.
    #[derive(Default)]
    struct Timed {
        tires: bool,
        frame: u32,
        last: Vec<Reading>,
        stayed: u32,
    }

    impl DynNode for Timed {
        fn call(&mut self, _: usize, io: &mut Io) {
            let readings = io.input::<Vec<Reading>>(0).clone();
            self.frame += 1;
            self.stayed = if readings == self.last { self.stayed + 1 } else { 0 };
            let off = match self.tires {
                true => u32::from(self.frame >= TIRED),
                false => EXCITED.checked_shr(self.stayed).unwrap_or(0),
            };
            io.put(0, readings.iter().map(|r| level(r.0, off)).collect::<Vec<_>>());
            self.last = readings;
        }
    }

    /// The technique [`TIRING`], or [`CALMING`].
    fn timed(tires: bool) -> Component {
        Component {
            inputs: vec![readings()],
            outputs: vec![levels()],
            functions: vec![once("give", vec![Read::State, ALL], vec![Write::State, ONE])],
            meta: &[("is", "technique")],
            loss: Loss::Design,
            settles: Some(128),
            ..Component::new(
                "Planted: levels as right as its frame, or the frames its readings stayed, let them be.",
                mr_core::node_maker(move |_| Box::new(Timed { tires, ..Timed::default() })),
            )
        }
    }

    struct Sums(fn(u32, u32) -> u32);

    impl DynNode for Sums {
        fn call(&mut self, _: usize, io: &mut Io) {
            let sums: Vec<Reading> = io.input::<Vec<Reading>>(0).iter().zip(io.input::<Vec<Reading>>(1)).map(|(r, s)| Reading(self.0(r.0, s.0))).collect();
            io.put(0, sums);
        }
    }

    impl Sums {
        fn exact(r: u32, sum: u32) -> u32 {
            r + sum
        }
        fn narrow(r: u32, sum: u32) -> u32 {
            (r as f32 + sum as f32) as u32
        }
    }

    /// The technique [`SUMMED`], or its reference.
    fn sums(reference: bool) -> Component {
        let known = || {
            let three = |name, r: [u32; 3], last: [u32; 3], sum: [u32; 3]| {
                let inputs = [r, last].map(|v| given(v.map(Reading).to_vec())).into();
                Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(sum.map(Reading).to_vec()))] }] }
            };
            vec![three("small", [4, 6, 1], [1, 0, 9], [5, 6, 10]), three("past 2^24", [1, 2, 3], [1 << 24, 0, 1 << 25], [(1 << 24) + 1, 2, (1 << 25) + 3])]
        };
        let last = Read::Input { input: 1, how: Access::AtAny };
        let mut sums = readings();
        sums.name = "sums";
        let c = Component {
            inputs: vec![readings(), { let mut last = readings().starts_as("readings"); last.name = "last"; last }],
            outputs: vec![sums],
            functions: vec![once("add", vec![ALL, last], vec![ONE])],
            meta: if reference { &[("is", "reference")] } else { &[("is", "technique")] },
            ..Component::new(
                "Planted: the readings added to the sums of the frame before.",
                mr_core::node_maker(move |_| Box::new(Sums(if reference { Sums::exact } else { Sums::narrow }))),
            )
        };
        if reference { Component { known: mr_core::known_maker(known), ..c } } else { Component { loss: Loss::Design, settles: Some(32), ..c } }
    }

    fn amounts(name: &'static str) -> Port {
        let mut port = elements::<Amount>("amounts", apis(&crate::library()), "u32");
        port.name = name;
        port
    }

    struct Rising(u32);

    impl DynNode for Rising {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put(0, (0..4).map(|i| Amount(i + self.0 * STEP)).collect::<Vec<_>>());
        }
    }

    /// The generator [`AMOUNTS`].
    fn rising() -> Component {
        Component {
            outputs: vec![amounts("amounts")],
            knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "how many steps high", ..Default::default() }],
            functions: vec![once("rise", vec![], vec![ONE])],
            meta: &[("is", "generator")],
            ..Component::new(
                "Planted: amounts, the same every frame, a step higher at the next seed.",
                mr_core::node_maker(|k| Box::new(Rising(k.get("seed") as u32 % 64))),
            )
        }
    }

    struct Nearing;

    impl DynNode for Nearing {
        fn call(&mut self, _: usize, io: &mut Io) {
            let near = |(a, l): (&Amount, &Amount)| Amount((i64::from(l.0) + (i64::from(a.0) - i64::from(l.0)) / 8) as u32);
            let all: Vec<Amount> = io.input::<Vec<Amount>>(0).iter().zip(io.input::<Vec<Amount>>(1)).map(near).collect();
            io.put(0, all);
        }
    }

    /// The technique [`NEARING`], or its reference.
    fn nearing(reference: bool) -> Component {
        let known = || {
            let two = |name, a: [u32; 2], last: [u32; 2], near: [u32; 2]| {
                let inputs = [a, last].map(|v| given(v.map(Amount).to_vec())).into();
                Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(near.map(Amount).to_vec()))] }] }
            };
            vec![two("up", [8, 80], [0, 0], [1, 10]), two("down", [0, 5], [64, 5], [56, 5])]
        };
        let last = Read::Input { input: 1, how: Access::AtAny };
        let c = Component {
            inputs: vec![amounts("amounts"), amounts("last").starts_as("amounts")],
            outputs: vec![amounts("near")],
            functions: vec![once("near", vec![ALL, last], vec![ONE])],
            meta: if reference { &[("is", "reference")] } else { &[("is", "technique")] },
            ..Component::new("Planted: an eighth of the way from its last amounts to those given.", mr_core::node_maker(|_| Box::new(Nearing)))
        };
        if reference { Component { known: mr_core::known_maker(known), ..c } } else { Component { settles: Some(8), ..c } }
    }

    /// This crate's library with these node types and components, last.
    pub fn library() -> Library {
        let mut lib = crate::library();
        lib.types_mut().extend([
            ("planted_readings", (|| NodeType {
                doc: "Gives readings.",
                is: Some(TypeId::of::<Source>()),
                outputs: vec![OutputOf::new("readings", EdgeOf::of::<Vec<Reading>>())],
                form: &[MetaField::IS_SOURCE],
                ..Default::default()
            }) as mr_core::MakeNodeType),
            ("planted_levels", || NodeType {
                doc: "Gives readings as levels.",
                is: Some(TypeId::of::<Whole>()),
                inputs: vec![InputOf::new("readings", EdgeOf::of::<Vec<Reading>>())],
                outputs: vec![OutputOf::new("levels", EdgeOf::of::<Vec<Level>>())],
                form: &[MetaField::IS_COMPARED],
                ..Default::default()
            }),
            ("planted_rising", || NodeType {
                doc: "Gives amounts.",
                is: Some(TypeId::of::<Rising>()),
                outputs: vec![OutputOf::new("amounts", EdgeOf::of::<Vec<Amount>>())],
                form: &[MetaField::IS_SOURCE],
                ..Default::default()
            }),
            ("planted_nears", || NodeType {
                doc: "Goes from the amounts of the frame before towards those given.",
                is: Some(TypeId::of::<Nearing>()),
                inputs: ["amounts", "last"].map(|name| InputOf::new(name, EdgeOf::of::<Vec<Amount>>())).into(),
                outputs: vec![OutputOf::new("near", EdgeOf::of::<Vec<Amount>>())],
                of: vec![("near", vec!["amounts"])],
                form: &[MetaField::IS_COMPARED],
                ..Default::default()
            }),
            ("planted_summing", || NodeType {
                doc: "Adds readings to those summed the frame before.",
                is: Some(TypeId::of::<Sums>()),
                inputs: ["readings", "last"].map(|name| InputOf::new(name, EdgeOf::of::<Vec<Reading>>())).into(),
                outputs: vec![OutputOf::new("sums", EdgeOf::of::<Vec<Reading>>())],
                of: vec![("sums", vec!["readings"])],
                form: &[MetaField::IS_COMPARED],
                ..Default::default()
            }),
        ]);
        lib.components_mut().extend([
            (SOURCE, mr_core::component_of::<Source>(source)),
            (WHOLE, mr_core::component_of::<Whole>(whole)),
            (KEPT, mr_core::component_of::<Whole>(|| kept(0, give!("0u"), Loss::None))),
            (ROUNDED, mr_core::component_of::<Whole>(|| kept(OFF, give!("3u"), Loss::Rounding(&[("cpu", OFF), ("gpu", OFF)])))),
            (GROWING, mr_core::component_of::<Whole>(growing)),
            (TIRING, mr_core::component_of::<Whole>(|| timed(true))),
            (CALMING, mr_core::component_of::<Whole>(|| timed(false))),
            (SUMS, mr_core::component_of::<Sums>(|| sums(true))),
            (AMOUNTS, mr_core::component_of::<Rising>(rising)),
            (NEARED, mr_core::component_of::<Nearing>(|| nearing(true))),
            (NEARING, mr_core::component_of::<Nearing>(|| nearing(false))),
            (SUMMED, mr_core::component_of::<Sums>(|| sums(false))),
        ]);
        lib
    }

    /// [`library`], [`KEPT`] missing the frames' readings `drops` says ([`dropping`]).
    pub fn losing(drops: fn(u32, usize) -> bool) -> Library {
        dropping(library(), KEPT, TAKE, drops)
    }
}

/// Planted writers of bare colour over the frame, forming nothing of what they write: every value
/// [`struct@Bright`]'s ([`bright`](bare::bright)), and an effect halving each colour it reads
/// at its own index ([`half`](bare::half)). The colour, the frame's port and the APIs are found
/// by what they are: a writer over the frame of a type stating a form in the library, the native
/// API and the API of text.
pub mod bare {
    use mr_core::{Access, Component, Domain, Extent, FnDecl, Library, Out, Port, Read, Write};

    use super::{BRIGHT_CODE, Bright, HALF_CODE, Half, Words, apis};

    /// The names [`bright`] and [`half`] have in [`library`].
    pub const ABOVE: &str = "bright";
    pub const HALVED: &str = "half";

    /// What the library has: the colour port, the frame's port and its domain, the frame's
    /// input type, the form's knob, the native API and the API of text.
    pub struct Found {
        pub colour: Port,
        pub view: Port,
        pub domain: Domain,
        pub input: String,
        pub knob: &'static str,
        pub apis: (&'static str, &'static str),
    }

    pub fn found() -> &'static Found {
        static FOUND: std::sync::OnceLock<Found> = std::sync::OnceLock::new();
        FOUND.get_or_init(|| {
            let lib = crate::library();
            let made = lib.made();
            let types = mr_core::input::stored_types(&lib);
            let writer = |c: &Component| {
                let Domain::Grid(Extent { input: view, shape }) = c.functions.first()?.domain else { return None };
                let colour = c.outputs.first().filter(|p| p.stored.as_ref().is_some_and(|s| s.form.is_some()))?;
                let knob = colour.stored.as_ref()?.form?.knobs.first()?.0;
                let view = c.inputs[view].clone();
                let input = types.iter().find(|(_, p)| p.ty == view.ty)?.0.clone();
                Some(Found {
                    colour: Port { name: "colour", carries: vec![], ..colour.clone() },
                    view: Port { name: "view", ..view },
                    domain: Domain::Grid(Extent { input: 0, shape }),
                    input,
                    knob,
                    apis: apis(&lib),
                })
            };
            made.parts.iter().find_map(|p| writer(&p.component)).expect("a writer over the frame of a type stating a form")
        })
    }

    fn words() -> Words {
        let s = found().colour.stored.as_ref().expect("stored");
        Words { upload: s.upload, download: s.download }
    }

    fn over_frame(name: &'static str, reads: Vec<Read>) -> FnDecl {
        let (native, text) = found().apis;
        FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], apis: vec![native, text], ..FnDecl::new(name, found().domain) }
    }

    pub fn bright() -> Component {
        let f = found();
        Component {
            inputs: vec![f.view.clone()],
            outputs: vec![f.colour.clone()],
            functions: vec![over_frame("bright", vec![])],
            code: vec![(f.apis.0, BRIGHT_CODE), (f.apis.1, BRIGHT_TEXT)],
            ..Component::new("A planted writer of a bare colour.", mr_core::node_maker(|_| Box::new(Bright(words()))))
        }
    }

    const BRIGHT_TEXT: &str = "
fn $self.bright(px: vec2<u32>, extent: vec2<u32>) -> Rgb {
    return Rgb(-1.0, 0.5, 40.0);
}
";

    pub fn half() -> Component {
        let f = found();
        Component {
            inputs: vec![f.view.clone(), f.colour.clone()],
            outputs: vec![f.colour.clone().carries("colour")],
            functions: vec![over_frame("half", vec![Read::Input { input: 1, how: Access::AtOwn }])],
            code: vec![(f.apis.0, HALF_CODE), (f.apis.1, HALF_TEXT)],
            ..Component::new("A planted reader halving a colour, bare.", mr_core::node_maker(|_| Box::new(Half(words()))))
        }
    }

    const HALF_TEXT: &str = "
fn $self.half(px: vec2<u32>, extent: vec2<u32>, c: Rgb) -> Rgb {
    return Rgb(0.5 * c.x, 0.5 * c.y, 0.5 * c.z);
}
";

    /// This crate's library with [`bright`] and [`half`], last.
    pub fn library() -> Library {
        let mut lib = crate::library();
        lib.components_mut().extend([(ABOVE, mr_core::component_maker(bright)), (HALVED, mr_core::component_maker(half))]);
        lib
    }
}
