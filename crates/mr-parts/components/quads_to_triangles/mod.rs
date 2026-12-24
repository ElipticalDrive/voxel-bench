//! Quads made into triangles: two for each quad, in the quads' order (quad `i` gives triangles
//! `2i` and `2i + 1`), their corners the corners of the quad's rectangle, wound in closed form
//! ([`triangles::rectangle`]); the quad's material kept. No corner is added where quads of
//! different sizes meet: the triangle queries decide edges exactly. Scalar only: the triangles go
//! into a list in the quads' order, which WGSL here (items emitting in no order) cannot keep.
use crate::edges::{quads, triangles};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// `held`: the parts its triangles are asked to hold. It gives none, so each holds its value of
/// none (a value shown is asked to hold every part of its type).
struct Node {
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: quads::Value = io.input::<quads::Value>(0).clone();
        let out: Vec<_> = set.iter().flat_map(|q| triangles::rectangle(q.cell, q.normal, q.extent, q.material)).collect();
        triangles::give(io, 0, self.held, out, |_, _| None);
    }
}

pub type Is<'s> = crate::nodes::quads_triangles::QuadsTriangles<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![quads::port("quads")],
        outputs: vec![triangles::port("triangles")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("triangles", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "Two triangles to each quad, wound to face as it does.",
            mr_core::node_maker(|k| Box::new(Node { held: triangles::held_out(k, 0) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::triangles;
    use mr_core::Ray;

    /// A 2x1 quad beside two 1x1 quads, their corner between them on its edge (a T-junction):
    /// a ray through any point of the shared edge, straight or slanted, is met by a triangle of
    /// each side.
    #[test]
    fn a_point_on_an_edge_shared_by_quads_of_different_sizes_is_met_from_both_sides() {
        let quad = |x: i32, y: i32, width: u32| triangles::rectangle([x, y, 0], [0, 0, 1], [width, 1], 1);
        let long = quad(0, 0, 2).to_vec();
        let short = [quad(0, 1, 1), quad(1, 1, 1)].concat();
        for x in [0.0f32, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0] {
            for dir in [[0.0, 0.0, -1.0], [0.25, 0.5, -1.0], [-0.5, -0.25, -1.0]] {
                // Through (x, 1, 1), on the plane of the quads' faces.
                let origin = [x - 2.0 * dir[0], 1.0 - 2.0 * dir[1], 3.0];
                let ray = Ray { origin, dir };
                for side in [&long, &short] {
                    assert!(side.iter().any(|t| triangles::reference::meet(t, &ray, 10.0, true).is_some()), "{x} {dir:?}");
                }
            }
        }
    }

    /// Every axis, sign and extents from 1 to 4: each triangle's cross product is the normal
    /// times the rectangle's area in cells, its corners are corners of the rectangle, and both
    /// triangles are those of the winding found by trying.
    #[test]
    fn the_winding_in_closed_form_is_the_one_the_cross_product_finds() {
        let cell = [2, -3, 5];
        for (axis, sign) in (0..3).flat_map(|a| [(a, 1i8), (a, -1)]) {
            for extent in (1..=4u32).flat_map(|b| (1..=4u32).map(move |c| [b, c])) {
                let mut normal = [0i8; 3];
                normal[axis] = sign;
                let got = triangles::rectangle(cell, normal, extent, 9);
                assert_eq!(got, triangles::reference::rectangle(cell, normal, extent, 9));
                let area = f64::from(extent[0] * extent[1]);
                let mut low = cell.map(f64::from);
                low[axis] += f64::from(u8::from(sign > 0));
                let mut high = low;
                high[(axis + 1) % 3] += f64::from(extent[0]);
                high[(axis + 2) % 3] += f64::from(extent[1]);
                for t in got {
                    let p = t.corners.map(|p| p.map(f64::from));
                    let (u, v) = ([0, 1, 2].map(|i| p[1][i] - p[0][i]), [0, 1, 2].map(|i| p[2][i] - p[0][i]));
                    let n = triangles::reference::cross(u, v);
                    assert_eq!(n, normal.map(|s| f64::from(s) * area), "{normal:?} {extent:?}");
                    assert!(p.iter().all(|p| (0..3).all(|i| p[i] == low[i] || p[i] == high[i])), "{p:?}");
                    assert_eq!(t.material, 9);
                }
            }
        }
    }
}
