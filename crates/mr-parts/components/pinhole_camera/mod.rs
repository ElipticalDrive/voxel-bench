//! A pinhole camera at the pose the camera data gives (an eye looking at a target), with a vertical field
//! of view and a lens shift.
use std::sync::Arc;

use crate::edges::{
    camera::{self, PINHOLE_WGSL, Pinhole},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    camera: Arc<Pinhole>,
    fov: f32,
    shift: f32,
    version: u64,
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let p = io.input::<View>(0);
            let aimed = Pinhole::looking(p.eye, p.target, self.fov, self.shift);
            if aimed.words() != self.camera.words() {
                self.camera = Arc::new(aimed);
                self.version += 1;
            }
        } else {
            io.put::<camera::Value>(0, self.camera.clone());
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

fn new(k: &Knobs) -> Box<dyn DynNode> {
    let (fov, shift) = (k.get("fov") as f32, k.get("shift") as f32);
    let p = View::EMPTY;
    Box::new(Node { camera: Arc::new(Pinhole::looking(p.eye, p.target, fov, shift)), fov, shift, version: 0 })
}

/// `aim` in WGSL: the camera data's pose made a camera as [`Pinhole::looking`] does, step by step the same;
/// tan(fov / 2) and the shift stay as the node's words give them.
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
}
";

static CODE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!("{PINHOLE_WGSL}{AIM_WGSL}"));

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "A pinhole camera at the pose the camera data gives, its image shifted by `shift`; y is up.",
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        knobs: vec![
            knob("fov", 60.0, "vertical field of view, degrees"),
            knob("shift", 0.0, "lens shift: the image moved up by this many half-heights (looking up or down with the eye kept level)"),
        ],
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
        code: vec![("wgsl", CODE.as_str())],
        standing: mr_core::Standing::Technique,
        known: mr_core::known::none,
    }
}
