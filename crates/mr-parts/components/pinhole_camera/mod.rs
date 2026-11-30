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
    /// Lens shift: the image moved up by this many half-heights.
    shift: f32,
}

impl Camera for Pinhole {
    fn ray(&self, px: [u32; 2], screen: Screen) -> Ray {
        let aspect = screen.w as f32 / screen.h as f32;
        let u = ((px[0] as f32 + 0.5) / screen.w as f32 * 2.0 - 1.0) * self.half * aspect;
        let v = (1.0 - (px[1] as f32 + 0.5) / screen.h as f32 * 2.0 + self.shift) * self.half;
        let dir = math::add(self.forward, math::add(math::scale(self.right, u), math::scale(self.up, v)));
        Ray { origin: self.eye, dir: math::normalize(dir) }
    }
    fn bounds(&self, points: &[Vec3], screen: Screen) -> [u32; 4] {
        let (w, h) = (screen.w as f32, screen.h as f32);
        let aspect = w / h;
        let [mut x0, mut y0, mut x1, mut y1] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &p in points {
            let d = math::sub(p, self.eye);
            let z = math::dot(d, self.forward);
            if z <= 0.0 {
                // Behind the eye: the projection does not bound it.
                return [0, 0, screen.w, screen.h];
            }
            // Inverse of `ray`: the pixel whose centre's ray passes through `p`.
            let x = (math::dot(d, self.right) / z / (self.half * aspect) + 1.0) / 2.0 * w - 0.5;
            let y = (1.0 + self.shift - math::dot(d, self.up) / z / self.half) / 2.0 * h - 0.5;
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        // A pixel of margin on each side for rounding.
        let clamp = |v: f32, hi: u32| v.clamp(0.0, hi as f32) as u32;
        [clamp(x0.floor() - 1.0, screen.w), clamp(y0.floor() - 1.0, screen.h), clamp(x1.ceil() + 2.0, screen.w), clamp(y1.ceil() + 2.0, screen.h)]
    }
}

/// The same, in WGSL; its one binding holds eye, forward, right, up, tan(fov / 2) and the shift.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.p: array<f32, 14>;
fn $self.camera.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray {
    let eye = vec3<f32>($self.p[0], $self.p[1], $self.p[2]);
    let forward = vec3<f32>($self.p[3], $self.p[4], $self.p[5]);
    let right = vec3<f32>($self.p[6], $self.p[7], $self.p[8]);
    let up = vec3<f32>($self.p[9], $self.p[10], $self.p[11]);
    let half = $self.p[12];
    let aspect = f32(screen.x) / f32(screen.y);
    let u = ((f32(px.x) + 0.5) / f32(screen.x) * 2.0 - 1.0) * half * aspect;
    let v = (1.0 - (f32(px.y) + 0.5) / f32(screen.y) * 2.0 + $self.p[13]) * half;
    let dir = forward + (right * u + up * v);
    return Ray(eye, dir * (1.0 / sqrt(dot(dir, dir))));
}
fn $self.camera.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32> {
    let eye = vec3<f32>($self.p[0], $self.p[1], $self.p[2]);
    let forward = vec3<f32>($self.p[3], $self.p[4], $self.p[5]);
    let right = vec3<f32>($self.p[6], $self.p[7], $self.p[8]);
    let up = vec3<f32>($self.p[9], $self.p[10], $self.p[11]);
    let half = $self.p[12];
    let size = vec2<f32>(screen);
    let aspect = size.x / size.y;
    var a = vec2<f32>(3.0e38);
    var b = vec2<f32>(-3.0e38);
    for (var k = 0u; k < 8u; k++) {
        let p = select(lo, hi, vec3<bool>((k & 1u) != 0u, (k & 2u) != 0u, (k & 4u) != 0u));
        let d = p - eye;
        let z = dot(d, forward);
        if (z <= 0.0) {
            // Behind the eye: the projection does not bound it.
            return vec4<u32>(0u, 0u, screen);
        }
        let x = (dot(d, right) / z / (half * aspect) + 1.0) / 2.0 * size.x - 0.5;
        let y = (1.0 + $self.p[13] - dot(d, up) / z / half) / 2.0 * size.y - 0.5;
        a = min(a, vec2<f32>(x, y));
        b = max(b, vec2<f32>(x, y));
    }
    // A pixel of margin on each side for rounding.
    let lo_px = clamp(floor(a) - 1.0, vec2<f32>(0.0), size);
    let hi_px = clamp(ceil(b) + 2.0, vec2<f32>(0.0), size);
    return vec4<u32>(vec2<u32>(lo_px), vec2<u32>(hi_px));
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
        vec![floats.iter().chain([&p.half, &p.shift]).map(|f| f.to_bits()).collect()]
    }
}

fn new(k: &Knobs) -> Box<dyn DynNode> {
    let v = |a: &str, b: &str, c: &str| [k.get(a) as f32, k.get(b) as f32, k.get(c) as f32];
    let eye = v("x", "y", "z");
    let forward = math::normalize(math::sub(v("tx", "ty", "tz"), eye));
    let right = math::normalize(math::cross(forward, [0.0, 1.0, 0.0]));
    let up = math::cross(right, forward);
    let half = (k.get("fov").to_radians() as f32 / 2.0).tan();
    let shift = k.get("shift") as f32;
    Box::new(Node(Arc::new(Pinhole { eye, forward, right, up, half, shift })))
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc };
    Component {
        doc: "A pinhole camera looking from (x, y, z) at (tx, ty, tz), its image shifted by `shift`; y is up.",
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
            knob("shift", 0.0, "lens shift: the image moved up by this many half-heights (looking up or down with the eye kept level)"),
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
        role: mr_core::Role::Technique,
    }
}
