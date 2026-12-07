//! Post-processing: colour fringes on one finished image, chromatic aberration in its plainest
//! form. Each channel is read at its own whole-pixel offset along the row: red `n` pixels to the
//! left, green at the pixel itself, blue `n` pixels to the right, a pixel beyond the frame's edge
//! the edge's own and one past the colours' end black. Integer index arithmetic alone and no
//! sums, so the scalar code, the WGSL and the reference agree bit for bit; `n` 0 gives the input
//! back exactly. One function per pixel reading the colours at any index (`Access::AtAny`).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The largest offset; the knob is clamped to 0 ..= this.
pub const MOST: u32 = 16;

/// The colour of pixel `px` of `colours`, a frame `size` large, its red read `n` to the left
/// and its blue `n` to the right.
#[inline]
fn fringe(colours: &[Rgb], px: [u32; 2], size: [u32; 2], n: u32) -> Rgb {
    let at = |dx: i32| field::clamped_at(colours, px, [dx, 0], size);
    let n = n as i32;
    [at(-n)[0], at(0)[1], at(n)[2]]
}

const WGSL: &str = concat!(
    "\n",
    field::clamped_wgsl!("colour"),
    "fn $self.shifted(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let n = i32(clamp(floor($knob.n), 0.0, 16.0));
    let r = $self.at(px, -n, 0, screen).x;
    let g = $self.at(px, 0, 0, screen).y;
    return Rgb(r, g, $self.at(px, n, 0, screen).z);
}
"
);

pub struct Node {
    /// The offset, 0 ..= [`MOST`].
    n: u32,
}

/// `fringe` per pixel, for scalar code built together.
#[inline]
pub fn shifted(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    fringe(&colours.values, px, size, node.n)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| fringe(colours, px, size, self.n));
    }
}

const KNOB: KnobDecl = KnobDecl {
    name: "n",
    default: 2.0,
    doc: "how many pixels red is read to the left and blue to the right, 0 to 16 (its whole part, clamped); 0 the input given back as it is",
    modes: &[],
    range: Some((0.0, 16.0)),
};

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("shifted").carries("colour")],
        knobs: vec![KNOB],
        functions: vec![field::window::function("shifted", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{shifted}"))],
        meta: &[("is", "technique"), ("effect", "fringing")],
        ..Component::new(
            "Colour fringes: each pixel's red read n pixels to its left and its blue n pixels to its right.",
            mr_core::node_maker(|k| Box::new(Node { n: field::window::whole(k.get("n"), 0, MOST) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::fringe;

    /// Offset 0 the input bit for bit; offset 2 in a 6x1 row moves red right and blue left,
    /// the edges repeating; a column is not touched.
    #[test]
    fn channels_move_along_the_row_and_0_gives_the_input() {
        let colour = |i: u32| [i as f32, -0.0, 1.0 / (i as f32 + 1.0)];
        let colours: Vec<[f32; 3]> = (0..6).map(colour).collect();
        for x in 0..6u32 {
            let same = fringe(&colours, [x, 0], [6, 1], 0).map(f32::to_bits);
            assert_eq!(same, colours[x as usize].map(f32::to_bits));
            let got = fringe(&colours, [x, 0], [6, 1], 2);
            let (r, b) = ((x as i32 - 2).clamp(0, 5) as usize, (x + 2).min(5) as usize);
            assert_eq!(got, [colours[r][0], colours[x as usize][1], colours[b][2]]);
            assert_eq!(fringe(&colours, [0, x], [1, 6], 3), colours[x as usize]);
        }
    }
}
