//! The reference of instanced meshes laid out: every corner of every copy placed
//! ([`instances::placed`]), copy by copy. Scalar only: the triangles go into a list in the copies' order, which
//! WGSL here (items emitting in no order) cannot keep.
mod known;

use crate::edges::{instances, triangles};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// `held`: the parts its triangles hold.
struct Node {
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let instances: instances::Value = io.input::<instances::Value>(0).clone();
        let mesh = io.input::<triangles::Value>(1).narrowed(self.held);
        if let Some(why) = instances::unnamed(instances.len(), mesh.len(), 1 << 32) {
            mr_core::refuse(why);
        }
        let copies = instances::each(&mesh, Some(&instances), |i, t| t.moved(|p| instances::placed(i, p)));
        io.put(0, mesh.remade(copies.collect()));
    }
}

pub type Is<'s> = crate::nodes::instances_triangles::InstancesTriangles<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![instances::port("instances"), triangles::port("triangles")],
        outputs: vec![triangles::port("triangles").carries("triangles")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("copies", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: a copy of the triangles per instance, each corner placed in double-f32 arithmetic.",
            mr_core::node_maker(|k| Box::new(Node { held: triangles::held_out(k, 0) })),
        )
    }
}
