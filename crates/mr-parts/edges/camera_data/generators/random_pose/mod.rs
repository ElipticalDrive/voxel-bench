//! A generator of camera data for the checks of components: an output of `w` by `h`, and each
//! frame an eye at a random place within `distance` cells of the origin, looking at a random
//! point within 4 cells of it, never straight up or down, through a camera of a field of view
//! between 30 and 90 degrees, a lens shift between -1 and 1 and a height between 8 and 64 cells,
//! and a random frame's number (given where a reader reads it). `seed` chooses them.
use crate::edges::camera_data::{self, View};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};
use crate::random::{self, hash};

struct Node {
    seed: u32,
    distance: f32,
    /// The output's size, the same every frame.
    size: [u32; 2],
    frame: u32,
}

impl Node {
    fn view(&self) -> View {
        let s = random::of_frame(self.seed, self.frame);
        let r = |i: u32| random::unit(hash(s ^ i));
        let [eye, mut target] = random::eye_and_target(s, self.distance);
        // Never straight up or down: the target at least a cell away across the ground.
        if (target[0] - eye[0]).hypot(target[2] - eye[2]) < 1.0 {
            target[0] = eye[0] + 1.0;
        }
        View { eye, target, w: self.size[0], h: self.size[1], fov: 30.0 + 60.0 * r(6), shift: 2.0 * r(7) - 1.0, height: 8.0 + 56.0 * r(9), frame: hash(s ^ 8) }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<View>(0, self.view());
        self.frame += 1;
    }
}

pub type Is<'s> = crate::nodes::view_source::ViewSource<'s>;

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default: Some(default), doc, ..Default::default() };
    let whole = |name, default, doc| KnobDecl { step: 1.0, ..knob(name, default, doc) };
    Component {
        outputs: vec![camera_data::port("view").gives(camera_data::FRAME).within(camera_data::ODD, &[("w", 33.0), ("h", 33.0)])],
        knobs: vec![
            whole("seed", 1.0, "which poses and lenses"),
            knob("distance", 30.0, "eyes within this many cells of the origin"),
            whole("w", 33.0, "the output's width"),
            whole("h", 31.0, "the output's height"),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("view", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Camera data of random poses around the origin and random lenses, a new one each frame.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, distance: k.get("distance") as f32, size: [k.get("w") as u32, k.get("h") as u32], frame: 0 })),
        )
    }
}
