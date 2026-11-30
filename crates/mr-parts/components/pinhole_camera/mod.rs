//! A pinhole camera at a position, looking at a target, with a vertical field of view. A source:
//! its pose enters the system through its knobs.
use std::sync::Arc;

use crate::edges::camera::{self, PINHOLE_WGSL, Pinhole};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Write};

struct Node(Arc<Pinhole>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<camera::Value>(0, self.0.clone());
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.0.words()]
    }
}

fn new(k: &Knobs) -> Box<dyn DynNode> {
    let v = |a: &str, b: &str, c: &str| [k.get(a) as f32, k.get(b) as f32, k.get(c) as f32];
    Box::new(Node(Arc::new(Pinhole::looking(v("x", "y", "z"), v("tx", "ty", "tz"), k.get("fov") as f32, k.get("shift") as f32))))
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "A pinhole camera looking from (x, y, z) at (tx, ty, tz), its image shifted by `shift`; y is up.",
        inputs: vec![],
        outputs: vec![camera::port("camera")],
        knobs: vec![
            knob("x", -10.0, "eye x"),
            knob("y", 20.0, "eye y"),
            knob("z", -10.0, "eye z"),
            knob("tx", 16.0, "target x"),
            knob("ty", 4.0, "target y"),
            knob("tz", 16.0, "target z"),
            knob("fov", 60.0, "vertical field of view, degrees"),
            knob("shift", 0.0, "lens shift: the image moved up by this many half-heights (looking up or down with the eye kept level)"),
        ],
        functions: vec![FnDecl {
            name: "camera",
            domain: Domain::Open,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new,
        code: vec![("wgsl", PINHOLE_WGSL)],
        role: mr_core::Role::Technique,
        known: mr_core::known::none,
    }
}
