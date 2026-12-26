//! Resampling by the mean over an area: a pixel of the view `to` covers a rectangle of the
//! picture of the view `from`, both pictures laid over each other, and gets the mean of the
//! colours there, each weighted by how much of its pixel is covered. Where a side of the picture
//! is a whole number of times the new one, the mean of as many whole pixels (the resolve of a
//! multisampled picture); at equal sizes the picture itself, bit for bit.
//!
//! Along each side the sizes are divided by their greatest common divisor, `p` of the picture's to
//! `q` of the new one's, and lengths counted in q-ths of a pixel of the picture: a new pixel is `p`
//! long, a pixel of the picture `q`, every end and overlap a whole number. The weighted sum is
//! taken in f32, row by row, and divided once by the weights'.
use crate::edges::{camera_data::View, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

pub struct Node;

/// The greatest common divisor of `a` and `b`, not both 0.
#[inline]
fn common(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Where along one side the new pixel `x` of `to` lies in a picture of `from`: its start and its
/// end, and the length of a pixel of the picture.
#[inline]
fn span(x: u32, from: u32, to: u32) -> [u32; 3] {
    let g = common(from, to);
    let p = from / g;
    [x * p, x * p + p, to / g]
}

/// How much of the picture's pixel `i` lies in the span.
#[inline]
fn covered(i: u32, [lo, hi, q]: [u32; 3]) -> u32 {
    hi.min((i + 1) * q) - lo.max(i * q)
}

/// The mean of `colours`, a picture `from` large, over what pixel `px` of one `to` large covers;
/// black of a picture of no pixels.
#[inline]
fn mean(colours: &[Rgb], from: [u32; 2], px: [u32; 2], to: [u32; 2]) -> Rgb {
    if from[0] == 0 || from[1] == 0 {
        return Rgb([0.0; 3]);
    }
    let (x, y) = (span(px[0], from[0], to[0]), span(px[1], from[1], to[1]));
    let mut sum = [0f32; 3];
    for j in y[0] / y[2]..y[1].div_ceil(y[2]) {
        for i in x[0] / x[2]..x[1].div_ceil(x[2]) {
            let c = field::any(colours, (j * from[0] + i) as usize);
            let w = (covered(i, x) * covered(j, y)) as f32;
            (0..3).for_each(|k| sum[k] += w * c[k]);
        }
    }
    let all = ((x[1] - x[0]) * (y[1] - y[0])) as f32;
    Rgb(sum.map(|s| s / all))
}

const WGSL: &str = "
fn $self.common(x: u32, y: u32) -> u32 {
    var a = x;
    var b = y;
    while b != 0u {
        let r = a % b;
        a = b;
        b = r;
    }
    return a;
}

fn $self.span(x: u32, size: u32, to: u32) -> vec3<u32> {
    let g = $self.common(size, to);
    let p = size / g;
    return vec3<u32>(x * p, x * p + p, to / g);
}

fn $self.covered(i: u32, s: vec3<u32>) -> u32 {
    return min(s.y, (i + 1u) * s.z) - max(s.x, i * s.z);
}

fn $self.mean(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let view = $any.from(0u);
    if view.w == 0u || view.h == 0u {
        return Rgb(0.0, 0.0, 0.0);
    }
    let x = $self.span(px.x, view.w, screen.x);
    let y = $self.span(px.y, view.h, screen.y);
    var sum = vec3<f32>(0.0);
    for (var j = y.x / y.z; j * y.z < y.y; j++) {
        for (var i = x.x / x.z; i * x.z < x.y; i++) {
            let c = $any.colour(j * view.w + i);
            sum += f32($self.covered(i, x) * $self.covered(j, y)) * vec3<f32>(c.x, c.y, c.z);
        }
    }
    let m = sum / f32((x.y - x.x) * (y.y - y.x));
    return Rgb(m.x, m.y, m.z);
}
";

impl Node {
    /// `mean` per pixel, for scalar code built together.
    #[inline]
    pub fn mean(_: &Self, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>, from: &View) -> Rgb {
        mean(&colours.values, [from.w, from.h], px, size)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let from = *io.input::<View>(1);
        field::window::run(self, io, |node, px, size, colours| Self::mean(node, px, size, colours, &from));
    }
}

pub type Is<'s> = crate::nodes::resampled::Resampled<'s>;

pub fn component() -> Component {
    Component {
        inputs: crate::nodes::resampled::inputs(),
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        functions: vec![crate::nodes::resampled::function("mean", vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::mean}"))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases { own: vec![crate::nodes::resampled::sizes("scalar")], ..Default::default() },
        loss: mr_core::Loss::Rounding(&[("cpu", 13), ("gpu", 13)]),
        ..Component::new(
            "Resampling: each pixel the mean of the picture over the area it covers.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{covered, mean, span};
    use crate::image::Rgb;

    /// Whatever the two sizes, the pixels a new one meets are covered by as much as it is long, and
    /// all new ones together cover each pixel whole.
    #[test]
    fn the_new_pixels_cover_the_picture_once() {
        for from in 1..14u32 {
            for to in 1..14u32 {
                let mut whole = vec![0; from as usize];
                for x in 0..to {
                    let s = span(x, from, to);
                    let met: Vec<u32> = (s[0] / s[2]..s[1].div_ceil(s[2])).collect();
                    met.iter().for_each(|&i| whole[i as usize] += covered(i, s));
                    assert_eq!(met.iter().map(|&i| covered(i, s)).sum::<u32>(), s[1] - s[0], "{x} of {to} in {from}");
                }
                assert!(whole.iter().all(|&w| w == span(0, from, to)[2]), "{from} to {to}: {whole:?}");
            }
        }
    }

    /// At equal sizes every colour is itself, bit for bit.
    #[test]
    fn at_its_own_size_a_picture_is_itself() {
        let colours: Vec<Rgb> = (0..35).map(|i| Rgb([i as f32 * 0.1, 1.0 / (i + 1) as f32, 1.0e-30])).collect();
        for i in 0..35u32 {
            let c = mean(&colours, [7, 5], [i % 7, i / 7], [7, 5]);
            assert_eq!(c.map(f32::to_bits), colours[i as usize].map(f32::to_bits));
        }
    }
}
