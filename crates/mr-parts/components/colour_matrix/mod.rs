//! Post-processing: grading one finished image by one 3x3 matrix, made once when the node is
//! made from the knobs `saturation`, `hue` and `sepia` ([`field::matrix::stated`]: whole
//! numbers of 1/2048, in the stated order). Each output channel is its row's mix of the input's
//! three, sum over j of q_j c_j / 2048, rounded once to the nearest f32 (ties to even) by the
//! family's exact mean ([`field::mean::Exact`] and its WGSL): each channel scaled by 8 (exactly)
//! is added with the size of its entry as weight (negated where the entry is negative), and 0
//! with the rest of the 16384 the mean divides by; so no product or sum is rounded on the way
//! and scalar code and WGSL give the same words. The nine numbers reach WGSL as the node's
//! words. All knobs at rest the matrix is I and the input comes back bit for bit through the
//! same arithmetic, but for -0 (an exact 0 is +0) and channels past 2^125 or not finite (outside
//! the accepted inputs).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use field::matrix::SPREAD;
use field::mean::{Exact, MOST_WEIGHT};
use mr_core::{Component, DynNode, Io};

const WGSL: &str = concat!(
    "\n",
    "@group(0) @binding($bind.0) var<storage, read_write> $self.matrix: array<i32>;\n",
    field::mean::exact_wgsl!(),
    "fn $self.term(a: ptr<function, array<i32, 21>>, c: f32, q: i32) -> i32 {
    var x = c * 8.0;
    if q < 0 {
        x = -x;
    }
    $self.exact_add(a, x, abs(q));
    return abs(q);
}

fn $self.row(i: u32, c: Rgb) -> f32 {
    var a: array<i32, 21>;
    var rest = 16384;
    rest -= $self.term(&a, c.x, $self.matrix[3u * i]);
    rest -= $self.term(&a, c.y, $self.matrix[3u * i + 1u]);
    rest -= $self.term(&a, c.z, $self.matrix[3u * i + 2u]);
    $self.exact_add(&a, 0.0, rest);
    return $self.exact_mean(&a);
}

fn $self.graded(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    return Rgb($self.row(0u, c), $self.row(1u, c), $self.row(2u, c));
}
"
);

pub struct Node {
    /// The stated matrix, row by row, in 2048ths.
    matrix: [[i32; 3]; 3],
}

/// Row `q` of the matrix applied to `c`: the exact mean of the channels times 8 weighted by
/// the entries' sizes, padded with 0 to [`MOST_WEIGHT`].
#[inline]
fn row(q: &[i32; 3], c: &Rgb) -> f32 {
    let mut a = Exact::default();
    let mut rest = MOST_WEIGHT;
    for (&q, &c) in q.iter().zip(c.iter()) {
        let x = c * SPREAD as f32;
        a.add(if q < 0 { -x } else { x }, q.abs());
        rest -= q.abs();
    }
    a.add(0.0, rest);
    a.mean()
}

#[inline]
fn grade(m: &[[i32; 3]; 3], c: &Rgb) -> Rgb {
    Rgb(m.map(|q| row(&q, c)))
}

/// `grade` per pixel, for scalar code built together.
#[inline]
pub fn graded(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
    grade(&node.matrix, c)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| grade(&self.matrix, c));
    }
    fn words_version(&self) -> u64 {
        self.matrix.iter().flatten().fold(0xcbf2_9ce4_8422_2325, |h, &v| (h ^ v as u32 as u64).wrapping_mul(0x100_0000_01b3))
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.matrix.iter().flatten().map(|&v| v as u32).collect()]
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: field::matrix::KNOBS.to_vec(),
        functions: vec![field::map::function("graded", &camera_data::PIXELS)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{graded}"))],
        meta: &[("is", "technique"), ("effect", "grading")],
        ..Component::new(
            "A colour matrix: each pixel's channels mixed by one 3x3 matrix of saturation, hue turn and sepia, made once from the knobs, the sums exact and rounded once.",
            mr_core::node_maker(|k| Box::new(Node { matrix: field::matrix::of(k) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::grade;
    use crate::edges::field::matrix::stated;
    use crate::edges::field::mean::rounded;
    use crate::same_bits::Made;

    /// At rest the input bit for bit; over many knob settings and random channels (ties,
    /// negatives, large and tiny ones) each output the correctly rounded mix, as the expansions'
    /// mean of `field::mean` finds it.
    #[test]
    fn it_is_the_rounded_mix_and_rest_gives_the_input() {
        let mut m = Made::new(5);
        let rest = stated(1.0, 0.0, 0.0);
        for round in 0..4000u32 {
            let q = stated(f64::from(m.below(41)) / 20.0, f64::from(m.below(720)) - 360.0, f64::from(m.below(11)) / 10.0);
            let c = match round % 4 {
                0 => m.point(0.0, 1.0),
                1 => m.point(-2.0, 30.0),
                2 => [m.tie(0.0, 1.0), m.tie(0.0, 1.0), m.tie(0.0, 1.0)],
                _ => [0, 1, 2].map(|_| f32::from_bits(m.bits() & 0x4fff_ffff)),
            };
            let r = grade(&rest, &Rgb(c));
            assert_eq!(r.map(f32::to_bits), c.map(|v| (v + 0.0).to_bits()), "{c:?} at rest");
            let want = q.map(|row| rounded(&[(c[0], row[0]), (c[1], row[1]), (c[2], row[2]), (0.0, 2048 - row.iter().sum::<i32>())]));
            let got = grade(&q, &Rgb(c));
            assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits), "{c:?} by {q:?}");
        }
    }
}
