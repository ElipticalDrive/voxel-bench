//! Post-processing: the binomial blur of one finished image. Per channel, a pixel's 3x3 window
//! (a pixel beyond the frame's edge the edge's own, one past the colours' end black) weighted
//! 1 2 1 / 2 4 2 / 1 2 1 and divided by 16, then mixed with the pixel by `strength`:
//! (1 - s) c + s b. The weighted mean is the exact sum over 16 rounded once to the nearest f32
//! (`field::mean`, the same words in scalar code and WGSL); `strength` 0 gives the input back
//! exactly and 1 the blur. One function per pixel reading the window (`Access::AtAny`).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The weights of the window's nine pixels, row by row from the top left.
const WEIGHTS: [i32; 9] = [1, 2, 1, 2, 4, 2, 1, 2, 1];

/// The blurred colour of pixel `px` of `colours`, a frame `size` large, mixed by `s` in 0 ..= 1.
#[inline]
fn blur(colours: &[Rgb], px: [u32; 2], size: [u32; 2], s: f32) -> Rgb {
    let v = field::window::gather(colours, px, size);
    if s == 0.0 {
        return v[4];
    }
    let mut sum = [field::mean::Exact::default(); 3];
    for (c, &w) in v.iter().zip(&WEIGHTS) {
        (0..3).for_each(|k| sum[k].add(c[k], w));
    }
    [0, 1, 2].map(|k| (1.0 - s) * v[4][k] + s * sum[k].mean())
}

const WGSL: &str = concat!(
    "\n",
    field::window::window_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    "fn $self.blurred(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let v = $self.window(px, screen);
    let s = clamp($knob.strength, 0.0, 1.0);
    if s == 0.0 {
        return Rgb(v[4].x, v[4].y, v[4].z);
    }
    let w = array<i32, 9>(1, 2, 1, 2, 4, 2, 1, 2, 1);
    var a0: array<i32, 21>;
    var a1: array<i32, 21>;
    var a2: array<i32, 21>;
    for (var i = 0; i < 9; i++) {
        $self.exact_add(&a0, v[i].x, w[i]);
        $self.exact_add(&a1, v[i].y, w[i]);
        $self.exact_add(&a2, v[i].z, w[i]);
    }
    let mean = vec3<f32>($self.exact_mean(&a0), $self.exact_mean(&a1), $self.exact_mean(&a2));
    let b = (1.0 - s) * v[4] + s * mean;
    return Rgb(b.x, b.y, b.z);
}
"
);

pub struct Node {
    /// The knob `strength` in f32, clamped to 0 ..= 1.
    s: f32,
}

/// `blur` per pixel, for scalar code built together.
#[inline]
pub fn blurred(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    blur(&colours.values, px, size, node.s)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| blur(colours, px, size, self.s));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blurred").carries("colour")],
        knobs: vec![KnobDecl {
            name: "strength",
            default: 1.0,
            doc: "the share of the blur, 0 to 1 (clamped): 1 the blur alone, between a mix of it and the pixel, 0 the input given back as it is",
            range: Some((0.0, 1.0)),
            ..Default::default()
        }],
        functions: vec![field::window::function("blurred", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blurred}"))],
        meta: &[("is", "technique"), ("effect", "blurring")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "The binomial blur: each channel the 3x3 window weighted 1 2 1 / 2 4 2 / 1 2 1 over 16, mixed with the pixel by strength.",
            mr_core::node_maker(|k| Box::new(Node { s: (k.get("strength") as f32).clamp(0.0, 1.0) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{blur, field};

    /// Colours of quarters and halves in a 5x4 frame: every sum exact in any order, so the
    /// blur is the weighted window to the bit, by the rows of the references.
    #[test]
    fn it_is_the_weighted_window_and_0_gives_the_input_back() {
        let size = [5, 4];
        let colours: Vec<[f32; 3]> = (0..20).map(|i| [(i % 7) as f32 * 0.25, (i % 3) as f32 * 0.5, -0.0]).collect();
        for i in 0..20u32 {
            let px = [i % 5, i / 5];
            let r = field::window::rows(&colours, [5, 4], px[0].into(), px[1].into());
            let row = |k: usize, j: usize| r[j][0][k] + 2.0 * r[j][1][k] + r[j][2][k];
            let want = [0, 1, 2].map(|k| (row(k, 0) + 2.0 * row(k, 1) + row(k, 2)) / 16.0);
            assert_eq!(blur(&colours, px, size, 1.0), want, "{px:?}");
            let same = blur(&colours, px, size, 0.0).map(f32::to_bits);
            assert_eq!(same, colours[i as usize].map(f32::to_bits));
        }
    }

    /// A flat image stays flat at any strength; a dot spreads as the weights say.
    #[test]
    fn a_flat_image_stays_and_a_dot_spreads_by_the_weights() {
        let flat = vec![[0.75; 3]; 12];
        assert!((0..12u32).all(|i| blur(&flat, [i % 4, i / 4], [4, 3], 0.5) == [0.75; 3]));
        let mut dot = vec![[0.0; 3]; 25];
        dot[12] = [16.0; 3];
        let at = |x, y| blur(&dot, [x, y], [5, 5], 1.0)[0];
        assert_eq!([at(2, 2), at(1, 2), at(1, 1), at(0, 0)], [4.0, 2.0, 1.0, 0.0]);
        assert_eq!(blur(&dot, [2, 2], [5, 5], 0.5)[0], 10.0);
    }
}
