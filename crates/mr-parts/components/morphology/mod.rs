//! Post-processing: dilation or erosion of one finished image. Per channel, a pixel becomes the
//! maximum (dilation, `grow` above 0) or the minimum (erosion, `grow` below 0) of the nine values
//! of its 3x3 window, a pixel beyond the frame's edge the edge's own and one past the colours'
//! end black. No arithmetic: the result is one of the nine values, so the scalar code, the WGSL
//! and the reference (a sort) agree bit for bit. `grow` 0 gives the input back exactly. One
//! function per pixel reading the window (`Access::AtAny`).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The dilated or eroded colour of pixel `px` of `colours`, a frame `size` large, with the knob
/// of `node`.
#[inline]
fn morph(colours: &[Rgb], px: [u32; 2], size: [u32; 2], node: &Node) -> Rgb {
    let v = field::window::gather(colours, px, size);
    match node.grow {
        0 => v[4],
        1 => v.iter().fold(v[4], |m, c| [0, 1, 2].map(|k| m[k].max(c[k]))),
        _ => v.iter().fold(v[4], |m, c| [0, 1, 2].map(|k| m[k].min(c[k]))),
    }
}

const WGSL: &str = concat!(
    "\n",
    field::window::window_wgsl!("colour"),
    "fn $self.morphed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let v = $self.window(px, screen);
    var m = v[4];
    for (var i = 0; i < 9; i++) {
        if $knob.grow > 0.0 {
            m = max(m, v[i]);
        } else if $knob.grow < 0.0 {
            m = min(m, v[i]);
        }
    }
    return Rgb(m.x, m.y, m.z);
}
"
);

pub struct Node {
    /// The sign of the knob `grow`: 1 dilation, -1 erosion, 0 none.
    grow: i8,
}

/// `morph` per pixel, for scalar code built together.
#[inline]
pub fn morphed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    morph(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| morph(colours, px, size, self));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("morphed").carries("colour")],
        knobs: vec![KnobDecl {
            name: "grow",
            default: 1.0,
            doc: "by its sign: above 0 dilation (each channel the maximum of the 3x3 window), below 0 erosion (the minimum), 0 the input given back as it is",
            ..Default::default()
        }],
        functions: vec![field::window::function("morphed", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{morphed}"))],
        meta: &[("is", "technique"), ("effect", "dilation")],
        ..Component::new(
            "Dilation or erosion: each channel the maximum or the minimum of its 3x3 window.",
            mr_core::node_maker(|k| {
                let grow = k.get("grow");
                Box::new(Node { grow: (grow > 0.0) as i8 - (grow < 0.0) as i8 })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, field, morph};

    /// Colours of few distinct values (many ties) in frames from 1x1 to 9x7.
    fn frames() -> Vec<([u32; 2], Vec<[f32; 3]>)> {
        let mut s = 0x7f4a_7c15_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            [-1.0, 0.0, 0.25, 0.5, 1.5, 3.0][(s % 6) as usize]
        };
        let sizes = [[1, 1], [2, 1], [1, 3], [5, 2], [9, 7], [3, 8], [6, 6]];
        let mut colour = || [0, 1, 2].map(|_| next());
        let frames = sizes.iter().flat_map(|&[w, h]| (0..20).map(move |_| [w, h]));
        frames.map(|[w, h]| ([w, h], (0..w * h).map(|_| colour()).collect())).collect()
    }

    /// Dilation the last of the window's nine values sorted, erosion the first; 0 the pixel
    /// bit for bit.
    #[test]
    fn it_is_the_window_s_end_and_0_gives_the_input_back() {
        let nodes = [-1, 0, 1].map(|grow| Node { grow });
        for (size, colours) in frames() {
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let got = nodes.each_ref().map(|n| morph(&colours, [x, y], size, n));
                    let sorted = field::window::sorted(&colours, size.map(i64::from), x.into(), y.into());
                    assert_eq!(got[0], sorted.map(|v| v[0]), "{x}, {y} of {size:?}");
                    assert_eq!(got[2], sorted.map(|v| v[8]), "{x}, {y} of {size:?}");
                    let c = field::clamped_at(&colours, [x, y], [0, 0], size);
                    assert_eq!(got[1].map(f32::to_bits), c.map(f32::to_bits));
                }
            }
        }
    }

    /// A bright dot on black (5x5) grows to its 3x3 square; eroded, it is gone.
    #[test]
    fn a_dot_grows_to_a_square_and_erodes_away() {
        let mut dot = vec![[0.0; 3]; 25];
        dot[12] = [1.0; 3];
        let at = |grow, i: u32| morph(&dot, [i % 5, i / 5], [5, 5], &Node { grow })[0];
        let square = |i: u32| ((i % 5).abs_diff(2) <= 1 && (i / 5).abs_diff(2) <= 1) as u32 as f32;
        assert!((0..25).all(|i| at(1, i) == square(i)));
        assert!((0..25).all(|i| at(-1, i) == 0.0));
    }
}
