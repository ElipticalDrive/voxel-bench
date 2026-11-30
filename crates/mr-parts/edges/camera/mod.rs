//! A camera: once per frame, gives the ray through any pixel of the frame.
use std::sync::Arc;

use mr_core::{Port, Ray, Region, Screen, Vec3, math};

pub trait Camera {
    /// The ray through the centre of pixel `px` (x right, y down from the top left).
    fn ray(&self, px: [u32; 2], screen: Screen) -> Ray;
    /// Optional, only for speed: pixels `[x0, y0, x1, y1)` holding every pixel whose ray can
    /// meet the convex hull of `points`. The default, the whole screen, is always right.
    fn bounds(&self, points: &[Vec3], screen: Screen) -> [u32; 4] {
        let _ = points;
        [0, 0, screen.w, screen.h]
    }
}

/// What a camera edge carries.
pub type Value = Arc<dyn Camera + Send + Sync>;

/// A port carrying a camera. In WGSL a camera provides
/// `fn $self.PORT.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray` and
/// `fn $self.PORT.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32>`: pixels
/// `[x0, y0, x1, y1)` holding every pixel whose ray can meet the box `lo..hi` (the whole
/// screen is always right).
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).code(
        "wgsl",
        "// A camera provides: fn $self.PORT.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray\n\
         // and fn $self.PORT.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32>\n",
    )
}

/// How far a ray of a screen column may stray from the column's vertical plane and still count
/// as in it, in units of its direction and of the world.
pub const IN_PLANE: f32 = 1e-4;

/// The vertical plane a screen column's rays (top to bottom) are taken to lie in: the ground
/// direction of its most horizontal ray (unit; `[1, 0]` when every ray is vertical) and the
/// first ray's origin.
pub fn column_plane(rays: &[Ray]) -> ([f64; 2], Vec3) {
    let flat = |r: &Ray| (r.dir[0] as f64).hypot(r.dir[2] as f64);
    let widest = rays.iter().max_by(|a, b| flat(a).total_cmp(&flat(b))).expect("a column has pixels");
    let len = flat(widest);
    let g = if len > 0.0 { [widest.dir[0] as f64 / len, widest.dir[2] as f64 / len] } else { [1.0, 0.0] };
    (g, rays[0].origin)
}

/// The first ray of a screen column's `rays` not in the column's vertical plane
/// ([`column_plane`], within [`IN_PLANE`]), if any.
pub fn off_plane(rays: &[Ray]) -> Option<usize> {
    let (g, o0) = column_plane(rays);
    let n = [-g[1], g[0]];
    let room = (IN_PLANE * (1.0 + o0.iter().map(|v| v.abs()).sum::<f32>())) as f64;
    rays.iter().position(|r| {
        let side = r.dir[0] as f64 * n[0] + r.dir[2] as f64 * n[1];
        let off = (r.origin[0] - o0[0]) as f64 * n[0] + (r.origin[2] - o0[2]) as f64 * n[1];
        side.abs() > IN_PLANE as f64 || off.abs() > room
    })
}

/// The rays of screen column `c`, top to bottom.
pub fn column(cam: &dyn Camera, c: u32, screen: Screen) -> Vec<Ray> {
    (0..screen.h).map(|y| cam.ray([c, y], screen)).collect()
}

/// Level cameras: every screen column's rays lie in one vertical plane ([`off_plane`]), as a
/// camera at eye level, looking up or down by lens shift only, gives.
pub const LEVEL: Region = Region { name: "level", ty: std::any::TypeId::of::<Value>, contains: level };

fn level(v: &mr_core::Value, screen: Screen) -> bool {
    let cam = v.downcast_ref::<Value>().expect("a camera");
    (0..screen.w).all(|c| off_plane(&column(&**cam, c, screen)).is_none())
}

/// The kinds of breach of a camera's contract.
pub struct Breaches;

impl crate::edges::contract::Kinds for Breaches {
    const NAMES: &'static [&'static str] = &["origin not finite", "direction not finite or zero", "another ray when asked again"];
}

/// The contract's test at pixel `px`: 0 kept; 1 its ray's origin is not finite; 2 its
/// direction is not finite or zero; 3 asked again, the camera gives another ray (a frame's
/// camera answers each pixel one way).
pub fn breach(cam: &dyn Camera, px: [u32; 2], screen: Screen) -> u32 {
    let r = cam.ray(px, screen);
    let again = cam.ray(px, screen);
    if !r.origin.iter().all(|v| v.is_finite()) {
        1
    } else if !r.dir.iter().all(|v| v.is_finite()) || r.dir == [0.0; 3] {
        2
    } else if [r.origin, r.dir].concat().iter().zip([again.origin, again.dir].concat()).any(|(a, b)| a.to_bits() != b.to_bits()) {
        3
    } else {
        0
    }
}

/// The same test in WGSL, for a component whose camera input is named `camera`:
/// `fn $self.breach(px: vec2<u32>, screen: vec2<u32>) -> u32`.
pub const BREACH_WGSL: &str = "
fn $self.finite(v: vec3<f32>) -> bool {
    let e = bitcast<vec3<u32>>(v) & vec3<u32>(0x7f800000u);
    return all(e != vec3<u32>(0x7f800000u));
}
fn $self.breach(px: vec2<u32>, screen: vec2<u32>) -> u32 {
    let r = $camera.ray(px, screen);
    let again = $camera.ray(px, screen);
    if (!$self.finite(r.origin)) { return 1u; }
    if (!$self.finite(r.dir) || all(r.dir == vec3<f32>(0.0))) { return 2u; }
    if (any(bitcast<vec3<u32>>(r.origin) != bitcast<vec3<u32>>(again.origin)) || any(bitcast<vec3<u32>>(r.dir) != bitcast<vec3<u32>>(again.dir))) { return 3u; }
    return 0u;
}
";

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}

/// The pinhole camera, shared by the components giving one.
pub struct Pinhole {
    pub eye: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    /// tan(fov / 2).
    pub half: f32,
    /// Lens shift: the image moved up by this many half-heights.
    pub shift: f32,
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

/// A pinhole camera in WGSL (the code of a component giving a [`Pinhole`] as its words, see
/// [`Pinhole::words`]); its one binding holds eye, forward, right, up, tan(fov / 2) and the shift.
pub const PINHOLE_WGSL: &str = "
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

impl Pinhole {
    /// Looking from `eye` at `target` (y up), the vertical field of view `fov` in degrees,
    /// the image moved up by `shift` half-heights.
    pub fn looking(eye: Vec3, target: Vec3, fov: f32, shift: f32) -> Pinhole {
        let forward = math::normalize(math::sub(target, eye));
        let right = math::normalize(math::cross(forward, [0.0, 1.0, 0.0]));
        let up = math::cross(right, forward);
        Pinhole { eye, forward, right, up, half: (fov.to_radians() / 2.0).tan(), shift }
    }
    /// What [`PINHOLE_WGSL`]'s binding holds.
    pub fn words(&self) -> Vec<u32> {
        let floats = [self.eye, self.forward, self.right, self.up].concat();
        floats.iter().chain([&self.half, &self.shift]).map(|f| f.to_bits()).collect()
    }
}

/// For known answers: a camera of given rays, one per pixel, row by row.
pub struct Rays(pub Vec<Ray>);

impl Camera for Rays {
    fn ray(&self, px: [u32; 2], screen: Screen) -> Ray {
        self.0[(px[1] * screen.w + px[0]) as usize]
    }
}
