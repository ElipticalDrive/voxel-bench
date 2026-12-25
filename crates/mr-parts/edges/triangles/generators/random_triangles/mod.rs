//! A generator of meshes for the checks of components: each frame `count` random triangles with
//! corners in the box `range` cells each side of the origin, drawn as [`crate::random`] says
//! (every bit random), a special one of them with its corners on a grid of 1/64 of a cell (so some
//! lie in a cell face's plane and some meet the rays of probes on that grid exactly on an edge),
//! random materials (now and then the largest, 65535). One
//! triangle in eight is flat in an axis plane, one in sixteen degenerate (two corners the
//! same). With `touch` 1 they are made to touch instead ([`triangles::TOUCHING`]): squares of 1 to
//! 4 cells a side on the cell grid, each two triangles, a second square folded up at an edge of
//! the first, one in four lying on the first instead; with `touch` 2 the squares are of 1, 2 or 4
//! cells a side and start within 2 cells of the origin ([`triangles::CROWDED`]). `seed` chooses all of it; each frame's mesh
//! is new.

use crate::edges::triangles::{self, Cornered, Triangle};
use crate::random::{self, hash};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    /// The parts its triangles hold.
    held: u32,
    seed: u32,
    count: u32,
    range: u32,
    touch: u32,
    frame: u32,
}

/// A random material, now and then the largest.
fn material(m: u32) -> u16 {
    if m.is_multiple_of(16) { u16::MAX } else { 1 + (m >> 4) as u16 % 7 }
}

impl Node {
    /// The `i`-th random number of this frame.
    fn random(&self, i: u32) -> u32 {
        hash(random::of_frame(self.seed, self.frame) ^ i)
    }

    fn triangle(&self, k: u32) -> Triangle {
        let r = |j: u32| self.random(16 * k + j);
        let (range, grid) = (self.range.max(1) as f32, random::special(r(11)));
        let on = |x: f32| if grid { (x * 64.0).floor() / 64.0 } else { x };
        let point = |j: u32| [0, 1, 2].map(|a| on(random::uniform(r(j + a), -range, range)));
        let mut corners = [point(0), point(3), point(6)];
        let pick = r(9);
        if pick.is_multiple_of(8) {
            let a = (pick / 8 % 3) as usize;
            let v = corners[0][a];
            corners.iter_mut().for_each(|c| c[a] = v);
        } else if pick % 16 == 1 {
            corners[2] = corners[1];
        }
        Triangle { corners, material: material(r(10)), parts: crate::edges::triangles::none() }
    }

    /// Triangle `k` of a touching mesh: the one or the other half of one of the two squares of a
    /// group of four triangles.
    fn touching(&self, k: u32) -> Triangle {
        let r = |j: u32| self.random(16 * (k / 4) + j);
        let crowded = self.touch == 2;
        let side = if crowded { 1 << (r(3) % 3) } else { 1 + r(3) % 4 } as f32;
        let range = if crowded { 2 } else { self.range.max(1) };
        let at = [0, 1, 2].map(|a| (r(a) % (2 * range)) as f32 - range as f32);
        let a = (r(4) % 3) as usize;
        let along = |axes: [usize; 2], by: [f32; 2]| {
            let mut p = at;
            p[axes[0]] += by[0] * side;
            p[axes[1]] += by[1] * side;
            p
        };
        // The second square shares the edge from `at` along the first axis.
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        let axes = if k % 4 < 2 || r(5).is_multiple_of(4) { [b, c] } else { [b, a] };
        let half = if k.is_multiple_of(2) { [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] } else { [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]] };
        Triangle { corners: half.map(|by| along(axes, by)), material: material(self.random(16 * k + 10)), parts: crate::edges::triangles::none() }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris = (0..self.count).map(|k| if self.touch != 0 { self.touching(k) } else { self.triangle(k) }).collect();
        // With the coordinates, one of four pictures or none, each corner somewhere in it or up to
        // a picture's size past it, on quarters of it.
        let at = |k: usize, c: u32| {
            let r = self.random(16 * k as u32 + 11 + c);
            [r, r >> 8].map(|r| (r % 13) as f32 / 4.0 - 1.0)
        };
        let picture = |k: usize| self.random(16 * k as u32 + 14) % 5;
        triangles::give(io, 0, self.held, tris, |k, _| Some(Cornered { picture: picture(k), at: [0, 1, 2].map(|c| at(k, c)) }));
        self.frame += 1;
    }
}

pub type Is<'s> = crate::nodes::triangles_source::TrianglesSource<'s>;

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default: Some(default), doc, ..Default::default() };
    let whole = |name, default, doc| KnobDecl { step: 1.0, ..knob(name, default, doc) };
    Component {
        outputs: vec![triangles::port("triangles").gives(triangles::COORDINATES).within(triangles::TOUCHING, &[("touch", 1.0)]).within(triangles::CROWDED, &[("touch", 2.0)])],
        knobs: vec![
            whole("seed", 1.0, "which sample"),
            whole("count", 24.0, "triangles a frame"),
            whole("range", 8.0, "the box of corners, cells each side of the origin"),
            whole("touch", 0.0, "1: triangles on the cell grid that touch (share edges, fold, lie on each other); 2: the same, near the origin, so that meshes lie on each other"),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("triangles", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Random meshes, for the checks of components.",
            mr_core::node_maker(|k: &Knobs| Box::new(Node { seed: k.get("seed") as u32, count: k.get("count") as u32, range: (k.get("range") as u32).max(1), touch: k.get("touch") as u32, frame: 0, held: triangles::held_out(k, 0) })),
        )
    }
}
