//! A small world for tests and first images: a floor, pillars, a ball, an overhang. A source:
//! it emits the whole world as changes on its first frame; after that, `edits` cells a frame
//! (none by default), a run of cells along x or z set to materials 0-5 (dug or built), the
//! same run for the same frame on every API.
use std::sync::Arc;

use crate::edges::world_changes::{self, Change};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    size: i32,
    edits: u32,
    /// Frames emitted so far.
    frame: u32,
}

/// An integer hash, the same in WGSL ([`WGSL`]'s `hash`).
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// Frame `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd frames) or z,
/// wrapping within the floor, so no cell appears twice; heights 0 (the floor) to `s` - 2.
fn edits(s: i32, n: u32, f: u32) -> Vec<Change> {
    let s = s as u32;
    let (y, a, b) = (hash(4 * f) % (s - 1), hash(4 * f + 1) % s, hash(4 * f + 2) % s);
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            Change { cell: [x as i32, y as i32, z as i32], material: (hash(65536 * f + i + 3) % 6) as u16 }
        })
        .collect()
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

/// The same world and edits in WGSL, emitted by one invocation in the order [`world`] and
/// [`edits`] give. Binding 0: frames emitted so far.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.frame: array<u32, 1>;
fn $self.set(x: i32, y: i32, z: i32, material: u32) {
    $emit.changes(Change(x, y, z, material));
}
fn $self.hash(v: u32) -> u32 {
    var x = v;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn $self.changes() {
    let f = $self.frame[0];
    $self.frame[0] = f + 1u;
    let s = max(i32($knob.size), 10);
    if (f != 0u) {
        let su = u32(s);
        let y = $self.hash(4u * f) % (su - 1u);
        let a = $self.hash(4u * f + 1u) % su;
        let b = $self.hash(4u * f + 2u) % su;
        let n = min(u32(max($knob.edits, 0.0)), su);
        for (var i = 0u; i < n; i++) {
            let along = (b + i) % su;
            var x = along;
            var z = a;
            if (f % 2u == 0u) { x = a; z = along; }
            $self.set(i32(x), i32(y), i32(z), $self.hash(65536u * f + i + 3u) % 6u);
        }
        return;
    }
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
        let changes = match self.frame {
            0 => world(self.size),
            f => edits(self.size, self.edits, f),
        };
        self.frame += 1;
        io.put::<world_changes::Value>(0, Arc::new(changes));
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.frame]]
    }
}

pub fn component() -> Component {
    Component {
        doc: "A floor of size x size cells, three pillars, a ball and an overhang; materials 1-5.",
        inputs: vec![],
        outputs: vec![world_changes::port("changes")],
        knobs: vec![
            KnobDecl { name: "size", default: 32.0, doc: "edge of the floor, cells (at least 10)", modes: &[] },
            KnobDecl { name: "edits", default: 0.0, doc: "cells changed each frame after the first (at most size)", modes: &[] },
        ],
        functions: vec![FnDecl {
            name: "changes",
            domain: Domain::Once,
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |k: &Knobs| Box::new(Node { size: (k.get("size") as i32).max(10), edits: k.get("edits").max(0.0) as u32, frame: 0 }),
        code: vec![("wgsl", WGSL)],
        role: mr_core::Role::Technique,
        known: mr_core::known::none,
    }
}
