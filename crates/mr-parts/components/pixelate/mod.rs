//! Post-processing: a mosaic of one finished image. The frame is cut into square blocks of side
//! `n` from its top left corner; every pixel takes the colour of its block's first cell (the
//! block's top left pixel, always inside the frame), one past the colours' end black. Integer
//! index arithmetic alone and no averaging, so the scalar code, the WGSL and the reference agree
//! bit for bit; `n` 1 gives the input back exactly. One function per pixel reading the colours
//! at any index (`Access::AtAny`).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The largest block side; the knob is clamped to 1 ..= this.
pub const MOST: u32 = 64;

/// The block side the knob `n` asks for: its whole part (taken in f32, as the WGSL reads it)
/// clamped to 1 ..= [`MOST`].
pub fn side(n: f64) -> u32 {
    ((n as f32).floor().clamp(1.0, MOST as f32) as u32).max(1)
}

/// The colour of pixel `px` of `colours`, a frame `size` large, in blocks of side `n`.
#[inline]
fn mosaic(colours: &[Rgb], px: [u32; 2], size: [u32; 2], n: u32) -> Rgb {
    field::clamped_at(colours, px, [-((px[0] % n) as i32), -((px[1] % n) as i32)], size)
}

const WGSL: &str = concat!(
    "\n",
    field::clamped_wgsl!("colour"),
    "fn $self.pixelated(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let n = u32(clamp(floor($knob.n), 1.0, 64.0));
    let c = $self.at(px, -i32(px.x % n), -i32(px.y % n), screen);
    return Rgb(c.x, c.y, c.z);
}
"
);

pub struct Node {
    /// The block side, 1 ..= [`MOST`].
    n: u32,
}

/// `mosaic` per pixel, for scalar code built together.
#[inline]
pub fn pixelated(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    mosaic(&colours.values, px, size, node.n)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| mosaic(colours, px, size, self.n));
    }
}

const KNOB: KnobDecl = KnobDecl {
    name: "n",
    default: 4.0,
    doc: "the side of the square blocks in pixels, 1 to 64 (its whole part, clamped): each pixel takes its block's top left pixel; 1 the input given back as it is",
    modes: &[],
};

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("pixelated").carries("colour")],
        knobs: vec![KNOB],
        functions: vec![field::window::function("pixelated", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{pixelated}"))],
        meta: &[("is", "technique"), ("effect", "mosaic")],
        ..Component::new(
            "A mosaic: each pixel the colour of the top left pixel of its square block of side n.",
            mr_core::node_maker(|k| Box::new(Node { n: side(k.get("n")) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{field, mosaic, side};

    /// The knob's whole part, clamped.
    #[test]
    fn the_side_is_the_knob_s_whole_part_clamped() {
        let got = [-3.0, 0.0, 0.5, 1.0, 1.9, 2.0, 7.5, 64.0, 100.0].map(side);
        assert_eq!(got, [1, 1, 1, 1, 1, 2, 7, 64, 64]);
    }

    /// Side 1 the input bit for bit; a side past the frame one colour, the first pixel's.
    #[test]
    fn side_1_gives_the_input_and_a_large_side_the_first_pixel() {
        let size = [7, 5];
        let colours: Vec<[f32; 3]> = (0..35).map(|i| [i as f32, -0.0, 1.0 / (i as f32 + 1.0)]).collect();
        for i in 0..35u32 {
            let px = [i % 7, i / 7];
            let same = mosaic(&colours, px, size, 1).map(f32::to_bits);
            assert_eq!(same, field::clamped_at(&colours, px, [0, 0], size).map(f32::to_bits));
            assert_eq!(mosaic(&colours, px, size, 8), colours[0]);
        }
    }

    /// Blocks of side 2 in a 5x3 frame: the partial blocks at the right and bottom edges keep
    /// their top left pixel.
    #[test]
    fn partial_blocks_keep_their_top_left_pixel() {
        let colours: Vec<[f32; 3]> = (0..15).map(|i| [i as f32; 3]).collect();
        let got: Vec<f32> = (0..15u32).map(|i| mosaic(&colours, [i % 5, i / 5], [5, 3], 2)[0]).collect();
        let want = [0, 0, 2, 2, 4, 0, 0, 2, 2, 4, 10, 10, 12, 12, 14].map(|v| v as f32);
        assert_eq!(got, want);
    }
}
