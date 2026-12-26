//! A pinhole camera as the camera data gives it: an eye looking at a target, with the vertical field
//! of view and the lens shift the camera data holds.
use std::sync::Arc;

use crate::edges::{
    camera::{self, PINHOLE_WGSL, Pinhole},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

pub struct Node {
    camera: Arc<Pinhole>,
    version: u64,
}

/// Its camera, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn camera(node: &Node) -> Arc<Pinhole> {
    node.camera.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let p = io.input::<View>(0);
            let aimed = Pinhole::looking(p.eye, p.target, p.fov, p.shift);
            if aimed.words() != self.camera.words() {
                self.camera = Arc::new(aimed);
                self.version += 1;
            }
        } else {
            camera::give(io, 0, camera(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.camera.words()]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let words = words.into_iter().next().expect("the camera's binding");
        self.camera = Arc::new(Pinhole::of_words(&words));
        self.version += 1;
    }
}

fn new(_: &mr_core::Knobs) -> Box<dyn DynNode> {
    let p = View::EMPTY;
    Box::new(Node { camera: Arc::new(Pinhole::looking(p.eye, p.target, p.fov, p.shift)), version: 0 })
}

/// `aim` in WGSL: the camera data made a camera as [`Pinhole::looking`] does, its axes as
/// `camera::aim_wgsl` finds them.
const AIM_WGSL: &str = camera::aim_wgsl!("    $self.p[12] = tan(radians(pose.fov) / 2.0); $self.p[13] = pose.shift;\n");

static CODE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!("{PINHOLE_WGSL}{AIM_WGSL}"));

pub type Is<'s> = crate::nodes::view_camera::ViewCamera<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::State],
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("aim", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("camera", Domain::Open)
            },
        ],
        code: vec![("wgsl", CODE.as_str()), ("scalar", concat!(module_path!(), "::{camera}"))],
        meta: &[("is", "technique"), ("projection", "pinhole")],
        loss: mr_core::Loss::Rounding(&[("cpu", 3), ("gpu", 7)]),
        ..Component::new(
            "A pinhole camera as the camera data gives it (pose, field of view, lens shift); y is up.",
            mr_core::node_maker(new),
        )
    }
}
