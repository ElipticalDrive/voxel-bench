//! A generator of camera data for the checks of components: an output of `w` by `h`, and each
//! frame an eye at a random place within `distance` cells of the origin, looking at a random
//! point within 4 cells of it, never straight up or down, through a camera of a field of view
//! between 30 and 90 degrees and a lens shift between -1 and 1. `seed` chooses them.
use crate::edges::camera_data::{self, View};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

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
    /// The output's size, the same every frame.
    size: [u32; 2],
    frame: u32,
}

impl Node {
    fn view(&self) -> View {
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
        View { eye, target, w: self.size[0], h: self.size[1], fov: 30.0 + 60.0 * r(6), shift: 2.0 * r(7) - 1.0 }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<View>(0, self.view());
        self.frame += 1;
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Camera data of random poses around the origin and random lenses, a new one each frame.",
        inputs: vec![],
        outputs: vec![camera_data::port("view").within(camera_data::ODD, &[("w", 33.0), ("h", 33.0)])],
        knobs: vec![
            knob("seed", 1.0, "which poses and lenses"),
            knob("distance", 30.0, "eyes within this many cells of the origin"),
            knob("w", 32.0, "the output's width"),
            knob("h", 32.0, "the output's height"),
        ],
        functions: vec![FnDecl {
            name: "view",
            domain: Domain::Once,
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, distance: k.get("distance") as f32, size: [k.get("w") as u32, k.get("h") as u32], frame: 0 })),
        code: vec![],
        meta: &[("is", "generator")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
