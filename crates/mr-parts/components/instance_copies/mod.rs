//! The reference of instanced meshes laid out: every corner of every copy placed in `f64`,
//! rounded to `f32` last. Scalar only: the triangles go into a list in the copies' order, which
//! WGSL here (items emitting in no order) cannot keep.
mod known;

use std::sync::Arc;

use crate::edges::{
    instances::{self, Instance},
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, PickParts, Read, Set, Write};

/// The corner `p` where `instance` places it.
fn placed(instance: &Instance, p: [f32; 3]) -> [f32; 3] {
    let p = p.map(f64::from);
    instance.m.map(|row| {
        let r = row.map(f64::from);
        (r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]) as f32
    })
}

/// A copy of `mesh` per instance, copy by copy. Panics where the triangles' ids (index plus
/// one) would pass `u32`.
fn copies<S: Set>(instances: &[Instance], mesh: &[Triangle<S>]) -> Vec<Triangle<S>> {
    let (c, n) = (instances.len(), mesh.len());
    assert!(c.checked_mul(n).is_some_and(|all| all < u32::MAX as usize), "{c} instances of {n} triangles: more triangles than u32 ids name");
    instances
        .iter()
        .flat_map(|i| mesh.iter().map(move |t| Triangle { corners: t.corners.map(|p| placed(i, p)), ..*t }))
        .collect()
}

/// [`copies`] of the triangles holding the parts set.
struct Copies<'a, 'b>(&'a mut Io<'b>);

impl PickParts for Copies<'_, '_> {
    type Out = ();
    fn make<S: Set>(self) {
        let instances: instances::Value = self.0.input::<instances::Value>(0).clone();
        let mesh: triangles::Value<S> = self.0.input::<triangles::Value<S>>(1).clone();
        self.0.put::<triangles::Value<S>>(0, Arc::new(copies(&instances, &mesh)));
    }
}

/// `held`: the parts its triangles hold.
struct Node {
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.held != 0 {
            triangles::pick(self.held, Copies(io));
            return;
        }
        let instances: instances::Value = io.input::<instances::Value>(0).clone();
        let mesh = triangles::input(io, 1);
        io.put::<triangles::Value>(0, Arc::new(copies(&instances, &mesh)));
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
            "Reference: a copy of the triangles per instance, each corner placed in f64.",
            mr_core::node_maker(|k| Box::new(Node { held: triangles::held_out(k, 0) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 65536 copies of 65536 triangles: one more than ids name, refused before any is made.
    #[test]
    #[should_panic(expected = "65536 instances of 65536 triangles")]
    fn more_triangles_than_ids_name_are_refused() {
        let mesh = vec![Triangle { corners: [[0.0; 3]; 3], material: 1, parts: triangles::none() }; 1 << 16];
        copies::<triangles::Plain>(&vec![Instance::IDENTITY; 1 << 16], &mesh);
    }
}
