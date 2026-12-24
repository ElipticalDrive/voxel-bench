//! Post-processing: an emboss of one finished image. Per channel, 1/2 + s (a - b) of two
//! opposite neighbours of a pixel, s = `strength` (0 to 4, in steps of 1/256) and `direction` in eighth turns clockwise
//! from the upper left (a the neighbour it points to, b the one behind; 0: upper left less lower
//! right; all eight kept). A pixel beyond the frame's edge is the edge's own; one past the
//! colours' end is black. The result is the exact value rounded once to the nearest f32, ties to
//! even: 256 times it is the one exact sum 256 · 1/2 + n a - n b (`field::mean`, the same words in
//! scalar code and WGSL), taken over 256, n = 256 s the count of `strength`'s steps, so no compiler fuses or
//! reorders it and it is its reference's value to the bit. `strength` 0 gives the grey. One
//! function per pixel reading two colours (`Access::AtAny`).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

/// The embossed colour of pixel `px` of `colours`, a frame `size` large, by `strength` in 256ths
/// and `direction` in eighth turns.
#[inline]
fn emboss(colours: &[Rgb], px: [u32; 2], size: [u32; 2], strength: u32, direction: u32) -> Rgb {
    let ahead = field::window::DIRECTIONS[direction as usize];
    let a = field::clamped_at(colours, px, ahead, size);
    let b = field::clamped_at(colours, px, ahead.map(|d| -d), size);
    let n = strength as i32;
    Rgb([0, 1, 2].map(|k| {
        let mut sum = field::mean::Exact::default();
        sum.add(0.5, 256);
        sum.add(a[k], n);
        sum.add(-b[k], n);
        sum.over(256)
    }))
}

const WGSL: &str = concat!(
    "\n",
    field::clamped_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    "fn $self.embossed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let ahead = ",
    field::window::directions!(wgsl),
    ";
    let k = u32(min(f32($knob.direction), 7.0));
    let n = i32(clamp(f32($knob.strength), 0.0, 4.0) * 256.0);
    let a = $self.at(px, ahead[k].x, ahead[k].y, screen);
    let b = $self.at(px, -ahead[k].x, -ahead[k].y, screen);
    var s0: array<i32, 21>;
    var s1: array<i32, 21>;
    var s2: array<i32, 21>;
    $self.exact_add(&s0, 0.5, 256);
    $self.exact_add(&s1, 0.5, 256);
    $self.exact_add(&s2, 0.5, 256);
    $self.exact_add(&s0, a.x, n);
    $self.exact_add(&s1, a.y, n);
    $self.exact_add(&s2, a.z, n);
    $self.exact_add(&s0, -b.x, n);
    $self.exact_add(&s1, -b.y, n);
    $self.exact_add(&s2, -b.z, n);
    return Rgb($self.exact_quotient(&s0, 256u), $self.exact_quotient(&s1, 256u),
        $self.exact_quotient(&s2, 256u));
}
"
);

pub struct Node {
    /// The knob `strength` counted in its steps, 256ths.
    strength: u32,
    /// The knob `direction`, 0 to 7.
    direction: u32,
}

/// `emboss` per pixel, for scalar code built together.
#[inline]
pub fn embossed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    emboss(&colours.values, px, size, node.strength, node.direction)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| {
            emboss(colours, px, size, self.strength, self.direction)
        });
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::EMBOSS.to_vec(),
        functions: vec![field::window::function("embossed", &camera_data::PIXELS, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{embossed}"))],
        meta: &[("is", "technique"), ("effect", "embossing")],
        loss: mr_core::Loss::Rounding(&[("cpu", 0), ("gpu", 0)]),
        ..Component::new(
            "Emboss: each channel 1/2 plus the difference of two opposite neighbours times a strength in 256ths, rounded once.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    strength: mr_core::in_steps(k.get("strength").clamp(0.0, 4.0), field::knobs::step(&field::knobs::EMBOSS, "strength")) as u32,
                    direction: (k.get("direction") as u32).clamp(0, 7),
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::emboss;
    use crate::image::Rgb;

    /// Strength 0 gives the grey everywhere, a flat frame the grey at any strength and direction.
    #[test]
    fn its_off_value_and_a_flat_frame_give_the_grey() {
        let colours: Vec<Rgb> = (0..12).map(|i| Rgb([i as f32, 0.5, -3.0])).collect();
        let flat = vec![Rgb([0.7, 2.0, 0.0]); 12];
        for direction in 0..8 {
            for px in [[0, 0], [2, 1], [3, 2]] {
                assert_eq!(emboss(&colours, px, [4, 3], 0, direction), Rgb([0.5; 3]));
                assert_eq!(emboss(&flat, px, [4, 3], 1024, direction), Rgb([0.5; 3]));
            }
        }
    }

    /// A step 0 0 1 1 in one row at the defaults (left less right in one row): 1/2, -1/2, -1/2,
    /// 1/2; half the strength halves the push; the opposite direction (3, right less left) swaps them.
    #[test]
    fn a_step_is_edged() {
        let colours: Vec<Rgb> = [0.0, 0.0, 1.0, 1.0].map(|v| Rgb([v; 3])).to_vec();
        let row = |n, d| (0..4).map(|x| emboss(&colours, [x, 0], [4, 1], n, d)[0]).collect::<Vec<_>>();
        assert_eq!(row(256, 0), [0.5, -0.5, -0.5, 0.5]);
        assert_eq!(row(128, 0), [0.5, 0.0, 0.0, 0.5]);
        assert_eq!(row(256, 3), [0.5, 1.5, 1.5, 0.5]);
    }

    /// A tiny difference is not lost to the grey: 1/2 + 2^-30 (a - b) rounds once, the result
    /// the neighbour of 1/2 only where the exact value passes the midpoint.
    #[test]
    fn it_rounds_the_exact_value_once() {
        let colours = [Rgb([3.0; 3]), Rgb([-1.0; 3])];
        // s = 1/256, a - b = 4 for the left pixel: exactly 1/2 + 1/64.
        assert_eq!(emboss(&colours, [0, 0], [2, 1], 1, 7)[0], 0.5 + 1.0 / 64.0);
        // The step the other way, past the midpoint of two floats around 1/2.
        let tiny = [Rgb([f32::MIN_POSITIVE; 3]), Rgb([0.0; 3])];
        assert_eq!(emboss(&tiny, [0, 0], [2, 1], 1, 7)[0], 0.5);
    }
}
