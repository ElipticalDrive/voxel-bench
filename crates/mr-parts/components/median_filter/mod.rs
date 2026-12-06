//! Post-processing: a median filter on one finished image. Per channel, a pixel becomes the
//! median of the nine values of its 3x3 window, a pixel beyond the frame's edge the edge's own
//! and one past the colours' end black. The median is taken by a network of 19 exchanges, each
//! a minimum and a maximum (Paeth's network for nine), per channel at once: no arithmetic, so
//! the result is one of the nine values and the scalar code, the WGSL and the reference (a sort)
//! agree bit for bit. `radius` 0 (below 1) gives the input back exactly. One function per pixel
//! reading the window (`Access::AtAny`).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The exchanges of the network, in order: after them the fifth of the nine is their median.
const EXCHANGES: [(usize, usize); 19] = [
    (1, 2), (4, 5), (7, 8), (0, 1), (3, 4), (6, 7), (1, 2), (4, 5), (7, 8), (0, 3),
    (5, 8), (4, 7), (3, 6), (1, 4), (2, 5), (4, 7), (4, 2), (6, 4), (4, 2),
];

/// The median filtered colour of pixel `px` of `colours`, a frame `size` large, with the knobs
/// of `node`.
#[inline]
fn median(colours: &[Rgb], px: [u32; 2], size: [u32; 2], node: &Node) -> Rgb {
    if !node.on {
        return field::clamped_at(colours, px, [0, 0], size);
    }
    let mut v = field::window::gather(colours, px, size);
    for (a, b) in EXCHANGES {
        let (lo, hi) = ([0, 1, 2].map(|k| v[a][k].min(v[b][k])), [0, 1, 2].map(|k| v[a][k].max(v[b][k])));
        (v[a], v[b]) = (lo, hi);
    }
    v[4]
}

const WGSL: &str = concat!(
    "\n",
    field::window::window_wgsl!("colour"),
    "fn $self.swap(v: ptr<function, array<vec3<f32>, 9>>, a: u32, b: u32) {
    let lo = min((*v)[a], (*v)[b]);
    (*v)[b] = max((*v)[a], (*v)[b]);
    (*v)[a] = lo;
}

fn $self.median_of(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    if $knob.radius < 1.0 {
        let c = $self.at(px, 0, 0, screen);
        return Rgb(c.x, c.y, c.z);
    }
    var v = $self.window(px, screen);
    let a = array<u32, 19>(1u, 4u, 7u, 0u, 3u, 6u, 1u, 4u, 7u, 0u, 5u, 4u, 3u, 1u, 2u, 4u, 4u, 6u, 4u);
    let b = array<u32, 19>(2u, 5u, 8u, 1u, 4u, 7u, 2u, 5u, 8u, 3u, 8u, 7u, 6u, 4u, 5u, 7u, 2u, 4u, 2u);
    for (var i = 0u; i < 19u; i++) {
        $self.swap(&v, a[i], b[i]);
    }
    return Rgb(v[4].x, v[4].y, v[4].z);
}
"
);

pub struct Node {
    /// The knob `radius` at 1 or more: the window of nine; below: the pixel alone.
    on: bool,
}

/// `median` per pixel, for scalar code built together.
#[inline]
pub fn median_of(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    median(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| median(colours, px, size, self));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("filtered").carries("colour")],
        knobs: vec![KnobDecl {
            name: "radius",
            default: 1.0,
            doc: "the window's reach in pixels: 1 (or more) the 3x3 window, 0 (or less than 1) the pixel alone, given back as it is",
            ..Default::default()
        }],
        functions: vec![field::window::function("median_of", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{median_of}"))],
        meta: &[("is", "technique"), ("effect", "denoising")],
        ..Component::new(
            "Median filter: each channel the median of its 3x3 window, by a network of minima and maxima.",
            mr_core::node_maker(|k| Box::new(Node { on: k.get("radius") >= 1.0 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, field, median};

    /// Colours of few distinct values (many ties, both zeros among them) in frames from 1x1
    /// to 9x7.
    fn frames() -> Vec<([u32; 2], Vec<[f32; 3]>)> {
        let mut s = 0x9e37_79b9_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            [-1.0, -0.0, 0.0, 0.25, 0.5, 1.5, 3.0][(s % 7) as usize]
        };
        let sizes = [[1, 1], [2, 1], [1, 3], [5, 2], [9, 7], [3, 8], [6, 6]];
        let mut colour = || [0, 1, 2].map(|_| next());
        sizes.iter().flat_map(|&[w, h]| (0..20).map(move |_| [w, h])).map(|[w, h]| ([w, h], (0..w * h).map(|_| colour()).collect())).collect()
    }

    /// Every pixel the fifth of its window's nine values sorted, by value; `off` the pixel
    /// bit for bit.
    #[test]
    fn it_is_the_fifth_of_the_window_sorted_and_off_gives_the_input_back() {
        let (on, off) = (Node { on: true }, Node { on: false });
        for (size, colours) in frames() {
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let got = median(&colours, [x, y], size, &on);
                    let sorted = field::window::sorted(&colours, size.map(i64::from), x.into(), y.into());
                    assert_eq!(got, sorted.map(|v| v[4]), "{x}, {y} of {size:?}");
                    let c = field::clamped_at(&colours, [x, y], [0, 0], size);
                    assert_eq!(median(&colours, [x, y], size, &off).map(f32::to_bits), c.map(f32::to_bits));
                }
            }
        }
    }

    /// A lone bright pixel on black is gone; the edge between a dark row and two bright ones
    /// stays where it is.
    #[test]
    fn a_dot_goes_and_an_edge_stays() {
        let (z, b) = ([0.0; 3], [1.0; 3]);
        let on = Node { on: true };
        let dot = vec![z, z, z, z, b, z, z, z, z];
        assert_eq!(median(&dot, [1, 1], [3, 3], &on), z);
        let edge = vec![z, z, z, b, b, b, b, b, b];
        let got: Vec<_> = (0..9).map(|i| median(&edge, [i % 3, i / 3], [3, 3], &on)).collect();
        assert_eq!(got, edge);
    }
}
