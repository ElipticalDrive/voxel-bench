//! Post-processing: morphological antialiasing on one finished image (MLAA in its plain form,
//! after Reshetov), in three stages. (1) Edges: two neighbouring pixels of the frame lie across
//! an edge where their lumas (0.299 r + 0.587 g + 0.114 b in f32, [`field::luma`]) differ by
//! more than `threshold` ([`field::across`]); a pixel has no edge towards the outside of the
//! frame. (2) Runs: for each of a pixel's four sides (left, right, up, down, in this order) on
//! which it has an edge, the edge's run along the side's line is searched up to r pixels each
//! way (r the whole part of `reach` held to 0 ..= 8): the run holds the pixels j = -a ..= b
//! along the line whose edge on that side is there, n = a + b + 1 of them, the pixel at index
//! i = a. An end is found when the search meets, within r, a pixel without the edge; at a found
//! end the crossing edge, between the run's last pixel and the next one, lies on the pixel's
//! own side of the edge (the shape's height there +1/2), on the far side (-1/2), on both or
//! neither (0); an end not found has height 0. (3) Coverage: the run's line goes from each end
//! of nonzero height to height 0 at the run's middle where the other end's height is nonzero
//! too (a Z or a U shape: two L shapes), else to the run's other end (an L shape); its area on
//! the pixel's side over the pixel's own length is k / (8 n), k whole: over half lengths
//! A = 2 i, B = min(2 i + 2, n) the half towards the middle gives (B - A)(2 n - A - B) where
//! B > A, the whole line 2 (2 n - 2 i - 1), each end measured from itself (i, or n - 1 - i from
//! the far end). With `blend` side (the default) the side of the largest coverage (k / 8 n
//! compared exactly; the first in the order above on a tie) gives the output, per channel the
//! exact mean of the pixel weighted 8 n - k and its neighbour across that side weighted k
//! ([`field::mean::Exact`] and its WGSL), rounded once to the nearest f32, ties to even; with
//! no coverage the pixel weighted 8 alone. With `blend` full (Reshetov's blend over every
//! covered side) each side's coverage becomes a whole weight w in 4096ths, 512 k / n rounded to
//! the nearest (never halfway for n up to 17), and the output is the exact mean of the four
//! neighbours weighted w each and the pixel weighted 4096 - Σ w, rounded once; where Σ w passes
//! 4096 the pixel is weighted 0 and the neighbours' weights are taken over Σ w (so scaled down
//! to sum to the whole, exactly; the pixel never gets a negative weight). Each weight differs
//! from the real coverage by at most 1/8192 where Σ w <= 4096; where Σ w passes it (as at the
//! end of a line one pixel wide: two sides near 1/2 and the end's 1/4) Reshetov's real blend
//! would weight the pixel below 0, and each weight differs from its coverage over the
//! coverages' sum by less than 1/4096 (at most 1.78/8192 over all sets of four coverages a run
//! gives, the most at a side of 64/136 beside others of weights 2197). So the same words in
//! scalar code and in WGSL. A straight edge has no coverage: its run ends
//! where no edge crosses it, so its line lies on the edge itself. `reach` 0 (no end is ever
//! found) or a `threshold` at or past every luma difference gives the input back bit for bit
//! through the same arithmetic, but for -0 (an exact 0 is +0) and channels not finite (outside
//! the accepted inputs).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, mean::Exact},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The largest reach.
const MOST: u32 = 8;

/// The four sides of a pixel, in the order a tie of their coverages is decided.
const SIDES: [[i32; 2]; 4] = [[-1, 0], [1, 0], [0, -1], [0, 1]];

/// The coverage over 8 n of the line from one end of a run n long to its zero, at the pixel
/// `i` pixels from that end: the zero at the run's other end where `far`, else at its middle.
#[inline]
fn part(i: i32, n: i32, far: bool) -> i32 {
    let (a, b) = (2 * i, (2 * i + 2).min(n));
    if far {
        2 * (2 * n - 2 * i - 1)
    } else if b > a {
        (b - a) * (2 * n - a - b)
    } else {
        0
    }
}

/// The whole weight of a pixel in the full blend.
const WHOLE: i32 = 4096;

/// The coverage k / (8 n) as a weight in [`WHOLE`]ths, rounded to the nearest (512 k / n is
/// never halfway between two whole numbers for n up to 17).
#[inline]
fn share(k: i32, n: i32) -> i32 {
    (1024 * k + n) / (2 * n)
}

/// The output at pixel `px` of `colours`, a frame `size` large, with the knobs of `node`.
#[inline]
fn smooth(colours: &[Rgb], px: [u32; 2], size: [u32; 2], node: &Node) -> Rgb {
    let inside = |p: [i32; 2]| {
        let q = [px[0] as i32 + p[0], px[1] as i32 + p[1]];
        q[0] >= 0 && q[1] >= 0 && q[0] < size[0] as i32 && q[1] < size[1] as i32
    };
    let at = |p: [i32; 2]| field::clamped_at(colours, px, p, size);
    let edge = |p: [i32; 2], q: [i32; 2]| inside(p) && inside(q) && field::across(at(p), at(q), node.threshold);
    let r = node.reach as i32;
    let c = at([0, 0]);
    let (mut best, mut whole, mut other) = (0, 8, c);
    let mut weights = [0; 4];
    for (q, d) in SIDES.into_iter().enumerate() {
        let t = [d[1].abs(), d[0].abs()];
        let p = |j: i32, s: i32| [j * t[0] + s * d[0], j * t[1] + s * d[1]];
        let run = |j: i32| edge(p(j, 0), p(j, 1));
        // The run's length beyond the pixel towards `w` (-1, +1) and the shape's height at
        // that end: +1 the crossing edge on the pixel's side, -1 on the far side.
        let end = |w: i32| {
            let mut m = 0;
            let mut found = false;
            for j in 1..=r {
                if !run(w * j) {
                    found = true;
                    break;
                }
                m = j;
            }
            let ours = edge(p(w * m, 0), p(w * (m + 1), 0));
            let theirs = edge(p(w * m, 1), p(w * (m + 1), 1));
            (m, if found { i32::from(ours) - i32::from(theirs) } else { 0 })
        };
        let ((a, s), (b, e)) = (end(-1), end(1));
        let n = a + b + 1;
        let mut k = if s == 1 { part(a, n, e == 0) } else { 0 };
        k += if e == 1 { part(b, n, s == 0) } else { 0 };
        if !run(0) {
            k = 0;
        }
        if k * whole > best * 8 * n {
            (best, whole, other) = (k, 8 * n, at(d));
        }
        weights[q] = share(k, n);
    }
    if !node.full {
        return Rgb([0, 1, 2].map(|i| {
            let mut mix = Exact::default();
            mix.add(c[i], whole - best);
            mix.add(other[i], best);
            mix.mean()
        }));
    }
    let sum: i32 = weights.iter().sum();
    Rgb([0, 1, 2].map(|i| {
        let mut mix = Exact::default();
        mix.add(c[i], WHOLE.max(sum) - sum);
        for (d, w) in SIDES.into_iter().zip(weights) {
            mix.add(at(d)[i], w);
        }
        mix.mean()
    }))
}

const WGSL: &str = concat!(
    "\n",
    field::luma_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    "fn $self.inside(px: vec2<u32>, p: vec2<i32>, screen: vec2<u32>) -> bool {
    let q = vec2<i32>(px) + p;
    return q.x >= 0 && q.y >= 0 && q.x < i32(screen.x) && q.y < i32(screen.y);
}

fn $self.edge(px: vec2<u32>, p: vec2<i32>, q: vec2<i32>, screen: vec2<u32>) -> bool {
    if !$self.inside(px, p, screen) || !$self.inside(px, q, screen) {
        return false;
    }
    let lp = $self.luma(px, p.x, p.y, screen);
    let lq = $self.luma(px, q.x, q.y, screen);
    return abs(lp - lq) > f32($knob.threshold);
}

fn $self.part(i: i32, n: i32, far: bool) -> i32 {
    let a = 2 * i;
    let b = min(2 * i + 2, n);
    if far {
        return 2 * (2 * n - 2 * i - 1);
    }
    if b > a {
        return (b - a) * (2 * n - a - b);
    }
    return 0;
}

fn $self.end(px: vec2<u32>, d: vec2<i32>, t: vec2<i32>, w: i32, r: i32, screen: vec2<u32>) -> vec2<i32> {
    var m = 0;
    var found = false;
    for (var j = 1; j <= r; j++) {
        if !$self.edge(px, w * j * t, w * j * t + d, screen) {
            found = true;
            break;
        }
        m = j;
    }
    let ours = $self.edge(px, w * m * t, w * (m + 1) * t, screen);
    let theirs = $self.edge(px, w * m * t + d, w * (m + 1) * t + d, screen);
    var h = 0;
    if found {
        h = select(0, 1, ours) - select(0, 1, theirs);
    }
    return vec2<i32>(m, h);
}

fn $self.share(k: i32, n: i32) -> i32 {
    return (1024 * k + n) / (2 * n);
}

fn $self.smoothed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let c = $self.at(px, 0, 0, screen);
    let r = i32(clamp(floor(f32($knob.reach)), 0.0, 8.0));
    var best = 0;
    var whole = 8;
    var other = c;
    var weights = array<i32, 4>(0, 0, 0, 0);
    var sides = array<vec2<i32>, 4>(vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1));
    for (var q = 0; q < 4; q++) {
        let d = sides[q];
        let t = vec2<i32>(abs(d.y), abs(d.x));
        let lo = $self.end(px, d, t, -1, r, screen);
        let hi = $self.end(px, d, t, 1, r, screen);
        let n = lo.x + hi.x + 1;
        var k = 0;
        if lo.y == 1 {
            k += $self.part(lo.x, n, hi.y == 0);
        }
        if hi.y == 1 {
            k += $self.part(hi.x, n, lo.y == 0);
        }
        if !$self.edge(px, vec2<i32>(0, 0), d, screen) {
            k = 0;
        }
        if k * whole > best * 8 * n {
            best = k;
            whole = 8 * n;
            other = $self.at(px, d.x, d.y, screen);
        }
        weights[q] = $self.share(k, n);
    }
    let full = f32($knob.blend) != 0.0;
    let sum = weights[0] + weights[1] + weights[2] + weights[3];
    var o = vec3<f32>(0.0);
    for (var i = 0; i < 3; i++) {
        var mix: array<i32, 21>;
        if full {
            $self.exact_add(&mix, c[i], max(4096, sum) - sum);
            for (var q = 0; q < 4; q++) {
                let d = sides[q];
                $self.exact_add(&mix, $self.at(px, d.x, d.y, screen)[i], weights[q]);
            }
        } else {
            $self.exact_add(&mix, c[i], whole - best);
            $self.exact_add(&mix, other[i], best);
        }
        o[i] = $self.exact_mean(&mix);
    }
    return Rgb(o.x, o.y, o.z);
}
"
);

pub struct Node {
    /// The knob `threshold`.
    threshold: f32,
    /// The search's reach r, from the knob `reach`.
    reach: u32,
    /// The knob `blend` in its mode full: every covered side mixed in.
    full: bool,
}

/// `smooth` per pixel, for scalar code built together.
#[inline]
pub fn smoothed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    smooth(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| smooth(&colours.values, px, size, self));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: crate::edges::field::knobs::RUNS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{smoothed}"))],
        meta: &[("is", "technique"), ("effect", "morphological")],
        ..Component::new(
            "Morphological antialiasing: luma edges, their runs and end shapes (L, Z, U) searched up to reach, each pixel mixed with its neighbour across the side of the largest coverage by the shape's line (blend side) or with every covered neighbour (blend full), exactly.",
            mr_core::node_maker(|k| {
                Box::new(Node { threshold: k.get("threshold") as f32, reach: field::window::whole(k.get("reach"), 0, MOST), full: k.get("blend") != 0.0 })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{Node, smooth};
    use crate::same_bits::Made;

    /// Over made frames (random colours, ties, flat patches) and knob settings: `reach` 0 and
    /// a threshold past every luma difference give every pixel back bit for bit (but -0); at
    /// reach 8 every changed pixel lies, per channel, between itself and one of its four
    /// neighbours (the exact mean of the two; the reference checks the weights).
    #[test]
    fn its_off_values_give_the_input_back_and_it_mixes_with_one_neighbour() {
        let mut m = Made::new(29);
        let mut changed = 0;
        for round in 0..300u32 {
            let size = [1 + m.below(11), 1 + m.below(9)];
            let colour = |m: &mut Made| match round % 3 {
                0 => m.point(-1.0, 3.0),
                1 => [m.tie(0.0, 1.0), m.tie(0.0, 1.0), m.tie(0.0, 1.0)],
                _ => [[0.0; 3], [0.5, 1.0, 0.25]][m.below(2) as usize],
            };
            let colours: Vec<Rgb> =
                (0..size[0] * size[1]).map(|_| Rgb(colour(&mut m))).collect();
            let threshold = [0.0, 0.0625, 0.5][m.below(3) as usize];
            let offs = [Node { threshold, reach: 0, full: false }, Node { threshold: 1e30, reach: 8, full: false }];
            let on = Node { threshold, reach: 8, full: false };
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let i = (y * size[0] + x) as usize;
                    let c = colours[i];
                    for off in &offs {
                        let got = smooth(&colours, [x, y], size, off);
                        assert_eq!(got.map(f32::to_bits), c.map(|v| (v + 0.0).to_bits()));
                    }
                    let got = smooth(&colours, [x, y], size, &on);
                    if got.map(f32::to_bits) == c.map(|v| (v + 0.0).to_bits()) {
                        continue;
                    }
                    changed += 1;
                    let near = super::SIDES.iter().filter_map(|d| {
                        let q = [x as i32 + d[0], y as i32 + d[1]];
                        (q[0] >= 0 && q[1] >= 0 && q[0] < size[0] as i32 && q[1] < size[1] as i32)
                            .then(|| colours[(q[1] * size[0] as i32 + q[0]) as usize])
                    });
                    let between = |o: [f32; 3]| (0..3).all(|i| got[i] >= c[i].min(o[i]) && got[i] <= c[i].max(o[i]));
                    assert!(near.into_iter().any(|c| between(*c)), "{x}, {y} of {size:?}");
                }
            }
        }
        assert!(changed > 500, "{changed} changed");
    }

    /// The end pixel of a line one pixel wide and 8 long, in the full blend: its sides above and
    /// below covered 28 / 64 each (1792 of 4096), its end cap 2 / 8 (1024); their sum 4608
    /// passes the whole pixel, so the three neighbours are mixed in those weights over 4608
    /// and the pixel itself not at all.
    #[test]
    fn an_over_full_pixel_is_mixed_from_its_neighbours_alone() {
        let size = [12, 7];
        let (line, above, below, beside) = ([1.0; 3], [0.03, 0.0, 0.0], [0.0, 0.0, 0.03], [0.0; 3]);
        let colours: Vec<Rgb> = (0..size[0] * size[1])
            .map(|i| {
                let (x, y) = (i % size[0], i / size[0]);
                Rgb(match y {
                    0..=2 => above,
                    3 if (2..=9).contains(&x) => line,
                    3 => beside,
                    _ => below,
                })
            })
            .collect();
        let full = Node { threshold: 0.0625, reach: 8, full: true };
        let got = smooth(&colours, [2, 3], size, &full);
        let want = [0, 1, 2].map(|i| {
            crate::mean::rounded(&[(line[i], 0), (beside[i], 1024), (above[i], 1792), (below[i], 1792)])
        });
        assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits));
        assert_eq!([super::share(28, 8), super::share(2, 1)], [1792, 1024]);
        let side = smooth(&colours, [2, 3], size, &Node { full: false, ..full });
        let want = [0, 1, 2].map(|i| crate::mean::rounded(&[(line[i], 36), (above[i], 28)]));
        assert_eq!(side.map(f32::to_bits), want.map(f32::to_bits));
    }
}
