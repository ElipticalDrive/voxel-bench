//! The 3x3 window of a pixel over a colour field, written once for the techniques reading it
//! whole (median, dilation, erosion, the binomial blur) and their references: its function
//! ([`function`]) and run ([`run`]; both also of any per-pixel technique reading the colours
//! at any index, the mosaic, the fringes), the whole number a knob asks for ([`whole`]), its
//! nine values in Rust ([`gather`]) and in WGSL ([`window_wgsl!`]), each a pixel beyond the
//! frame's edge the edge's own and one past the colours' end black, and, for the references,
//! its values gathered in another way ([`rows`], of any radius [`square`]) and per channel in
//! ascending order ([`sorted`]).
use std::sync::Arc;

use super::{Field, Value};
use crate::image::Rgb;
use mr_core::{Access, Domain, Extent, FnDecl, Io, Out, Read, Write};

/// The function `name` reading the colours at input 0 at any index, per index of the grid
/// input 1 states by `shape`, one value out; pure, in `apis`.
pub fn function(name: &'static str, shape: fn(&[u32]) -> [u32; 2], apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtAny }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis,
        ..FnDecl::new(name, Domain::Grid(Extent { input: 1, shape }))
    }
}

/// The run of such a function: output 0 the field of `f` of each pixel, the colours at input 0
/// and the frame's size, over the rows the node is given.
pub fn run(io: &mut Io, mut f: impl FnMut([u32; 2], &[Rgb], [u32; 2]) -> Rgb) {
    let colours: &Value<Rgb> = io.input(0);
    let size = io.extent;
    let out = Field::from_fn(size, io.rows, |px| f(px, &colours.values, size));
    io.put::<Value<Rgb>>(0, Arc::new(out));
}

/// The whole number a knob `n` asks for: its whole part, taken in f32 as the WGSL reads it,
/// clamped to `lo ..= hi` (`lo` where it is not a number). The mosaic's side, the fringes'
/// offset.
pub fn whole(n: f64, lo: u32, hi: u32) -> u32 {
    ((n as f32).floor().clamp(lo as f32, hi as f32) as u32).max(lo)
}

/// The eight directions of a knob in eighth turns, clockwise from the upper left, as the offset
/// of the pixel ahead: upper left, up, upper right, right, lower right, down, lower left, left.
/// Spelled once, in `directions!`; the WGSL of a technique takes the table from
/// `directions!(wgsl)`.
macro_rules! directions {
    (rust) => { $crate::edges::field::window::directions!(@list [rust]) };
    (wgsl) => { $crate::edges::field::window::directions!(@list [wgsl]) };
    (@list [$mode:ident]) => {
        $crate::edges::field::window::directions!($mode [-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0])
    };
    (rust $([$x:literal, $y:literal]),*) => { [$([$x, $y]),*] };
    (wgsl $([$x:literal, $y:literal]),*) => {
        concat!("array<vec2<i32>, 8>(", $("vec2<i32>(", $x, ", ", $y, "), "),*, ")")
    };
}
pub(crate) use directions;

/// See `directions!`.
pub(crate) const DIRECTIONS: [[i32; 2]; 8] = directions!(rust);

/// The nine values of the window around `px` in a frame `size` large, row by row from the top
/// left, each by [`super::clamped_at`]. The scalar side of [`window_wgsl!`].
#[inline]
pub(crate) fn gather<T: Copy + Default>(values: &[T], px: [u32; 2], size: [u32; 2]) -> [T; 9] {
    std::array::from_fn(|i| super::clamped_at(values, px, [i as i32 % 3 - 1, i as i32 / 3 - 1], size))
}

/// The WGSL of [`gather`] over a colour field read at any index, its input port named `$port`:
/// `fn $self.window(px, screen) -> array<vec3<f32>, 9>`, with `$self.at` of
/// [`super::clamped_wgsl!`].
macro_rules! window_wgsl {
    ($port:literal) => {
        concat!(
            $crate::edges::field::clamped_wgsl!($port),
            "fn $self.window(px: vec2<u32>, screen: vec2<u32>) -> array<vec3<f32>, 9> {\n",
            "    var v: array<vec3<f32>, 9>;\n",
            "    for (var i = 0; i < 9; i++) {\n",
            "        v[i] = $self.at(px, i % 3 - 1, i / 3 - 1, screen);\n",
            "    }\n",
            "    return v;\n",
            "}\n"
        )
    };
}
pub(crate) use window_wgsl;

/// The window around pixel `x`, `y` of `colours` in a frame `w` x `h`, row by row from the top:
/// the references' side of [`gather`], by indices clamped in i64.
pub fn rows(colours: &[Rgb], size: [i64; 2], x: i64, y: i64) -> [[Rgb; 3]; 3] {
    let v = square(colours, size, x, y, 1);
    [0, 1, 2].map(|j| [0, 1, 2].map(|i| v[j * 3 + i]))
}

/// The `2r + 1` x `2r + 1` window around pixel `x`, `y` of `colours` in a frame `w` x `h`, row
/// by row from the top left, by indices clamped in i64 (one past the colours' end black): the
/// references' side of a window of any radius, of colours or of any other values (the
/// default one past their end).
pub(crate) fn square<T: Copy + Default>(colours: &[T], [w, h]: [i64; 2], x: i64, y: i64, r: i64) -> Vec<T> {
    let index = |x: i64, y: i64| (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
    let mut v = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            v.push(colours.get(index(x + dx, y + dy)).copied().unwrap_or_default());
        }
    }
    v
}

/// Per channel, the nine values of the window around pixel `x`, `y` of `colours` in a frame
/// `w` x `h`, in ascending order: the reference's side of [`gather`], by [`rows`] and a sort.
pub fn sorted(colours: &[Rgb], size: [i64; 2], x: i64, y: i64) -> [[f32; 9]; 3] {
    let near = rows(colours, size, x, y);
    [0, 1, 2].map(|k| {
        let mut v: Vec<f32> = near.iter().flatten().map(|c| c[k]).collect();
        v.sort_by(f32::total_cmp);
        v.try_into().expect("nine values")
    })
}

/// The square window of half side `r` around `px` in a frame `size` large ((2 r + 1)^2 pixels,
/// each by [`super::clamped_at`]), per channel its exact mean, weights equal, rounded once
/// ([`super::mean::Exact`]); `r` 0 the pixel itself (but -0, given as +0). `r` at most 63 (the
/// weights' sum within [`super::mean::MOST_WEIGHT`]). The scalar side of [`square_mean_wgsl!`].
#[inline]
pub(crate) fn square_mean(colours: &[Rgb], px: [u32; 2], size: [u32; 2], r: u32) -> Rgb {
    let r = r as i32;
    let mut sum = [super::mean::Exact::default(); 3];
    for dy in -r..=r {
        for dx in -r..=r {
            let c = super::clamped_at(colours, px, [dx, dy], size);
            (0..3).for_each(|k| sum[k].add(c[k], 1));
        }
    }
    Rgb(sum.map(|s| s.mean()))
}

/// The WGSL of [`square_mean`] over a colour field read at any index, its input port named
/// `$port`: `fn $self.square_mean(px, r, screen) -> vec3<f32>`, with `$self.at` of
/// [`super::clamped_wgsl!`] and the exact mean of [`crate::mean::exact_wgsl!`].
macro_rules! square_mean_wgsl {
    ($port:literal) => {
        concat!(
            $crate::edges::field::clamped_wgsl!($port),
            $crate::edges::field::mean::exact_wgsl!(),
            "fn $self.square_mean(px: vec2<u32>, r: i32, screen: vec2<u32>) -> vec3<f32> {\n",
            "    var s0: array<i32, 21>;\n",
            "    var s1: array<i32, 21>;\n",
            "    var s2: array<i32, 21>;\n",
            "    for (var dy = -r; dy <= r; dy++) {\n",
            "        for (var dx = -r; dx <= r; dx++) {\n",
            "            let c = $self.at(px, dx, dy, screen);\n",
            "            $self.exact_add(&s0, c.x, 1);\n",
            "            $self.exact_add(&s1, c.y, 1);\n",
            "            $self.exact_add(&s2, c.z, 1);\n",
            "        }\n",
            "    }\n",
            "    return vec3<f32>($self.exact_mean(&s0), $self.exact_mean(&s1), $self.exact_mean(&s2));\n",
            "}\n"
        )
    };
}
pub(crate) use square_mean_wgsl;
