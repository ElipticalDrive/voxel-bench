//! A probe of voxel volumes for the checks of components: one sample per pixel, a random cell
//! of the box `range` cells each side of the origin: its material, and whether it is non-empty
//! but outside the bounds (the bounds may be any box holding every non-empty cell, so only a
//! breach of that shows). `seed` chooses the cells. Of what the volume offers besides, per
//! pixel: where it offers `empty`, a random box (an aligned cube of 1 to 16 cells a side, or a
//! box of 1 to 16 cells per axis) and whether `empty` said it empty while it holds a cell by
//! the volume's `material` (`empties`); where it offers a cursor, a walk of 16 lookups with one
//! (steps to a neighbour, now and then a jump), counting those answering other than the same
//! lookup without it, `empty_at` too where it offers `empty` (`walks`). What it does not offer
//! is not asked: zero.
#[cfg(test)]
mod planted;

use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    voxel_volume::{self, BoxSample, Sample, VoxelVolume, WalkSample},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, No, Off, Out,
    Pick, Read, Write, is_on,
};

/// The optional functions of its volume it asks where offered, in the order of its choices.
const CHOICES: [&str; 2] = ["empty", "cursor"];
const EMPTY: u32 = 0;
const CURSOR: u32 = 1;

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

fn sample<T: VoxelVolume + ?Sized>(v: &T, i: u32, seed: u32, range: u32) -> Sample {
    let s = hash(seed);
    let cell = [0, 1, 2].map(|a| (hash(s ^ (3 * i + a)) % (2 * range)) as i32 - range as i32);
    let material = v.material(cell) as u32;
    let (lo, hi) = v.bounds();
    let outside = (0..3).any(|a| cell[a] < lo[a] || cell[a] >= hi[a]);
    Sample { cell, material, stray: (material != 0 && outside) as u32 }
}

/// Cell `k` of the cells `seed` chooses, `range` cells each side of the origin.
fn cell(s: u32, k: u32, range: u32) -> [i32; 3] {
    [0, 1, 2].map(|a| (hash(s ^ (k + a)) % (2 * range)) as i32 - range as i32)
}

/// Whether the box `lo..hi` holds a non-empty cell inside the bounds, by `material`.
fn holds_cell<T: VoxelVolume + ?Sized>(v: &T, lo: [i32; 3], hi: [i32; 3]) -> bool {
    let (blo, bhi) = v.bounds();
    let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
    (a[2]..b[2]).any(|z| (a[1]..b[1]).any(|y| (a[0]..b[0]).any(|x| v.material([x, y, z]) != 0)))
}

/// The box asked at sample `i`.
fn box_of(i: u32, seed: u32, range: u32) -> ([i32; 3], [i32; 3]) {
    let s = hash(hash(seed) ^ 0x2545_f491);
    let lo = cell(s, 4 * i, range);
    let h = hash(s ^ (4 * i + 3));
    if h & 1 == 1 {
        let side = 1 << ((h >> 1) % 5);
        let lo = lo.map(|c| c & -side);
        (lo, lo.map(|c| c + side))
    } else {
        (lo, [0, 1, 2].map(|a| lo[a] + 1 + (h >> (1 + 4 * a) & 15) as i32))
    }
}

fn empty_box<C: Choices, T>(v: &T, i: u32, seed: u32, range: u32) -> BoxSample
where
    T: VoxelVolume + ?Sized,
{
    let (lo, hi) = box_of(i, seed, range);
    let wrong = const { is_on::<C>(EMPTY) } && v.empty(lo, hi) && holds_cell(v, lo, hi);
    BoxSample { lo, hi, wrong: wrong as u32 }
}

fn walk<C: Choices, T: VoxelVolume + ?Sized>(v: &T, i: u32, seed: u32, range: u32) -> WalkSample {
    let s = hash(hash(seed) ^ 0x68e3_1da4);
    let start = cell(s, 32 * i, range);
    let mut wrong = 0;
    if const { is_on::<C>(CURSOR) } {
        let (mut c, mut at) = (start, Cursor::default());
        for step in 0..16 {
            let h = hash(s ^ (32 * i + 3 + step));
            if h.is_multiple_of(8) {
                c = cell(h, 1, range);
            } else {
                c[(h >> 3) as usize % 3] += if h >> 5 & 1 == 1 { 1 } else { -1 };
            }
            wrong += (v.material_at(c, &mut at) != v.material(c)) as u32;
            if const { is_on::<C>(EMPTY) } {
                let side = 1 << ((h >> 6) % 4);
                let lo = c.map(|c| c & -side);
                let hi = lo.map(|c| c + side);
                wrong += (v.empty_at(lo, hi, &mut at) != v.empty(lo, hi)) as u32;
            }
        }
    }
    WalkSample { cell: start, wrong }
}

const WGSL: &str = "
fn $self.hash(x0: u32) -> u32 {
    var x = x0;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn $self.samples(px: vec2<u32>, screen: vec2<u32>) -> VolumeSample {
    let i = px.y * screen.x + px.x;
    let r = u32($knob.range);
    let s = $self.hash(u32($knob.seed));
    let u = vec3<u32>($self.hash(s ^ (3u * i)), $self.hash(s ^ (3u * i + 1u)), $self.hash(s ^ (3u * i + 2u))) % (2u * r);
    let c = vec3<i32>(u) - vec3<i32>(i32(r));
    let m = $volume.material(c);
    let outside = any(c < $volume.bounds_min()) || any(c >= $volume.bounds_max());
    return VolumeSample(c.x, c.y, c.z, m, select(0u, 1u, m != 0u && outside));
}
fn $self.cell(s: u32, k: u32) -> vec3<i32> {
    let r = u32($knob.range);
    let u = vec3<u32>($self.hash(s ^ k), $self.hash(s ^ (k + 1u)), $self.hash(s ^ (k + 2u)))
        % (2u * r);
    return vec3<i32>(u) - vec3<i32>(i32(r));
}
fn $self.empties(px: vec2<u32>, screen: vec2<u32>) -> VolumeBoxSample {
    let i = px.y * screen.x + px.x;
    let s = $self.hash($self.hash(u32($knob.seed)) ^ 0x2545f491u);
    var lo = $self.cell(s, 4u * i);
    var hi: vec3<i32>;
    let h = $self.hash(s ^ (4u * i + 3u));
    if ((h & 1u) == 1u) {
        let side = 1 << ((h >> 1u) % 5u);
        lo = lo & vec3<i32>(-side);
        hi = lo + vec3<i32>(side);
    } else {
        hi = lo + vec3<i32>(1) + vec3<i32>(vec3<u32>(h >> 1u, h >> 5u, h >> 9u) & vec3<u32>(15u));
    }
    var wrong = 0u;
$if volume.empty
    if ($volume.empty(lo, hi)) {
        let a = max(lo, $volume.bounds_min());
        let b = min(hi, $volume.bounds_max());
        for (var z = a.z; z < b.z; z++) {
            for (var y = a.y; y < b.y; y++) {
                for (var x = a.x; x < b.x; x++) {
                    if ($volume.material(vec3<i32>(x, y, z)) != 0u) { wrong = 1u; }
                }
            }
        }
    }
$end
    return VolumeBoxSample(lo.x, lo.y, lo.z, hi.x, hi.y, hi.z, wrong);
}
fn $self.walks(px: vec2<u32>, screen: vec2<u32>) -> VolumeWalkSample {
    let i = px.y * screen.x + px.x;
    let s = $self.hash($self.hash(u32($knob.seed)) ^ 0x68e31da4u);
    let start = $self.cell(s, 32u * i);
    var wrong = 0u;
$if volume.cursor
    var c = start;
    var at: $volume.cursor;
    for (var step = 0u; step < 16u; step++) {
        let h = $self.hash(s ^ (32u * i + 3u + step));
        if (h % 8u == 0u) {
            c = $self.cell(h, 1u);
        } else {
            c[(h >> 3u) % 3u] += select(-1, 1, ((h >> 5u) & 1u) == 1u);
        }
        if ($volume.material_at(c, &at) != $volume.material(c)) { wrong += 1u; }
$if volume.empty
        let side = 1 << ((h >> 6u) % 4u);
        let lo = c & vec3<i32>(-side);
        let hi = lo + vec3<i32>(side);
        if ($volume.empty_at(lo, hi, &at) != $volume.empty(lo, hi)) { wrong += 1u; }
$end
    }
$end
    return VolumeWalkSample(start.x, start.y, start.z, wrong);
}
";

/// The node, its code chosen by `C`, what its volume offers.
pub struct Node<C> {
    seed: u32,
    range: u32,
    choices: PhantomData<C>,
}

/// The sample at pixel `px`, for scalar code built together (the volume compiled in where the
/// build gives it as its provider's own value, the choices its volume's offers make given
/// first) and its node's own `call` alike.
#[inline]
pub fn samples<C: Choices, T: VoxelVolume + ?Sized>(
    _: C,
    node: &Node<C>,
    px: [u32; 2],
    extent: [u32; 2],
    v: &T,
) -> Sample {
    sample(v, px[1] * extent[0] + px[0], node.seed, node.range)
}

/// The box asked at pixel `px` and what `empty` said of it, as [`samples`].
#[inline]
pub fn empties<C: Choices, T: VoxelVolume + ?Sized>(
    _: C,
    node: &Node<C>,
    px: [u32; 2],
    extent: [u32; 2],
    v: &T,
) -> BoxSample {
    empty_box::<C, T>(v, px[1] * extent[0] + px[0], node.seed, node.range)
}

/// The walk with a cursor from pixel `px`'s cell, as [`samples`].
#[inline]
pub fn walks<C: Choices, T: VoxelVolume + ?Sized>(
    _: C,
    node: &Node<C>,
    px: [u32; 2],
    extent: [u32; 2],
    v: &T,
) -> WalkSample {
    walk::<C, T>(v, px[1] * extent[0] + px[0], node.seed, node.range)
}

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, f: usize, io: &mut Io) {
        let v: &voxel_volume::Value = io.input(0);
        let (extent, rows) = (io.extent, io.rows);
        let (seed, range) = (self.seed, self.range);
        let at = |px: [u32; 2]| px[1] * extent[0] + px[0];
        match f {
            0 => {
                let out = Field::from_fn(extent, rows, |px| sample(&**v, at(px), seed, range));
                io.put::<field::Value<Sample>>(0, Arc::new(out));
            }
            1 => {
                let empty = |px| empty_box::<C, _>(&**v, at(px), seed, range);
                let out = Field::from_fn(extent, rows, empty);
                io.put::<field::Value<BoxSample>>(1, Arc::new(out));
            }
            _ => {
                let walks = |px| walk::<C, _>(&**v, at(px), seed, range);
                let out = Field::from_fn(extent, rows, walks);
                io.put::<field::Value<WalkSample>>(2, Arc::new(out));
            }
        }
    }
}

/// Makes its node with the choices it is given.
struct Make(u32, u32);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C> { seed: self.0, range: self.1, choices: PhantomData })
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, ..Default::default() };
    Component {
        inputs: vec![
            CHOICES.iter().fold(voxel_volume::port("volume"), |p, c| p.chooses(c)),
            camera_data::port("view"),
        ],
        outputs: vec![
            field::port::<Sample>("samples"),
            field::port::<BoxSample>("empty"),
            field::port::<WalkSample>("cursor"),
        ],
        knobs: vec![knob("seed", 1.0, "which cells"), knob("range", 12.0, "cells sampled within this many of the origin")],
        functions: ["samples", "empties", "walks"]
            .into_iter()
            .enumerate()
            .map(|(port, name)| FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::Calls }],
                writes: vec![Write::Output { port, how: Out::One }],
                pure: true,
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new(name, Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
            })
            .collect(),
        code: vec![
            ("wgsl", WGSL),
            ("scalar", concat!(module_path!(), "::{samples, empties, walks}")),
        ],
        meta: &[("is", "probe")],
        ..Component::new(
            "Samples a voxel volume: the materials of random cells, and any outside its bounds; \
             what its `empty` says of random boxes, and walks with its cursor, where offered.",
            mr_core::node_maker(|k| {
                let made = Make(k.get("seed") as u32, (k.get("range") as u32).max(1));
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}
