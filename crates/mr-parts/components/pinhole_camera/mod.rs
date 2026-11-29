//! A pinhole camera at a position, looking at a target, with a vertical field of view. A source:
//! its pose enters the system through its knobs.
use std::sync::Arc;

use crate::edges::camera::{self, Camera};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Ray, Screen, Vec3, Write, math};

struct Pinhole {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    /// tan(fov / 2).
    half: f32,
}

impl Camera for Pinhole {
    fn ray(&self, px: [u32; 2], screen: Screen) -> Ray {
        let aspect = screen.w as f32 / screen.h as f32;
        let u = ((px[0] as f32 + 0.5) / screen.w as f32 * 2.0 - 1.0) * self.half * aspect;
        let v = (1.0 - (px[1] as f32 + 0.5) / screen.h as f32 * 2.0) * self.half;
        let dir = math::add(self.forward, math::add(math::scale(self.right, u), math::scale(self.up, v)));
        Ray { origin: self.eye, dir: math::normalize(dir) }
    }
}

/// The same, in WGSL; its one binding holds eye, forward, right, up and tan(fov / 2).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.p: array<f32, 13>;
fn $self.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray {
    let eye = vec3<f32>($self.p[0], $self.p[1], $self.p[2]);
    let forward = vec3<f32>($self.p[3], $self.p[4], $self.p[5]);
    let right = vec3<f32>($self.p[6], $self.p[7], $self.p[8]);
    let up = vec3<f32>($self.p[9], $self.p[10], $self.p[11]);
    let half = $self.p[12];
    let aspect = f32(screen.x) / f32(screen.y);
    let u = ((f32(px.x) + 0.5) / f32(screen.x) * 2.0 - 1.0) * half * aspect;
    let v = (1.0 - (f32(px.y) + 0.5) / f32(screen.y) * 2.0) * half;
    let dir = forward + (right * u + up * v);
    return Ray(eye, dir * (1.0 / sqrt(dot(dir, dir))));
}
";

struct Node(Arc<Pinhole>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<camera::Value>(0, self.0.clone());
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let p = &self.0;
        let floats = [p.eye, p.forward, p.right, p.up].concat();
        vec![floats.iter().chain([&p.half]).map(|f| f.to_bits()).collect()]
    }
}

fn new(k: &Knobs) -> Box<dyn DynNode> {
    let v = |a: &str, b: &str, c: &str| [k.get(a) as f32, k.get(b) as f32, k.get(c) as f32];
    let eye = v("x", "y", "z");
    let forward = math::normalize(math::sub(v("tx", "ty", "tz"), eye));
    let right = math::normalize(math::cross(forward, [0.0, 1.0, 0.0]));
    let up = math::cross(right, forward);
    let half = (k.get("fov").to_radians() as f32 / 2.0).tan();
    Box::new(Node(Arc::new(Pinhole { eye, forward, right, up, half })))
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc };
    Component {
        doc: "A pinhole camera looking from (x, y, z) at (tx, ty, tz); y is up.",
        inputs: vec![],
        outputs: vec![camera::port("camera")],
        knobs: vec![
            knob("x", -10.0, "eye x"),
            knob("y", 20.0, "eye y"),
            knob("z", -10.0, "eye z"),
            knob("tx", 16.0, "target x"),
            knob("ty", 4.0, "target y"),
            knob("tz", 16.0, "target z"),
            knob("fov", 60.0, "vertical field of view, degrees"),
        ],
        functions: vec![FnDecl {
            name: "camera",
            domain: Domain::Open,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new,
        code: vec![("wgsl", WGSL)],
    }
}
