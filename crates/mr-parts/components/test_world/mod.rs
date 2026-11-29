//! A small fixed world for tests and first images: a floor, pillars, a ball, an overhang. A
//! source: it emits the whole world as changes on its first frame and nothing after.
use std::sync::Arc;

use crate::edges::world_changes::{self, Change};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    size: i32,
    sent: bool,
}

fn world(s: i32) -> Vec<Change> {
    let mut out = vec![];
    let mut set = |x, y, z, material| out.push(Change { cell: [x, y, z], material });
    for x in 0..s {
        for z in 0..s {
            set(x, 0, z, 1 + ((x / 4 + z / 4) % 2) as u16);
        }
    }
    for (px, pz) in [(s / 5, s / 5), (s - s / 5, s / 5), (s / 5, s - s / 5)] {
        for y in 1..s / 2 {
            set(px, y, pz, 3);
            set(px + 1, y, pz, 3);
        }
    }
    let (c, r) = ([s / 2, s / 4 + 1, s / 2], s / 5);
    for x in c[0] - r..=c[0] + r {
        for y in c[1] - r..=c[1] + r {
            for z in c[2] - r..=c[2] + r {
                let d = [x - c[0], y - c[1], z - c[2]];
                if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r * r {
                    set(x, y, z, 4);
                }
            }
        }
    }
    for x in s / 5..s - s / 5 {
        for z in s / 5..s / 5 + 2 {
            set(x, s / 2, z, 5);
        }
    }
    out
}

/// The same world in WGSL, emitted by one invocation in the order [`world`] gives. Binding 0:
/// whether it was sent.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.sent: array<u32, 1>;
fn $self.set(x: i32, y: i32, z: i32, material: u32) {
    $emit.changes(Change(x, y, z, material));
}
fn $self.changes() {
    if ($self.sent[0] != 0u) { return; }
    $self.sent[0] = 1u;
    let s = max(i32($knob.size), 10);
    for (var x = 0; x < s; x++) {
        for (var z = 0; z < s; z++) {
            $self.set(x, 0, z, u32(1 + (x / 4 + z / 4) % 2));
        }
    }
    var pillars = array<vec2<i32>, 3>(vec2(s / 5, s / 5), vec2(s - s / 5, s / 5), vec2(s / 5, s - s / 5));
    for (var p = 0; p < 3; p++) {
        let at = pillars[p];
        for (var y = 1; y < s / 2; y++) {
            $self.set(at.x, y, at.y, 3u);
            $self.set(at.x + 1, y, at.y, 3u);
        }
    }
    let c = vec3<i32>(s / 2, s / 4 + 1, s / 2);
    let r = s / 5;
    for (var x = c.x - r; x <= c.x + r; x++) {
        for (var y = c.y - r; y <= c.y + r; y++) {
            for (var z = c.z - r; z <= c.z + r; z++) {
                let d = vec3<i32>(x, y, z) - c;
                if (dot(d, d) <= r * r) { $self.set(x, y, z, 4u); }
            }
        }
    }
    for (var x = s / 5; x < s - s / 5; x++) {
        for (var z = s / 5; z < s / 5 + 2; z++) {
            $self.set(x, s / 2, z, 5u);
        }
    }
}
";

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes = if self.sent { vec![] } else { world(self.size) };
        self.sent = true;
        io.put::<world_changes::Value>(0, Arc::new(changes));
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.sent as u32]]
    }
}

pub fn component() -> Component {
    Component {
        doc: "A floor of size x size cells, three pillars, a ball and an overhang; materials 1-5.",
        inputs: vec![],
        outputs: vec![world_changes::port("changes")],
        knobs: vec![KnobDecl { name: "size", default: 32.0, doc: "edge of the floor, cells (at least 10)" }],
        functions: vec![FnDecl {
            name: "changes",
            domain: Domain::Once,
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |k: &Knobs| Box::new(Node { size: (k.get("size") as i32).max(10), sent: false }),
        code: vec![("wgsl", WGSL)],
    }
}
