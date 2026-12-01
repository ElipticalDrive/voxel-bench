//! Shapes planted by this crate's tests (`tests/shapes.rs`, `tests/rounds.rs`), compiled into the library only
//! with the feature `planted` (the crate's own tests turn it on), so that code the scalar API
//! builds can call them as it calls parts' code. Not parts: no directory, in no list of the
//! library; the tests declare the components around these node objects.
// The scalar convention passes the carried value (`&Vec<u32>`) and one argument per read and write.
#![allow(clippy::ptr_arg, clippy::too_many_arguments)]

use mr_core::{DynNode, Io};

/// The planted flat grid stated from a size's words (width, height): one row of one index per
/// pixel.
pub fn flat(words: &[u32]) -> [u32; 2] {
    match words {
        [w, h, ..] => [w * h, 1],
        _ => [0, 1],
    }
}

/// The planted frame stated from a size's words: one index per pixel, row by row.
pub fn frame(words: &[u32]) -> [u32; 2] {
    match words {
        [w, h, ..] => [*w, *h],
        _ => [0, 0],
    }
}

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
    pub fn collect(extent: [u32; 2], rows: [u32; 2], mut f: impl FnMut([u32; 2]) -> u32) -> Vec<u32> {
        (rows[0]..rows[1]).flat_map(|y| (0..extent[0]).map(move |x| [x, y])).map(&mut f).collect()
    }

    #[inline]
    pub fn scattered(extent: [u32; 2], mut f: impl FnMut(u32) -> Option<u32>) -> Vec<u32> {
        (0..super::count(extent) as u32).map(|k| f(k).unwrap_or(0)).collect()
    }
}

/// Scalar code of a list of `u32` over a grid, row by row (written, not read at an index).
pub mod frame {
    pub const CODE: &str = concat!(module_path!(), "::{collect}");

    #[inline]
    pub fn collect(extent: [u32; 2], rows: [u32; 2], f: impl FnMut([u32; 2]) -> u32) -> Vec<u32> {
        super::grid::collect(extent, rows, f)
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
        let (w, rows) = (io.extent[0], io.rows);
        let v: Vec<u32> = (rows[0] * w..rows[1] * w).map(|i| (i * 7 + 3) % 61).collect();
        io.put(0, v);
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
        let v: Vec<u32> = (0..count(io.extent) as u32).map(|i| (i * 5 + 2) % 53).collect();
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
        let w = io.extent[0] as usize;
        let v = &v[io.rows[0] as usize * w..io.rows[1] as usize * w];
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
/// counted. Once: `total` = the count.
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

impl DynNode for Tally {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 1 {
            io.put(2, vec![self.odd]);
            return;
        }
        let v: &Vec<u32> = io.input(0);
        let b: &Vec<u32> = io.input(1);
        let (w, rows) = (io.extent[0], io.rows);
        let (mut out, mut odd) = (vec![], vec![]);
        for i in rows[0] * w..rows[1] * w {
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
        io.put(0, m[..count(io.extent).min(m.len())].to_vec());
    }
}

/// Where `spot` puts a nonzero `v`: index v % 8 at distance (37 v mod 61) + v / 1024 (no two
/// values equally near).
pub fn spot_of(v: u32) -> (u32, f32) {
    (v % 8, ((v * 37) % 61) as f32 + v as f32 / 1024.0)
}

/// Over a grid, `v` read at its own index: each nonzero v into `near` at [`spot_of`], nearest
/// wins; its keys handed where the system asks.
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
        for &v in v.iter().take(count).filter(|&&v| v != 0) {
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
