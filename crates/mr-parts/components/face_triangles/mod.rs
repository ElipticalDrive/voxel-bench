//! The reference of faces made into triangles: for face `i` two triangles, `2i` and `2i + 1`,
//! the corners of its square (the cell's) taken from a 2 x 2 grid of points, a triangle of
//! three of them wound by trying the order (a, b, c) and swapping b and c where the cross
//! product (in `f64`) points against the face's normal; the face's material kept. The order of
//! the list is the faces' order: compared as the triangles type measures, triangle by
//! triangle, so a list in another order differs everywhere it differs.
mod known;


use crate::edges::{
    faces, ray_query,
    the_world::materials::{self, pictures::{self, Shown}},
    triangles::{self, Cornered, Triangle},
};
use crate::side::side;
use mr_core::{Ray, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// `held`: the parts its triangles hold; `fractional`: made with fractional coordinates.
struct Node {
    held: u32,
    fractional: bool,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: faces::Value = io.input::<faces::Value>(0).clone();
        let mut out = vec![];
        for f in set.iter() {
            out.extend(triangles::reference::rectangle(f.cell, f.normal, [1, 1], f.material));
        }
        // With the coordinates: each corner's place on the face (as a hit there has it) taken by
        // the face's mapping to its texture's coordinates.
        // The pictures where given (an optional input) and the coordinates are held.
        let given = (self.held != 0).then(|| io.value(1)).flatten();
        let pics: pictures::Value = given.and_then(|v| v.downcast_ref::<pictures::Value>()).cloned().unwrap_or_default();
        let shown = Shown::of(&pics, self.fractional);
        let coordinates = |k: usize, t: &Triangle| {
            let f = &set[k / 2];
            let n = f.normal.map(f32::from);
            let corner = |p| {
                let place = ray_query::place(&Ray { origin: p, dir: [0.0; 3] }, 0.0, f.cell, n);
                shown.corner(f.material, side(n), place)
            };
            let [a, b, c] = t.corners.map(corner);
            let ((a, number), (b, _), (c, _)) = (a?, b?, c?);
            Some(Cornered { picture: number + 1, at: [a, b, c] })
        };
        triangles::give(io, 0, self.held, out, coordinates);
    }
}

pub type Is<'s> = crate::nodes::faces_triangles::FacesTriangles<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            faces::port("faces"),
            materials::pictures_port(),
            crate::edges::camera_data::port("view"),
        ],
        outputs: vec![triangles::port("triangles").gives(triangles::COORDINATES)],
        functions: vec![FnDecl {
            // The view is read for the features it requests alone, when the node is made: no
            // function reads it, so a view that changes runs nothing again.
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("triangles", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: two triangles to each face, the winding tried and turned by the cross product.",
            mr_core::node_maker(|k| {
                let fractional = k.with(pictures::FRACTIONAL_COORDINATES.name);
                Box::new(Node { held: triangles::held_out(k, 0), fractional })
            }),
        )
    })
}
