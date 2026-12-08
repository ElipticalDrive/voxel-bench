//! The reference of faces made into triangles: for face `i` two triangles, `2i` and `2i + 1`,
//! the corners of its square (the cell's) taken from a 2 x 2 grid of points, a triangle of
//! three of them wound by trying the order (a, b, c) and swapping b and c where the cross
//! product (in `f64`) points against the face's normal; the face's material kept. The order of
//! the list is the faces' order: compared as the triangles type measures, triangle by
//! triangle, so a list in another order differs everywhere it differs.
mod known;

use std::sync::Arc;

use crate::edges::{
    faces,
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: &faces::Value = io.input(0);
        let mut out = vec![];
        for f in set.iter() {
            let a = f.axis();
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            let at = |u: usize, v: usize| {
                let mut p = f.cell.map(|x| x as f32);
                p[a] += (f.normal[a] > 0) as i32 as f32;
                p[b] += u as f32;
                p[c] += v as f32;
                p
            };
            for [x, y, z] in [[(0, 0), (1, 0), (1, 1)], [(0, 0), (1, 1), (0, 1)]] {
                let mut corners = [at(x.0, x.1), at(y.0, y.1), at(z.0, z.1)];
                let [p, q, r] = corners.map(|p| p.map(f64::from));
                let (u, v) = ([0, 1, 2].map(|i| q[i] - p[i]), [0, 1, 2].map(|i| r[i] - p[i]));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                if n[a] * f64::from(f.normal[a]) < 0.0 {
                    corners.swap(1, 2);
                }
                out.push(Triangle { corners, material: f.material, parts: crate::edges::triangles::none() });
            }
        }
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
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: two triangles to each face, the winding tried and turned by the cross product.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
