//! Shapes planted by this crate's tests (`tests/shapes.rs`), compiled into the library only
//! with the feature `planted` (the crate's own tests turn it on), so that code the scalar API
//! builds can call them as it calls parts' code. Not parts: no directory, in no list of the
//! library; the tests declare the components around these node objects.
// The scalar convention passes the carried value (`&Vec<u32>`) and one argument per read and write.
#![allow(clippy::ptr_arg, clippy::too_many_arguments)]

use mr_core::{DynNode, Io, Screen};

/// The size of the planted grid: one index per pixel.
pub fn extent(s: Screen) -> usize {
    (s.w * s.h) as usize
}

/// Scalar code of a list of `u32` over a grid or of items (`Vec<u32>`, indexed by `i`).
pub mod grid {
    use mr_core::Screen;

    pub const CODE: &str = concat!(module_path!(), "::{at, collect, scattered}");

    #[inline]
    pub fn at(v: &Vec<u32>, i: u32) -> &u32 {
        &v[i as usize]
    }

    #[inline]
    pub fn collect(_: Screen, range: [u32; 2], f: impl FnMut(u32) -> u32) -> Vec<u32> {
        (range[0]..range[1]).map(f).collect()
    }

    #[inline]
    pub fn scattered(screen: Screen, mut f: impl FnMut(u32) -> Option<u32>) -> Vec<u32> {
        (0..super::extent(screen) as u32).map(|k| f(k).unwrap_or(0)).collect()
    }
}

/// Scalar code of a list of `u32` over the screen, row by row (written, not read at a pixel).
pub mod frame {
    use mr_core::Screen;

    pub const CODE: &str = concat!(module_path!(), "::{collect}");

    #[inline]
    pub fn collect(screen: Screen, rows: [u32; 2], mut f: impl FnMut([u32; 2]) -> u32) -> Vec<u32> {
        (rows[0]..rows[1]).flat_map(|y| (0..screen.w).map(move |x| [x, y])).map(&mut f).collect()
    }
}

/// Pure, over the screen: `v` = (7 i + 3) % 61 at pixel index i.
pub struct Ramp;

pub const RAMP: &str = concat!(module_path!(), "::{ramp}");

#[inline]
pub fn ramp(_: &Ramp, px: [u32; 2], screen: Screen) -> u32 {
    ((px[1] * screen.w + px[0]) * 7 + 3) % 61
}

impl DynNode for Ramp {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (w, rows) = (io.screen.w, io.rows);
        let v: Vec<u32> = (rows[0] * w..rows[1] * w).map(|i| (i * 7 + 3) % 61).collect();
        io.put(0, v);
    }
}

/// Pure, over the planted grid: `v` = (5 i + 2) % 53.
pub struct RampGrid;

pub const RAMP_GRID: &str = concat!(module_path!(), "::{ramp_grid}");

#[inline]
pub fn ramp_grid(_: &RampGrid, i: u32, _: u32, _: Screen) -> u32 {
    (i * 5 + 2) % 53
}

impl DynNode for RampGrid {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: Vec<u32> = (0..extent(io.screen) as u32).map(|i| (i * 5 + 2) % 53).collect();
        io.put(0, v);
    }
}

/// Over the screen, `v` read at its own index: `lo` = v + 1 (returned), `hi` = 3 v, `big` the
/// v divisible by 3. Its element function adds `skew` to `lo`, its own object does not (a
/// planted mismatch when not 0).
pub struct Split {
    pub skew: u32,
}

pub const SPLIT: &str = concat!(module_path!(), "::{split}");

#[inline]
pub fn split(node: &Split, _: [u32; 2], _: Screen, v: &u32, hi: &mut Vec<u32>, big: &mut Vec<u32>) -> u32 {
    hi.push(3 * v);
    if v.is_multiple_of(3) {
        big.push(*v);
    }
    v + 1 + node.skew
}

impl DynNode for Split {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let w = io.screen.w as usize;
        let v = &v[io.rows[0] as usize * w..io.rows[1] as usize * w];
        let lo: Vec<u32> = v.iter().map(|v| v + 1).collect();
        let hi: Vec<u32> = v.iter().map(|v| 3 * v).collect();
        let big: Vec<u32> = v.iter().copied().filter(|v| v.is_multiple_of(3)).collect();
        io.put(0, lo);
        io.put(1, hi);
        io.put(2, big);
    }
}

/// State: a base and a count. Over the screen, `v` at its own index and `b` at any: `out` =
/// v + b[i % |b|] + base at pixel index i; the odd ones' indices emitted into `odd` and
/// counted. Once: `total` = the count.
pub struct Tally {
    pub base: u32,
    pub odd: u32,
}

pub const TALLY: &str = concat!(module_path!(), "::{tally}");

#[inline]
pub fn tally(node: &mut Tally, px: [u32; 2], screen: Screen, v: &u32, b: &Vec<u32>, odd: &mut Vec<u32>) -> u32 {
    let i = px[1] * screen.w + px[0];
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
        let (w, rows) = (io.screen.w, io.rows);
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
    i: u32,
    count: u32,
    _: Screen,
    v: &u32,
    b: &Vec<u32>,
    u1: &mut Vec<(u32, f32, u32)>,
    u2: &mut Vec<(u32, f32, u32)>,
    near: &mut Vec<(u32, f32, u32)>,
) {
    u1.push((i, 0.0, v + b[i as usize % b.len()]));
    u2.push((count - 1 - i, 0.0, i + 1));
    near.push((i / 4, *v as f32, v + 1));
}

impl DynNode for Spread {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let b: &Vec<u32> = io.input(1);
        let count = extent(io.screen);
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
