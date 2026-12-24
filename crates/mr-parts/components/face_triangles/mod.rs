//! The reference of faces made into triangles: for face `i` two triangles, `2i` and `2i + 1`,
//! the corners of its square (the cell's) taken from a 2 x 2 grid of points, a triangle of
//! three of them wound by trying the order (a, b, c) and swapping b and c where the cross
//! product (in `f64`) points against the face's normal; the face's material kept. The order of
//! the list is the faces' order: compared as the triangles type measures, triangle by
//! triangle, so a list in another order differs everywhere it differs.
mod known;


use crate::edges::{
    faces, ray_query,
    the_world::{self, materials::pictures},
    triangles::{self, Triangle},
};
use crate::side::side;
use mr_core::{Ray, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// `held`: the parts its triangles hold.
struct Node {
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: faces::Value = io.input::<faces::Value>(0).clone();
        let mut out = vec![];
        for f in set.iter() {
            out.extend(triangles::reference::rectangle(f.cell, f.normal, [1, 1], f.material));
        }
        // With the coordinates: each corner's place on the face (as a hit there has it) taken
        // into the rectangle of the face's mapping, in f64.
        // The pictures where given (an optional input) and the coordinates are held.
        let given = (self.held != 0).then(|| io.value(1)).flatten();
        let pics: pictures::Value = given.and_then(|v| v.downcast_ref::<pictures::Value>()).cloned().unwrap_or_default();
        let coordinates = |k: usize, t: &Triangle| {
            let f = &set[k / 2];
            let n = f.normal.map(f32::from);
            let m = (f.material as usize).checked_sub(1).and_then(|i| pics.faces.get(i)).and_then(|s| s[side(n)])?;
            Some(t.corners.map(|p| {
                let at = ray_query::place(&Ray { origin: p, dir: [0.0; 3] }, 0.0, f.cell, n);
                [0, 1].map(|i| (f64::from(m.at[i]) + f64::from(at[i]) * f64::from(m.size[i])) as f32)
            }))
        };
        triangles::give(io, 0, self.held, out, coordinates);
    }
}

pub type Is<'s> = crate::nodes::faces_triangles::FacesTriangles<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            faces::port("faces"),
            the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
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
            mr_core::node_maker(|k| Box::new(Node { held: triangles::held_out(k, 0) })),
        )
    })
}
