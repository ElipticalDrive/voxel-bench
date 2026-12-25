//! A generator of instances for the checks of components: each frame `count` of them. The first
//! is the identity; the second equals the first (so copies lie on each other); the third mirrors
//! (row 0 negated), shifted by whole cells; the rest each turn at random, scale by a factor in
//! [1/4, 4] along each axis before turning and shift within `range` cells each side of the
//! origin, one in eight of them with a column zero (a copy of no extent along an axis). With
//! `whole` 1 the rest each place cells on cells instead ([`instances::WHOLE`]). `seed`
//! chooses all of it; each frame's list is new.

use std::sync::Arc;

use crate::edges::instances::{self, Instance};
use crate::random::{self, hash};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Write};

struct Node {
    seed: u32,
    count: u32,
    range: u32,
    whole: bool,
    frame: u32,
}

impl Node {
    /// The `i`-th random number of this frame.
    fn random(&self, i: u32) -> u32 {
        hash(random::of_frame(self.seed, self.frame) ^ i)
    }

    fn instance(&self, k: u32) -> Instance {
        let r = |j: u32| self.random(16 * k + j);
        let range = self.range as f32;
        let cells = |j: u32| (r(j) % (2 * self.range + 1)) as f32 - range;
        match k {
            0 | 1 => Instance::IDENTITY,
            2 => {
                let mut i = Instance::IDENTITY;
                i.m[0][0] = -1.0;
                for (a, row) in i.m.iter_mut().enumerate() {
                    row[3] = cells(a as u32);
                }
                i
            }
            // One of the six orders of the axes, each turned round or not.
            _ if self.whole => {
                let (pick, turned) = (r(3) as usize, r(4));
                let first = pick % 3;
                let second = (first + 1 + pick / 3 % 2) % 3;
                let to = [first, second, 3 - first - second];
                let sign = |a: usize| if turned >> a & 1 == 1 { -1.0 } else { 1.0 };
                Instance { m: std::array::from_fn(|a| std::array::from_fn(|c| if c == 3 { cells(a as u32) } else if c == to[a] { sign(a) } else { 0.0 })) }
            }
            _ => {
                // The rotation of a quaternion drawn in a box, normalised.
                let q: [f32; 4] = std::array::from_fn(|j| random::uniform(r(j as u32), -1.0, 1.0));
                let n = q.iter().map(|v| v * v).sum::<f32>();
                let [w, x, y, z] = if n > 0.0 { q.map(|v| v / n.sqrt()) } else { [1.0, 0.0, 0.0, 0.0] };
                let turn = [
                    [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
                    [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
                    [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
                ];
                let mut scale: [f32; 3] = std::array::from_fn(|a| random::uniform(r(4 + a as u32), -2.0, 2.0).exp2());
                if r(7).is_multiple_of(8) {
                    scale[(r(8) % 3) as usize] = 0.0;
                }
                Instance {
                    m: std::array::from_fn(|a| {
                        std::array::from_fn(|c| if c < 3 { turn[a][c] * scale[c] } else { random::uniform(r(9 + a as u32), -range, range) })
                    }),
                }
            }
        }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let list: Vec<Instance> = (0..self.count).map(|k| self.instance(k)).collect();
        io.put::<instances::Value>(0, Arc::new(list));
        self.frame += 1;
    }
}

pub type Is<'s> = crate::nodes::instances_source::InstancesSource<'s>;

pub fn component() -> Component {
    let whole = |name, default, doc| KnobDecl { name, default: Some(default), doc, step: 1.0, ..Default::default() };
    Component {
        outputs: vec![instances::port("instances").within(instances::WHOLE, &[("whole", 1.0)])],
        knobs: vec![
            whole("seed", 1.0, "which sample"),
            whole("count", 4.0, "instances a frame"),
            whole("range", 8.0, "the box of shifts, cells each side of the origin"),
            whole("whole", 0.0, "1: each places cells on cells, the axes in any order and turned round or not"),
        ],
        functions: vec![FnDecl {
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            reads: vec![mr_core::Read::State],
            apis: vec!["scalar"],
            ..FnDecl::new("instances", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Random placements of copies of a mesh, for the checks of components.",
            mr_core::node_maker(|k: &Knobs| Box::new(Node { seed: k.get("seed") as u32, count: k.get("count") as u32, range: k.get("range") as u32, whole: k.get("whole") == 1.0, frame: 0 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whole ones lie in their region, turned ones among them; the others do not.
    #[test]
    fn whole_ones_place_cells_on_cells() {
        let made = |whole| (0..8).map(|frame| (0..6).map(|k| Node { seed: 1, count: 6, range: 8, whole, frame }.instance(k)).collect()).map(|l| Arc::new(l) as instances::Value).collect::<Vec<_>>();
        let inside = |l: &instances::Value| instances::WHOLE.contains(&(Box::new(l.clone()) as mr_core::Value));
        assert!(made(true).iter().all(inside) && !made(false).iter().any(inside));
        assert!(made(true).iter().flat_map(|l| l.iter()).filter(|i| i.m[0][0] == 0.0).count() > 10);
    }

    /// The identity twice, then a mirror shifted by whole cells, in every frame.
    #[test]
    fn the_first_three_copies_are_the_identity_twice_and_a_mirror() {
        for frame in 0..8 {
            let node = Node { seed: 1, count: 4, range: 8, whole: false, frame };
            let [a, b, c] = [0, 1, 2].map(|k| node.instance(k));
            assert_eq!([a, b], [Instance::IDENTITY; 2]);
            for (r, (got, mut want)) in c.m.into_iter().zip(Instance::IDENTITY.m).enumerate() {
                let shift = got[3];
                assert!(shift == shift.trunc() && shift.abs() <= 8.0, "{shift}");
                if r == 0 {
                    want[0] = -1.0;
                }
                assert_eq!(got[..3], want[..3]);
            }
        }
    }
}
