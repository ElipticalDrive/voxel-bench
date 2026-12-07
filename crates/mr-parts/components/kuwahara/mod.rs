//! Post-processing: the edge-keeping, painterly smoothing after Kuwahara on one finished image.
//! Of the four quadrant windows of side `radius + 1` meeting at a pixel (left and up, right and
//! up, left and down, right and down; a pixel beyond the frame's edge the edge's own and one
//! past the colours' end black), the one whose lumas vary least gives the pixel its mean colour.
//! The luma is `field::luma` taken to a whole level, `floor(255 luma)` held to 0 ..= 255, so
//! the variance is compared as the whole number `n Σl² - (Σl)²` (the same `n` for all four,
//! exact in i32 up to the largest radius, 8), the first quadrant kept on a tie: no rounding
//! decides a choice. The mean is the f32 sum of the window row by row from its top left times
//! the correctly rounded f32 of `1 / n` (in WGSL by `field::map::quotient_wgsl!`): the same
//! words in scalar code and WGSL, a product with no sum after it, fused or not. The reference
//! sums in f64 and divides, so the two differ by the f32 sum's rounding: a few units of the
//! last place of a channel (at most 4 on the probe). `radius` 0 gives the input back exactly
//! (a window of the pixel alone, times 1).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The largest radius; the knob is clamped to 0 ..= this.
pub const MOST: u32 = 8;

/// The whole luma level of colour `c`, 0 ..= 255.
#[inline]
fn level(c: Rgb) -> i32 {
    (field::luma(c) * 255.0).floor().clamp(0.0, 255.0) as i32
}

/// The colour of pixel `px` of `colours`, a frame `size` large, smoothed over windows of side
/// `r + 1`.
#[inline]
fn smooth(colours: &[Rgb], px: [u32; 2], size: [u32; 2], r: u32) -> Rgb {
    let (r, side) = (r as i32, r as i32 + 1);
    let n = side * side;
    let corner = |q: i32| [q % 2 * r - r, q / 2 * r - r];
    let at = |o: [i32; 2], t: i32| field::clamped_at(colours, px, [o[0] + t % side, o[1] + t / side], size);
    let (mut best, mut least) = (0, 0);
    for q in 0..4 {
        let o = corner(q);
        let (mut s, mut s2) = (0, 0);
        for t in 0..n {
            let l = level(at(o, t));
            s += l;
            s2 += l * l;
        }
        let v = n * s2 - s * s;
        if q == 0 || v < least {
            (best, least) = (q, v);
        }
    }
    let o = corner(best);
    let mut sum = at(o, 0);
    for t in 1..n {
        let c = at(o, t);
        sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
    }
    let k = 1.0 / n as f32;
    sum.map(|c| c * k)
}

const WGSL: &str = concat!(
    "\n",
    field::luma_wgsl!("colour"),
    field::map::quotient_wgsl!(),
    "fn $self.level(px: vec2<u32>, dx: i32, dy: i32, screen: vec2<u32>) -> i32 {
    return i32(clamp(floor($self.luma(px, dx, dy, screen) * 255.0), 0.0, 255.0));
}

fn $self.smoothed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let r = i32(clamp(floor($knob.radius), 0.0, 8.0));
    let side = r + 1;
    let n = side * side;
    var best = 0;
    var least = 0;
    for (var q = 0; q < 4; q++) {
        let x0 = q % 2 * r - r;
        let y0 = q / 2 * r - r;
        var s = 0;
        var s2 = 0;
        for (var t = 0; t < n; t++) {
            let l = $self.level(px, x0 + t % side, y0 + t / side, screen);
            s += l;
            s2 += l * l;
        }
        let v = n * s2 - s * s;
        if q == 0 || v < least {
            best = q;
            least = v;
        }
    }
    let x0 = best % 2 * r - r;
    let y0 = best / 2 * r - r;
    var sum = $self.at(px, x0, y0, screen);
    for (var t = 1; t < n; t++) {
        sum += $self.at(px, x0 + t % side, y0 + t / side, screen);
    }
    let c = sum * $self.quotient(1, n);
    return Rgb(c.x, c.y, c.z);
}
"
);

pub struct Node {
    /// The radius, 0 ..= [`MOST`].
    radius: u32,
}

/// `smooth` per pixel, for scalar code built together.
#[inline]
pub fn smoothed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    smooth(&colours.values, px, size, node.radius)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| smooth(colours, px, size, self.radius));
    }
}

const KNOB: KnobDecl = KnobDecl {
    name: "radius",
    default: 3.0,
    doc: "how far each quadrant window reaches from the pixel, 0 to 8 (its whole part, clamped); 0 the input given back as it is",
    modes: &[],
};

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: vec![KNOB],
        functions: vec![field::window::function("smoothed", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{smoothed}"))],
        meta: &[("is", "technique"), ("effect", "painting")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "Kuwahara's smoothing: each pixel the mean colour of whichever of its four quadrant windows has the least variance of luma.",
            mr_core::node_maker(|k| Box::new(Node { radius: field::window::whole(k.get("radius"), 0, MOST) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::smooth;
    use crate::same_bits::Made;

    /// Radius 0 the input bit for bit; a flat window keeps its colour; each output is the mean
    /// of one of the four quadrants, one whose variance is least, within a few units of the
    /// last place of the mean in f64.
    #[test]
    fn the_least_varying_quadrant_gives_its_mean_and_0_gives_the_input() {
        let mut m = Made::new(7);
        let size = [9u32, 7];
        for round in 0..40 {
            let colours: Vec<[f32; 3]> =
                (0..63).map(|_| [0, 1, 2].map(|_| if m.chance(1, 3) { 0.25 } else { m.tie(0.0, 1.0) })).collect();
            let r = 1 + round % 4;
            for i in 0..63u32 {
                let px = [i % 9, i / 9];
                let same = smooth(&colours, px, size, 0).map(f32::to_bits);
                assert_eq!(same, colours[i as usize].map(f32::to_bits));
                let got = smooth(&colours, px, size, r);
                let quadrant = |q: i32| -> Vec<[f32; 3]> {
                    let (r, x, y) = (r as i32, px[0] as i32, px[1] as i32);
                    let (x0, y0) = (x + q % 2 * r - r, y + q / 2 * r - r);
                    (0..(r + 1) * (r + 1))
                        .map(|t| {
                            let qx = (x0 + t % (r + 1)).clamp(0, 8);
                            let qy = (y0 + t / (r + 1)).clamp(0, 6);
                            colours[(qy * 9 + qx) as usize]
                        })
                        .collect()
                };
                let spread = |v: &[[f32; 3]]| {
                    let l: Vec<f64> = v.iter().map(|&c| f64::from(super::level(c))).collect();
                    let mean = l.iter().sum::<f64>() / l.len() as f64;
                    l.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>()
                };
                let quadrants: Vec<Vec<[f32; 3]>> = (0..4).map(quadrant).collect();
                let least = quadrants.iter().map(|v| spread(v)).fold(f64::INFINITY, f64::min);
                let near = |v: &[[f32; 3]]| {
                    (0..3).all(|k| {
                        let mean = v.iter().map(|c| f64::from(c[k])).sum::<f64>() / v.len() as f64;
                        (f64::from(got[k]) - mean).abs() <= 1e-6
                    })
                };
                assert!(quadrants.iter().any(|v| spread(v) <= least * (1.0 + 1e-12) + 1e-9 && near(v)), "{px:?} r {r}");
            }
        }
        let flat = vec![[0.5f32, 0.25, 0.125]; 63];
        assert_eq!(smooth(&flat, [4, 3], size, 3), [0.5, 0.25, 0.125]);
    }
}
