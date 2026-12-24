//! A mesh voxelised: the cells its triangles cover, kept as changes to the world, so that every
//! storage built from world changes takes meshes. What its components share: their declaration
//! and run ([`voxeliser`]) and the cells of a triangle's bounds ([`bounds`]).
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::the_world::{self, geometry};
use crate::edges::triangles;
use mr_core::{Access, Component, Domain, DynNode, EdgeOf, FnDecl, Io, MetaField, NodeType, Out, Read, Write};

/// Which cells a mesh stands for: those its `surface` passes through.
const FILL: MetaField = MetaField {
    name: "fill",
    doc: "Which cells a mesh stands for; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The cells the triangles cover, as changes since the last run: each covered cell set to the material of the first-listed triangle covering it, each cell covered at the last run and not now set to 0, a cell whose material is unchanged not listed; sorted by (z, y, x).",
        inputs: vec![EdgeOf::of::<triangles::Value>()],
        outputs: vec![EdgeOf::of::<geometry::Value>()],
        form: &[MetaField::IS_COMPARED, FILL],
        ..Default::default()
    }
}

/// A triangle's corners.
pub type Corners = [[f64; 3]; 3];

/// The cells a voxeliser says a triangle covers, each once, in any order.
type Covered = fn(&Corners) -> Vec<[i32; 3]>;

/// The cells whose closed boxes `[c, c + 1]³` meet the closed bounds of a triangle.
pub fn bounds(v: &Corners) -> impl Iterator<Item = [i32; 3]> + use<> {
    let lo = [0, 1, 2].map(|a| v[0][a].min(v[1][a]).min(v[2][a]).ceil() as i32 - 1);
    let hi = [0, 1, 2].map(|a| v[0][a].max(v[1][a]).max(v[2][a]).floor() as i32);
    (lo[2]..=hi[2]).flat_map(move |z| (lo[1]..=hi[1]).flat_map(move |y| (lo[0]..=hi[0]).map(move |x| [x, y, z])))
}

struct Node {
    covered: Covered,
    /// The cells covered at the last run and their materials, keyed `[z, y, x]`: the order of
    /// the changes.
    last: BTreeMap<[i32; 3], u16>,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mut now = BTreeMap::new();
        for t in triangles::input(io, 0).iter() {
            for [x, y, z] in (self.covered)(&t.corners.map(|p| p.map(f64::from))) {
                now.entry([z, y, x]).or_insert(t.material);
            }
        }
        let gone = self.last.keys().filter(|k| !now.contains_key(*k)).map(|&k| (k, 0));
        let mut changes: BTreeMap<[i32; 3], u16> = gone.collect();
        changes.extend(now.iter().filter(|&(k, m)| self.last.get(k) != Some(m)));
        self.last = now;
        let changes = changes.into_iter().map(|([z, y, x], material)| ([x, y, z], material).into());
        io.put::<geometry::Value>(0, Arc::new(changes.collect()));
    }
}

/// A component of this type stating itself as `doc`, its function in `apis`, a triangle
/// covering the cells `covered` says.
pub fn voxeliser(doc: &'static str, apis: Vec<&'static str>, covered: Covered) -> Component {
    Component {
        inputs: vec![triangles::port("triangles")],
        outputs: vec![the_world::port("changes").gives("geometry")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis,
            ..FnDecl::new("changes", Domain::Once)
        }],
        ..Component::new(doc, mr_core::node_maker(move |_| Box::new(Node { covered, last: BTreeMap::new() })))
    }
}
