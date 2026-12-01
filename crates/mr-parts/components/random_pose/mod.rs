//! A generator of poses for the checks of components: each frame an eye at a random place
//! within `distance` cells of the origin, looking at a random point within 4 cells of it, never
//! straight up or down. `seed` chooses all of it.
use crate::edges::pose::{self, Pose};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Write};

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

struct Node {
    seed: u32,
    distance: f32,
    frame: u32,
}

impl Node {
    fn pose(&self) -> Pose {
        let s = hash(hash(self.seed) ^ self.frame.wrapping_mul(0x9e37_79b9));
        let r = |i: u32| (hash(s ^ i) >> 8) as f32 / (1u32 << 24) as f32;
        let (z, phi) = (2.0 * r(0) - 1.0, std::f32::consts::TAU * r(1));
        let ring = (1.0 - z * z).max(0.0).sqrt();
        let far = self.distance * (0.2 + 0.8 * r(2));
        let eye = [ring * phi.cos() * far, z * far, ring * phi.sin() * far];
        let mut target = [3, 4, 5].map(|i| 8.0 * r(i) - 4.0);
        // Never straight up or down: the target at least a cell away across the ground.
        if (target[0] - eye[0]).hypot(target[2] - eye[2]) < 1.0 {
            target[0] = eye[0] + 1.0;
        }
        Pose { eye, target }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<Pose>(0, self.pose());
        self.frame += 1;
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Random poses around the origin, a new one each frame.",
        inputs: vec![],
        outputs: vec![pose::port("pose")],
        knobs: vec![knob("seed", 1.0, "which poses"), knob("distance", 30.0, "eyes within this many cells of the origin")],
        functions: vec![FnDecl {
            name: "pose",
            domain: Domain::Once,
            reads: vec![],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node { seed: k.get("seed") as u32, distance: k.get("distance") as f32, frame: 0 }),
        code: vec![],
        role: mr_core::Role::Generator,
        known: mr_core::known::none,
    }
}
