//! Post-processing: dark outlines along the edges of one finished image, after Sobel. The lumas
//! of a pixel's 3x3 window (`field::luma`; a pixel beyond the frame's edge the edge's own, one
//! past the colours' end black), l0 to l8 row by row from the top left, give the two Sobel sums
//! gx = ((l2 - l0) + 2 (l5 - l3)) + (l8 - l6) and gy = ((l6 - l0) + 2 (l7 - l1)) + (l8 - l2),
//! added in this order in the scalar code and the WGSL alike, and the measure |gx| + |gy| (no
//! square root); the pixel is darkened to c · (1 - `strength` · min(measure, 1)). `strength` 0
//! gives the input back exactly. One function per pixel reading the window (`Access::AtAny`),
//! in f32; the weights are powers of two, so only the order of the additions and the lumas'
//! products (fused into one step or not) part it from its reference, by rounding steps.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The outlined colour of pixel `px` of `colours`, a frame `size` large, at `strength`.
#[inline]
fn outline(colours: &[Rgb], px: [u32; 2], size: [u32; 2], strength: f32) -> Rgb {
    let window = field::window::gather(colours, px, size);
    let c = window[4];
    if strength == 0.0 {
        return c;
    }
    let l = window.map(field::luma);
    let gx = ((l[2] - l[0]) + 2.0 * (l[5] - l[3])) + (l[8] - l[6]);
    let gy = ((l[6] - l[0]) + 2.0 * (l[7] - l[1])) + (l[8] - l[2]);
    let keep = 1.0 - strength * (gx.abs() + gy.abs()).min(1.0);
    c.map(|v| v * keep)
}

const WGSL: &str = concat!(
    "\n",
    field::luma_wgsl!("colour"),
    "fn $self.outlined(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let c = $self.at(px, 0, 0, screen);
    let strength = f32($knob.strength);
    if strength == 0.0 {
        return Rgb(c.x, c.y, c.z);
    }
    var l: array<f32, 9>;
    for (var i = 0; i < 9; i++) {
        l[i] = $self.luma(px, i % 3 - 1, i / 3 - 1, screen);
    }
    let gx = ((l[2] - l[0]) + 2.0 * (l[5] - l[3])) + (l[8] - l[6]);
    let gy = ((l[6] - l[0]) + 2.0 * (l[7] - l[1])) + (l[8] - l[2]);
    let r = c * (1.0 - strength * min(abs(gx) + abs(gy), 1.0));
    return Rgb(r.x, r.y, r.z);
}
"
);

pub struct Node {
    /// The knob `strength`, 0 to 1.
    strength: f32,
}

/// `outline` per pixel, for scalar code built together.
#[inline]
pub fn outlined(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    outline(&colours.values, px, size, node.strength)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| outline(colours, px, size, self.strength));
    }
}

const KNOB: KnobDecl = KnobDecl {
    name: "strength",
    default: 1.0,
    doc: "how dark an edge is drawn, 0 to 1: a pixel kept at 1 - strength · min(|gx| + |gy|, 1) of itself (0: unchanged; 1: black where the measure reaches 1)",
    modes: &[],
    range: None,
};

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("outlined").carries("colour")],
        knobs: vec![KNOB],
        functions: vec![field::window::function("outlined", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{outlined}"))],
        meta: &[("is", "technique"), ("effect", "outlining")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "Dark outlines: each pixel darkened by strength times its Sobel measure |gx| + |gy| of the lumas, at most 1.",
            mr_core::node_maker(|k| Box::new(Node { strength: k.get("strength").clamp(0.0, 1.0) as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{field, outline};

    /// `strength` 0 the input bit for bit; a flat frame untouched at any strength; a vertical
    /// step from 0 to 1 at full strength: the two columns at it black, the others kept.
    #[test]
    fn a_step_is_outlined_and_0_gives_the_input() {
        let size = [4, 3];
        let colour = |i: u32| [i as f32 / 7.0, -0.0, 1.0 / (i as f32 + 1.0)];
        let colours: Vec<[f32; 3]> = (0..12).map(colour).collect();
        let flat = vec![[0.5f32; 3]; 12];
        let step: Vec<[f32; 3]> = (0..12).map(|i| [(i % 4 / 2) as f32; 3]).collect();
        for i in 0..12u32 {
            let px = [i % 4, i / 4];
            let same = outline(&colours, px, size, 0.0).map(f32::to_bits);
            assert_eq!(same, field::clamped_at(&colours, px, [0, 0], size).map(f32::to_bits));
            assert_eq!(outline(&flat, px, size, 1.0), [0.5; 3]);
            let want = if px[0] == 2 { [0.0; 3] } else { step[i as usize] };
            assert_eq!(outline(&step, px, size, 1.0), want, "{px:?}");
        }
    }
}
