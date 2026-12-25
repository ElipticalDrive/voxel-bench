//! A generator's pinhole camera, posed anew each frame: what the generators of cameras share,
//! each stating the pose of a frame.
use std::sync::Arc;

use super::{PINHOLE_WGSL, Pinhole};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Port, Read, Write};

/// The camera of a frame, by its number (0 the first).
pub(crate) type Poses = Box<dyn Fn(u32) -> Pinhole + Send>;

pub struct Node {
    poses: Poses,
    frame: u32,
    camera: Arc<Pinhole>,
}

/// Its camera, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn camera(node: &Node) -> Arc<Pinhole> {
    node.camera.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.camera = Arc::new((self.poses)(self.frame));
            self.frame += 1;
        } else {
            super::give(io, 0, camera(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.frame as u64
    }
    /// The camera, then the frame (which the code does not read).
    fn words(&self) -> Vec<Vec<u32>> {
        let mut words = self.camera.words();
        words.push(self.frame);
        vec![words]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let mut words = words.into_iter().next().expect("the camera's binding");
        self.frame = words.pop().expect("the frame");
        self.camera = Arc::new(Pinhole::of_words(&words));
    }
}

/// The generator giving on `output` the camera `poses` makes of its knobs, a new one each frame.
pub(crate) fn component(doc: &'static str, output: Port, knobs: Vec<KnobDecl>, poses: fn(&Knobs) -> Poses) -> Component {
    Component {
        outputs: vec![output],
        knobs,
        functions: vec![
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("move", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("camera", Domain::Open)
            },
        ],
        code: vec![("wgsl", PINHOLE_WGSL), ("scalar", concat!(module_path!(), "::{camera}"))],
        meta: &[("is", "generator")],
        ..Component::new(
            doc,
            mr_core::node_maker(move |k| {
                let poses = poses(k);
                let camera = Arc::new(poses(0));
                Box::new(Node { poses, frame: 0, camera })
            }),
        )
    }
}
