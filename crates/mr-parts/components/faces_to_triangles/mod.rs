//! Faces made into triangles: two for each face, in the faces' order (face `i` gives triangles
//! `2i` and `2i + 1`), their corners the corners of the face's square (the cell's corners),
//! wound so that [`triangles::orientation`] of either gives the face's normal; the face's
//! material kept. Scalar only: the triangles go into a list in the faces' order, which WGSL here
//! (items emitting in no order) cannot keep.
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The two triangles of `face`: the square's corners p00, p10, p01, p11 (steps along the axes
/// after the normal's, `b` then `c`, in the cell's own order), (p00, p10, p11) and (p00, p11,
/// p01) turn from `b` to `c`, which is towards +a; a face towards -a takes the other turn.
#[inline]
pub fn triangles_of(face: &Face) -> [Triangle; 2] {
    let a = face.axis();
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let corner = |u: f32, v: f32| {
        let mut p = face.cell.map(|v| v as f32);
        p[a] += (face.normal[a] > 0) as i32 as f32;
        p[b] += u;
        p[c] += v;
        p
    };
    let [p00, p10, p01, p11] = [corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0)];
    let m = face.material;
    if face.normal[a] > 0 {
        [Triangle { corners: [p00, p10, p11], material: m }, Triangle { corners: [p00, p11, p01], material: m }]
    } else {
        [Triangle { corners: [p00, p11, p10], material: m }, Triangle { corners: [p00, p01, p11], material: m }]
    }
}

/// The triangles of the faces, as the node's own `call` and scalar code built together alike.
#[inline]
pub fn triangles(set: &faces::Value) -> Vec<Triangle> {
    set.iter().flat_map(triangles_of).collect()
}

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: &faces::Value = io.input(0);
        let out = triangles(set);
        io.put::<triangles::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![faces::port("faces")],
        outputs: vec![triangles::port("triangles")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("triangles", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "Two triangles to each face, wound to face as it does.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face of every orientation: the triangles' normal by the cross product points as
    /// the face's normal, the corners are corners of the cell, the area is 1/2 each.
    #[test]
    fn the_winding_gives_the_faces_normal() {
        for axis in 0..3 {
            for sign in [1i8, -1] {
                let mut normal = [0i8; 3];
                normal[axis] = sign;
                let f = Face { cell: [2, -3, 5], normal, material: 9 };
                for t in triangles_of(&f) {
                    let [a, b, c] = t.corners.map(|p| p.map(f64::from));
                    let (u, v) = ([0, 1, 2].map(|i| b[i] - a[i]), [0, 1, 2].map(|i| c[i] - a[i]));
                    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                    assert_eq!(n, normal.map(|s| f64::from(s) * 1.0), "{f:?}");
                    assert_eq!(triangles::orientation(n, true), normal.map(f32::from));
                    assert_eq!(t.material, 9);
                }
            }
        }
    }
}
