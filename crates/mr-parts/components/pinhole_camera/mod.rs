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

/// Its camera, for scalar code built together: the pinhole itself, its calls compiled into its
/// callers'.
#[inline]
pub fn camera(node: &Node) -> &Pinhole {
    &node.camera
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
            io.put::<camera::Value>(0, crate::indirect::shared(self.camera.clone()));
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

/// `aim` in WGSL: the camera data made a camera as [`Pinhole::looking`] does, step by step the same.
const AIM_WGSL: &str = "
fn $self.unit(v: vec3<f32>) -> vec3<f32> {
    return v * (1.0 / sqrt(v.x * v.x + v.y * v.y + v.z * v.z));
}
fn $self.aim() {
    let pose = $any.view(0u);
    let eye = vec3<f32>(pose.x, pose.y, pose.z);
    let forward = $self.unit(vec3<f32>(pose.tx, pose.ty, pose.tz) - eye);
    let right = $self.unit(vec3<f32>(forward.y * 0.0 - forward.z * 1.0, forward.z * 0.0 - forward.x * 0.0, forward.x * 1.0 - forward.y * 0.0));
    let up = vec3<f32>(right.y * forward.z - right.z * forward.y, right.z * forward.x - right.x * forward.z, right.x * forward.y - right.y * forward.x);
    $self.p[0] = eye.x; $self.p[1] = eye.y; $self.p[2] = eye.z;
    $self.p[3] = forward.x; $self.p[4] = forward.y; $self.p[5] = forward.z;
    $self.p[6] = right.x; $self.p[7] = right.y; $self.p[8] = right.z;
    $self.p[9] = up.x; $self.p[10] = up.y; $self.p[11] = up.z;
    $self.p[12] = tan(radians(pose.fov) / 2.0); $self.p[13] = pose.shift;
}
";

static CODE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!("{PINHOLE_WGSL}{AIM_WGSL}"));

pub fn component() -> Component {
    Component {
        doc: "A pinhole camera as the camera data gives it (pose, field of view, lens shift); y is up.",
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        knobs: vec![],
        functions: vec![
            FnDecl {
                name: "aim",
                domain: Domain::Once,
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar", "wgsl"],
            },
            FnDecl {
                name: "camera",
                domain: Domain::Open,
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar", "wgsl"],
            },
        ],
        new,
        code: vec![("wgsl", CODE.as_str()), ("scalar", concat!(module_path!(), "::{camera}"))],
        meta: &[("is", "technique")],
        known: mr_core::known::none,
        cases: Default::default(),
    }
}
