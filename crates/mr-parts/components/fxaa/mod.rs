//! Post-processing: antialiasing on one finished image, after FXAA. Each pixel's luma (0.299 r +
//! 0.587 g + 0.114 b) and its four neighbours' give a range, max - min; a pixel whose range is at
//! most max(`floor`, `contrast` · (|max| + |min|)) is given back as it is. Otherwise the edge
//! runs along the rows where the lumas change more across them than along them (the 3x3
//! window's second differences, the middle line weighted twice; along the columns otherwise),
//! and its side is the neighbour across it with the larger luma step. From the pixel the edge is
//! followed both ways, at most `search` pixels, by the mean of the lumas on its two sides, until
//! that mean differs from the pixel's and its side's mean by a quarter of the larger step or
//! more (an end; none found: `search` pixels). Nearer the end whose mean lies on the other side
//! of that mean from the pixel's luma, the pixel is blended toward its side's neighbour by 1/2 -
//! d / (d1 + d2), d the nearer end's distance; otherwise it is given back. A pixel beyond the
//! frame's edge is the edge's own; one past the colours' end is black. `contrast` 1 or `search`
//! 0 gives the input back exactly. One function per pixel reading the 3x3 window and the
//! search's (`Access::AtAny`), all in f32; it differs from its f64 reference by rounding steps
//! (a few units in the last place). The rows' measure less the columns' is one sum over the nine
//! lumas whose terms are exact (coefficients 0 or powers of two, in the reference's order); it
//! and the six second differences giving its coefficients' signs are decided exactly
//! ([`field::sum_at_least_zero`]), so where two of them tie in real numbers of the lumas (a
//! corner of two flat colours: the rows' and the columns' measures equal) the edge runs along
//! the rows here, in the WGSL and in the reference alike. Lumas of equal colours are equal on
//! both sides; lumas that tie only in real numbers of different colours may still fall apart.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The longest search a knob gives.
const LONGEST: u32 = 64;

/// The smoothed colour of pixel `px` of `colours`, a frame `size` large, with the knobs of `node`.
#[inline]
fn smooth(colours: &[Rgb], px: [u32; 2], size: [u32; 2], node: &Node) -> Rgb {
    let at = |dx: i32, dy: i32| field::clamped_at(colours, px, [dx, dy], size);
    let l = |dx: i32, dy: i32| field::luma(at(dx, dy));
    let c = at(0, 0);
    let (m, n, s, w, e) = (field::luma(c), l(0, -1), l(0, 1), l(-1, 0), l(1, 0));
    let hi = m.max(n).max(s).max(w).max(e);
    let lo = m.min(n).min(s).min(w).min(e);
    if node.search == 0 || hi - lo <= node.floor.max(node.contrast * (hi.abs() + lo.abs())) {
        return c;
    }
    let (nw, ne, sw, se) = (l(-1, -1), l(1, -1), l(-1, 1), l(1, 1));
    // The rows' measure minus the columns', as one sum whose terms are exact (coefficients 0
    // or powers of two), each sign and the sum decided exactly (the reference's form), so that
    // a tie in real numbers of these lumas falls the same way here and there.
    let sign = |t: [f32; 3]| if field::sum_at_least_zero(t) { 1.0 } else { -1.0 };
    let (a1, a2, a3) = (sign([nw, sw, -2.0 * w]), sign([n, s, -2.0 * m]), sign([ne, se, -2.0 * e]));
    let (b1, b2, b3) = (sign([nw, ne, -2.0 * n]), sign([w, e, -2.0 * m]), sign([sw, se, -2.0 * s]));
    let rows = field::sum_at_least_zero([
        (a1 - b1) * nw, (a3 - b1) * ne, (a1 - b3) * sw, (a3 - b3) * se, 2.0 * (a2 + b1) * n,
        2.0 * (a2 + b3) * s, -2.0 * (a1 + b2) * w, -2.0 * (a3 + b2) * e, 4.0 * (b2 - a2) * m,
    ]);
    // Along the edge, and across it toward its side.
    let (along, across, l1, l2) =
        if rows { ([1, 0], [0, 1], n, s) } else { ([0, 1], [1, 0], w, e) };
    let (g1, g2) = (l1 - m, l2 - m);
    let (side, lside) = if g1.abs() >= g2.abs() { (-1, l1) } else { (1, l2) };
    let step = 0.25 * g1.abs().max(g2.abs());
    let mean = 0.5 * (lside + m);
    let end = |way: i32| {
        let mut found = (node.search, 0.0);
        for i in 1..=node.search as i32 {
            let (x, y) = (way * i * along[0], way * i * along[1]);
            let d = 0.5 * (l(x, y) + l(x + side * across[0], y + side * across[1])) - mean;
            found = (i as u32, d);
            if d.abs() >= step {
                break;
            }
        }
        found
    };
    let ((d1, e1), (d2, e2)) = (end(-1), end(1));
    let (d, far) = if d1 < d2 { (d1, e1) } else { (d2, e2) };
    if (far < 0.0) == (m < mean) {
        return c;
    }
    let o = 0.5 - d as f32 / (d1 + d2) as f32;
    let cs = at(side * across[0], side * across[1]);
    Rgb([0, 1, 2].map(|k| c[k] + o * (cs[k] - c[k])))
}

const WGSL: &str = concat!(
    "\n",
    field::luma_wgsl!("colour"),
    field::sum_at_least_zero_wgsl!(),
    "fn $self.smoothed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let search = i32(clamp($knob.search, 0.0, 64.0));
    let c = $self.at(px, 0, 0, screen);
    let m = $self.luma(px, 0, 0, screen);
    let n = $self.luma(px, 0, -1, screen);
    let s = $self.luma(px, 0, 1, screen);
    let w = $self.luma(px, -1, 0, screen);
    let e = $self.luma(px, 1, 0, screen);
    let hi = max(max(max(max(m, n), s), w), e);
    let lo = min(min(min(min(m, n), s), w), e);
    if search == 0 || hi - lo <= max(f32($knob.floor), f32($knob.contrast) * (abs(hi) + abs(lo))) {
        return Rgb(c.x, c.y, c.z);
    }
    let nw = $self.luma(px, -1, -1, screen);
    let ne = $self.luma(px, 1, -1, screen);
    let sw = $self.luma(px, -1, 1, screen);
    let se = $self.luma(px, 1, 1, screen);
    let z = 0.0;
    let a1 = select(-1.0, 1.0, $self.sum_at_least_zero(array(nw, sw, -2.0 * w, z, z, z, z, z, z)));
    let a2 = select(-1.0, 1.0, $self.sum_at_least_zero(array(n, s, -2.0 * m, z, z, z, z, z, z)));
    let a3 = select(-1.0, 1.0, $self.sum_at_least_zero(array(ne, se, -2.0 * e, z, z, z, z, z, z)));
    let b1 = select(-1.0, 1.0, $self.sum_at_least_zero(array(nw, ne, -2.0 * n, z, z, z, z, z, z)));
    let b2 = select(-1.0, 1.0, $self.sum_at_least_zero(array(w, e, -2.0 * m, z, z, z, z, z, z)));
    let b3 = select(-1.0, 1.0, $self.sum_at_least_zero(array(sw, se, -2.0 * s, z, z, z, z, z, z)));
    let rows = $self.sum_at_least_zero(array((a1 - b1) * nw, (a3 - b1) * ne, (a1 - b3) * sw,
        (a3 - b3) * se, 2.0 * (a2 + b1) * n, 2.0 * (a2 + b3) * s, -2.0 * (a1 + b2) * w,
        -2.0 * (a3 + b2) * e, 4.0 * (b2 - a2) * m));
    var along = vec2<i32>(0, 1);
    var across = vec2<i32>(1, 0);
    var l1 = w;
    var l2 = e;
    if rows {
        along = vec2<i32>(1, 0);
        across = vec2<i32>(0, 1);
        l1 = n;
        l2 = s;
    }
    let g1 = l1 - m;
    let g2 = l2 - m;
    var side = 1;
    var lside = l2;
    if abs(g1) >= abs(g2) {
        side = -1;
        lside = l1;
    }
    let step = 0.25 * max(abs(g1), abs(g2));
    let mean = 0.5 * (lside + m);
    var d = array<i32, 2>(search, search);
    var ends = array<f32, 2>(0.0, 0.0);
    for (var k = 0; k < 2; k++) {
        let way = 2 * k - 1;
        for (var i = 1; i <= search; i++) {
            let o = way * i * along;
            let v = 0.5 * ($self.luma(px, o.x, o.y, screen)
                + $self.luma(px, o.x + side * across.x, o.y + side * across.y, screen)) - mean;
            d[k] = i;
            ends[k] = v;
            if abs(v) >= step { break; }
        }
    }
    var near = d[1];
    var far = ends[1];
    if d[0] < d[1] {
        near = d[0];
        far = ends[0];
    }
    if (far < 0.0) == (m < mean) {
        return Rgb(c.x, c.y, c.z);
    }
    let o = 0.5 - f32(near) / f32(d[0] + d[1]);
    let cs = $self.at(px, side * across.x, side * across.y, screen);
    let r = c + o * (cs - c);
    return Rgb(r.x, r.y, r.z);
}
");

pub struct Node {
    /// The knob `contrast`.
    contrast: f32,
    /// The knob `floor`.
    floor: f32,
    /// The knob `search`, in whole pixels up to [`LONGEST`].
    search: u32,
}

/// `smoothed` per pixel, for scalar code built together.
#[inline]
pub fn smoothed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    smooth(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| smooth(&colours.values, px, size, self));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: crate::edges::field::knobs::EDGE_SEARCH.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{smoothed}"))],
        meta: &[("is", "technique"), ("effect", "antialiasing")],
        loss: mr_core::Loss::Rounding(&[("cpu", 3), ("gpu", 8)]),
        ..Component::new(
            "Antialiasing after FXAA: where the luma range of a pixel and its neighbours passes the thresholds, a blend toward the side of the edge by the nearer end's distance.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    contrast: k.get("contrast") as f32,
                    floor: k.get("floor") as f32,
                    search: k.get("search").clamp(0.0, LONGEST as f64) as u32,
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{Node, smooth};

    /// Random colours from -1 to 3 in frames from 1x1 to 9x7.
    fn frames() -> Vec<([u32; 2], Vec<Rgb>)> {
        let mut s = 0xdead_beef_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s as f32 / u32::MAX as f32
        };
        let sizes = [[1, 1], [2, 1], [5, 1], [9, 7], [3, 8]];
        sizes.map(|[w, h]| ([w, h], (0..w * h).map(|_| [0, 1, 2].map(|_| next() * 4.0 - 1.0)).map(Rgb).collect())).to_vec()
    }

    /// `contrast` 1 or `search` 0 gives every pixel back bit for bit; the defaults change some.
    #[test]
    fn its_off_values_give_the_input_back() {
        let on = Node { contrast: 0.125, floor: 0.03125, search: 8 };
        let mut changed = 0;
        for (size, colours) in frames() {
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let c = colours[(y * size[0] + x) as usize];
                    for off in [Node { contrast: 1.0, ..on }, Node { search: 0, ..on }] {
                        assert_eq!(smooth(&colours, [x, y], size, &off).map(f32::to_bits), c.map(f32::to_bits));
                    }
                    changed += (smooth(&colours, [x, y], size, &on) != c) as u32;
                }
            }
        }
        assert!(changed > 10, "{changed} changed");
    }

    /// A step in a row: the two pixels at its corners are blended a quarter toward the dark row
    /// (their nearer end 1 pixel away, the farther 3); every other pixel stays.
    #[test]
    fn a_step_is_smoothed_at_its_corners() {
        let (k, z) = (Rgb([0.5, 1.0, 0.25]), Rgb([0.0; 3]));
        let mut colours = vec![z; 6];
        colours.extend([z, z, k, k, k, z]);
        let on = Node { contrast: 0.125, floor: 0.03125, search: 8 };
        for (i, c) in colours.iter().enumerate() {
            let got = smooth(&colours, [i as u32 % 6, i as u32 / 6], [6, 2], &on);
            let want = if i == 8 || i == 10 { Rgb([0.375, 0.75, 0.1875]) } else { *c };
            assert_eq!(got, want, "pixel {i}");
        }
    }
}
