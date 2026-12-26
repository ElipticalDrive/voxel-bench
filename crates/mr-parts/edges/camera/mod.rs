//! A camera: once per frame, gives the ray through any pixel of the frame, and its footprint
//! ([`Cone`]): how wide the ray is where it starts and how much wider it grows per unit of
//! distance, each camera stating its own two numbers. A reader of the footprint takes it from the
//! hit (the part `footprint` of hits, given by whoever casts the ray), never from the camera data.
pub mod exact;
pub mod moving;

use std::sync::Arc;

use crate::indirect::Indirect;

use mr_core::{ApiType, Category, Difference, Element, Field, Keeps, Number, Port, Ray, Region, Takes, Vec3, math};

pub use crate::cone::{Cast, Cone};
pub use crate::sides::EDGE;
use crate::through::Through;

pub trait Camera {
    /// The ray through the centre of pixel `px` (x right, y down from the top left) of a frame
    /// `screen` wide and high, with its footprint ([`Cone`]: the camera's own two numbers).
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast;
    /// Optional, only for speed: pixels `[x0, y0, x1, y1)` holding every pixel whose ray can
    /// meet the convex hull of `points`. The default, the whole screen, is always right.
    fn bounds(&self, points: &[Vec3], screen: [u32; 2]) -> [u32; 4] {
        let _ = points;
        [0, 0, screen[0], screen[1]]
    }
    /// Where on a frame `screen` wide and high the camera sees `p`: the frame position of the
    /// ray through `p`, pixel (i, j)'s centre at (i, j), so that `p` belongs to pixel
    /// (floor(x + 0.5), floor(y + 0.5)); a position outside the frame is given as it is. `None`
    /// where no ray of the camera passes through `p`.
    ///
    /// The default, right to the pixel for any camera and slow (it asks every pixel's ray),
    /// gives the centre of the pixel whose ray passes nearest `p` with `p` in front of it,
    /// `None` if no pixel's ray has `p` in front. A camera that can invert its rays states that.
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        let mut best: Option<(f64, [f32; 2])> = None;
        for j in 0..screen[1] {
            for i in 0..screen[0] {
                let ray = self.ray([i, j], screen).ray;
                let d = [0, 1, 2].map(|k| f64::from(p[k]) - f64::from(ray.origin[k]));
                let dir = ray.dir.map(f64::from);
                let along = exact::dot(d, dir);
                if along <= 0.0 {
                    continue;
                }
                let off = exact::cross(d, dir);
                let gap = exact::dot(off, off) / exact::dot(dir, dir);
                if best.is_none_or(|(least, _)| gap < least) {
                    best = Some((gap, [i as f32, j as f32]));
                }
            }
        }
        best.map(|(_, at)| at)
    }
    /// The ray [`Camera::ray`] gives rounded, without rounding, for references deciding what a ray
    /// meeting an edge exactly may see. The default says nothing (`None`): no ray of the camera
    /// is known to meet one.
    fn exact(&self, px: [u32; 2], screen: [u32; 2]) -> Option<Through> {
        let _ = (px, screen);
        None
    }
}

/// What a camera edge carries.
pub type Value = Arc<dyn Camera + Send + Sync>;

/// A reference to one calls it (code built together holds its providers' values so).
impl<T: Camera + ?Sized> Camera for &T {
    #[inline]
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        (**self).ray(px, screen)
    }
    #[inline]
    fn bounds(&self, points: &[Vec3], screen: [u32; 2]) -> [u32; 4] {
        (**self).bounds(points, screen)
    }
    #[inline]
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        (**self).pixel(p, screen)
    }
    fn exact(&self, px: [u32; 2], screen: [u32; 2]) -> Option<Through> {
        (**self).exact(px, screen)
    }
}

/// A shared one calls it.
impl<T: Camera + ?Sized> Camera for Arc<T> {
    #[inline]
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        (**self).ray(px, screen)
    }
    #[inline]
    fn bounds(&self, points: &[Vec3], screen: [u32; 2]) -> [u32; 4] {
        (**self).bounds(points, screen)
    }
    #[inline]
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        (**self).pixel(p, screen)
    }
    fn exact(&self, px: [u32; 2], screen: [u32; 2]) -> Option<Through> {
        (**self).exact(px, screen)
    }
}

/// Its dynamic form: each call counted.
impl<T: Camera> Camera for Indirect<T> {
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        self.tick();
        self.0.ray(px, screen)
    }
    fn bounds(&self, points: &[Vec3], screen: [u32; 2]) -> [u32; 4] {
        self.tick();
        self.0.bounds(points, screen)
    }
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        self.tick();
        self.0.pixel(p, screen)
    }
    fn exact(&self, px: [u32; 2], screen: [u32; 2]) -> Option<Through> {
        self.tick();
        self.0.exact(px, screen)
    }
}

/// Hands `value`, a provider's own camera (what its element function makes), over on output
/// `port` as its dynamic form.
#[inline]
pub fn give<T: Camera + Send + Sync + 'static>(io: &mut mr_core::Io, port: usize, value: T) {
    io.put::<Value>(port, crate::indirect::shared(value, io.open_calls()));
}

/// The camera carried, as its dynamic form (scalar code calling it at run time).
#[inline]
pub fn open(v: &Value) -> &(dyn Camera + Send + Sync) {
    &**v
}

/// A port carrying a camera. In WGSL a camera provides
/// `fn $self.PORT.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray`,
/// `fn $self.PORT.cone(screen: vec2<u32>) -> vec2<f32>` (its rays' footprint, [`Cone`]: width,
/// spread) and
/// `fn $self.PORT.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32>`: pixels
/// `[x0, y0, x1, y1)` holding every pixel whose ray can meet the box `lo..hi` (the whole
/// screen is always right).
///
/// It states no empty value: its contract gives a ray through every pixel, and no ray is the
/// ray of no camera, so a camera is never carried late or asynchronously.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new(
        "cameras",
        "Once a frame, the ray through any point of the frame.",
    )).code("scalar", concat!(module_path!(), "::{open}")).code(
        "wgsl",
        "// A camera provides: fn $self.PORT.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray\n\
         // fn $self.PORT.cone(screen: vec2<u32>) -> vec2<f32> (width, spread)\n\
         // and fn $self.PORT.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32>\n",
    ).generators(&["picked_camera", "random_camera"])
}

/// How far a ray of a screen column may stray from the column's vertical plane and still count
/// as in it, in units of its direction and of the world: the default of the knobs saying so.
pub const IN_PLANE: f32 = 1e-4;

/// The vertical plane a screen column's rays (top to bottom) are taken to lie in: the ground
/// direction of its most horizontal ray (unit; `[1, 0]` when every ray is vertical) and the
/// first ray's origin. `None` for a column of no pixels.
pub fn column_plane(rays: &[Cast]) -> Option<([f64; 2], Vec3)> {
    let flat = |r: &Ray| (r.dir[0] as f64).hypot(r.dir[2] as f64);
    let widest = rays.iter().max_by(|a, b| flat(a).total_cmp(&flat(b)))?;
    let len = flat(widest);
    let g = if len > 0.0 { [widest.dir[0] as f64 / len, widest.dir[2] as f64 / len] } else { [1.0, 0.0] };
    Some((g, rays[0].origin))
}

/// The first ray of a screen column's `rays` not in the column's vertical plane
/// ([`column_plane`], within `in_plane`), if any.
pub fn off_plane(rays: &[Cast], in_plane: f32) -> Option<usize> {
    let (g, o0) = column_plane(rays)?;
    let n = [-g[1], g[0]];
    let room = (in_plane * (1.0 + o0.iter().map(|v| v.abs()).sum::<f32>())) as f64;
    rays.iter().position(|r| {
        let side = r.dir[0] as f64 * n[0] + r.dir[2] as f64 * n[1];
        let off = (r.origin[0] - o0[0]) as f64 * n[0] + (r.origin[2] - o0[2]) as f64 * n[1];
        side.abs() > in_plane as f64 || off.abs() > room
    })
}

/// The rays of screen column `c`, top to bottom.
pub fn column<C: Camera + ?Sized>(cam: &C, c: u32, screen: [u32; 2]) -> Vec<Cast> {
    (0..screen[1]).map(|y| cam.ray([c, y], screen)).collect()
}

/// Level cameras: every screen column's rays lie in one vertical plane ([`off_plane`], within the
/// value of `knob` of the node stating it), as a camera at eye level, looking up or down by lens
/// shift only, gives.
pub const fn level(knob: &'static str) -> Region {
    Region { name: "level", ty: std::any::TypeId::of::<Value>, takes: Takes::Knob(knob), test: is_level }
}

/// Tested at two sizes of frame, square and wide.
fn is_level(v: &mr_core::Value, in_plane: f64) -> bool {
    let cam = v.downcast_ref::<Value>().expect("a camera");
    [[32, 32], [7, 3]].into_iter().all(|s: [u32; 2]| (0..s[0]).all(|c| off_plane(&column(&**cam, c, s), in_plane as f32).is_none()))
}

/// The answers to [`EDGE`] of a technique casting the camera's rays as they are given: in scalar
/// code they are rounded as the reference's; a GPU rounds them otherwise, so one meeting an edge
/// falls on either side of it.
pub(crate) const AS_ROUNDED: [Keeps; 2] = [Keeps { case: "edge", mode: "cast", apis: &["scalar"] }, Keeps { case: "edge", mode: "any", apis: &["wgsl"] }];

/// The same of a technique with scalar code alone.
pub(crate) const AS_CAST: Keeps = Keeps { case: "edge", mode: "cast", apis: &[] };

/// Cameras whose middle column of a frame of odd width runs exactly in the plane between two
/// layers of cells along x: its rays meet faces on edges they share.
pub(crate) const BETWEEN: Region = Region { name: "between", ty: std::any::TypeId::of::<Value>, takes: Takes::Nothing, test: between };

/// Tested at two sizes of frame, square and wide.
fn between(v: &mr_core::Value, _: f64) -> bool {
    let cam = v.downcast_ref::<Value>().expect("a camera");
    [[33, 33], [7, 3]].into_iter().all(|s: [u32; 2]| column(&**cam, s[0] / 2, s).iter().all(|r| r.origin[0] == r.origin[0].floor() && r.dir[0] == 0.0))
}

/// One ray a camera gave, stored (for probes comparing cameras): origin, then direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample(pub Ray);

impl Element for Sample {
    const CATEGORY: Category =
        Category::new("camera rays", "One ray a camera gave: its origin and direction.");
    const WORDS: usize = 6;
    const FIELDS: &'static [Field] = &[
        Field { name: "ox", word: 0, number: Number::F32 },
        Field { name: "oy", word: 1, number: Number::F32 },
        Field { name: "oz", word: 2, number: Number::F32 },
        Field { name: "dx", word: 3, number: Number::F32 },
        Field { name: "dy", word: 4, number: Number::F32 },
        Field { name: "dz", word: 5, number: Number::F32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType {
        api: "wgsl",
        name: "RaySample",
        decls: "struct RaySample { ox: f32, oy: f32, oz: f32, dx: f32, dy: f32, dz: f32 }\n",
    }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.0.origin.iter().chain(&self.0.dir).map(|f| f.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let f = |i: usize| f32::from_bits(w[i]);
        Sample(Ray { origin: [f(0), f(1), f(2)], dir: [f(3), f(4), f(5)] })
    }
    /// The origin in rounding steps of its largest coordinate (of either), its furthest
    /// coordinate: a coordinate near 0 is a sum of terms as large as the others (the eye and the
    /// offset across the view cancelling), rounded in their steps, so its own finer steps say
    /// nothing of the error. The direction, a unit vector, in steps of [`math::UNIT_STEP`].
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let far = |x: Vec3, y: Vec3| {
            let big = x.iter().chain(&y).fold(0.0f32, |m, v| m.max(v.abs()));
            let step = f64::from(f32::from_bits(big.to_bits() + 1)) - f64::from(big);
            let d = (0..3).map(|i| (f64::from(x[i]) - f64::from(y[i])).abs()).fold(0.0, f64::max);
            let finite = x.iter().chain(&y).all(|v| v.is_finite());
            if finite { ((d / step).ceil() as u64).max(1) } else { u64::MAX }
        };
        let mut out = vec![];
        let (x, y) = (a.0.origin, b.0.origin);
        if x.iter().zip(&y).any(|(p, q)| p.to_bits() != q.to_bits()) {
            out.push(Difference { kind: "origin", steps: Some(far(x, y)) });
        }
        let (x, y) = (a.0.dir, b.0.dir);
        if x.iter().zip(&y).any(|(p, q)| p.to_bits() != q.to_bits()) {
            out.push(Difference { kind: "direction", steps: Some(math::unit_steps(&x, &y).max(1)) });
        }
        out
    });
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
    /// Its footprint: no width at the eye, spreading by a pixel's height at unit distance in
    /// front of it (`2 tan(fov / 2)` over the frame's height in pixels).
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        Cast { ray: self.through(px, screen), cone: Cone { width: 0.0, spread: 2.0 * self.half / screen[1].max(1) as f32 } }
    }
    fn bounds(&self, points: &[Vec3], screen: [u32; 2]) -> [u32; 4] {
        let [mut x0, mut y0, mut x1, mut y1] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &p in points {
            let Some([x, y]) = self.pixel(p, screen) else {
                // Behind the eye: the projection does not bound it.
                return [0, 0, screen[0], screen[1]];
            };
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        // A pixel of margin on each side for rounding.
        let clamp = |v: f32, hi: u32| v.clamp(0.0, hi as f32) as u32;
        [clamp(x0.floor() - 1.0, screen[0]), clamp(y0.floor() - 1.0, screen[1]), clamp(x1.ceil() + 2.0, screen[0]), clamp(y1.ceil() + 2.0, screen[1])]
    }
    /// The inverse of `ray`; nothing at the eye or behind it.
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        let (w, h) = (screen[0] as f32, screen[1] as f32);
        let aspect = w / h;
        let d = math::sub(p, self.eye);
        let z = math::dot(d, self.forward);
        if z <= 0.0 {
            return None;
        }
        let x = (math::dot(d, self.right) / z / (self.half * aspect) + 1.0) / 2.0 * w - 0.5;
        let y = (1.0 + self.shift - math::dot(d, self.up) / z / self.half) / 2.0 * h - 0.5;
        Some([x, y])
    }
    /// The formula of [`Pinhole::through`] times the frame's height, neither divided nor made
    /// length 1.
    fn exact(&self, px: [u32; 2], screen: [u32; 2]) -> Option<Through> {
        let ([x, y], [w, h]) = (px.map(f64::from), screen.map(f64::from));
        let half = f64::from(self.half);
        let across = (self.right, half, x * 2.0 + 1.0 - w);
        let up = [h - 1.0 - y * 2.0, f64::from(self.shift) * h].map(|by| (self.up, half, by));
        Some(Through::along(self.eye, &[(self.forward, 1.0, h), across, up[0], up[1]]))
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
    // From the frame's middle, exact, and divided last: however a division rounds, the middle
    // stays 0.
    let u = (f32(px.x) * 2.0 + 1.0 - f32(screen.x)) / f32(screen.y) * half;
    let v = ((f32(screen.y) - 1.0 - f32(px.y) * 2.0) / f32(screen.y) + $self.p[13]) * half;
    let dir = forward + (right * u + up * v);
    return Ray(eye, dir * (1.0 / sqrt(dot(dir, dir))));
}
fn $self.camera.cone(screen: vec2<u32>) -> vec2<f32> {
    return vec2<f32>(0.0, 2.0 * $self.p[12] / f32(max(screen.y, 1u)));
}
fn $self.camera.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32> {
    let eye = vec3<f32>($self.p[0], $self.p[1], $self.p[2]);
    let forward = vec3<f32>($self.p[3], $self.p[4], $self.p[5]);
    let right = vec3<f32>($self.p[6], $self.p[7], $self.p[8]);
    let up = vec3<f32>($self.p[9], $self.p[10], $self.p[11]);
    let half = $self.p[12];
    let size = vec2<f32>(screen);
    let aspect = size.x / size.y;
    var a = vec2<f32>(FAR);
    var b = vec2<f32>(-FAR);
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
    /// The ray through the centre of pixel `px` of a frame `screen` wide and high, by the formula
    /// of [`PINHOLE_WGSL`]: from the frame's middle, exact, and divided last.
    fn through(&self, px: [u32; 2], screen: [u32; 2]) -> Ray {
        let (w, h) = (screen[0] as f32, screen[1] as f32);
        let u = (px[0] as f32 * 2.0 + 1.0 - w) / h * self.half;
        let v = ((h - 1.0 - px[1] as f32 * 2.0) / h + self.shift) * self.half;
        let dir = math::add(self.forward, math::add(math::scale(self.right, u), math::scale(self.up, v)));
        Ray { origin: self.eye, dir: math::normalize(dir) }
    }
    /// Looking from `eye` at `target` (y up), the vertical field of view `fov` in degrees,
    /// the image moved up by `shift` half-heights.
    pub fn looking(eye: Vec3, target: Vec3, fov: f32, shift: f32) -> Pinhole {
        let [forward, right, up] = axes(eye, target);
        Pinhole { eye, forward, right, up, half: (fov.to_radians() / 2.0).tan(), shift }
    }
    /// What [`PINHOLE_WGSL`]'s binding holds.
    pub fn words(&self) -> Vec<u32> {
        let floats = [self.eye, self.forward, self.right, self.up].concat();
        floats.iter().chain([&self.half, &self.shift]).map(|f| f.to_bits()).collect()
    }
    /// The camera [`Pinhole::words`] gave `w`.
    pub fn of_words(w: &[u32]) -> Pinhole {
        let f = |i: usize| f32::from_bits(w[i]);
        let v = |i: usize| [f(i), f(i + 1), f(i + 2)];
        Pinhole { eye: v(0), forward: v(3), right: v(6), up: v(9), half: f(12), shift: f(13) }
    }
}

/// The axes of a camera looking from `eye` at `target` (y up): forward, right and up, found in
/// `f64` and rounded once (once a frame; the rays stay `f32`). Looking along an axis of the cells
/// they are unit vectors exactly.
pub fn axes(eye: Vec3, target: Vec3) -> [Vec3; 3] {
    type V = [f64; 3];
    let unit = |a: V| a.map(|x| x / (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt());
    let cross = |a: V, b: V| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let forward = unit([0, 1, 2].map(|i| f64::from(target[i]) - f64::from(eye[i])));
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let f32s = |v: V| v.map(|x| x as f32);
    [f32s(forward), f32s(right), f32s(cross(right, forward))]
}

/// The WGSL of a component's `aim` of the camera data (its input `view`) into its binding
/// `$self.p`: eye, forward, right and up in `p[0..12]`, the axes by the formula of [`axes`] in
/// `f32`, WGSL having no `f64`; then `$rest`, WGSL of `pose` (the camera data) storing the camera's
/// own words. Once a frame. Holds `fn $self.unit(v)` (`v`, not 0, made length 1) and the functions
/// of `divide_wgsl!()` and `root_wgsl!("$self.")` ([`crate::divide`]).
///
/// Looking along an axis of the cells they are the unit vectors [`axes`] gives, exactly, on every
/// device. WGSL's `+`, `-` and `*` give a result `f32` holds as it is, and one it does not as
/// either neighbour; its `/` and `sqrt` promise not even the first, so `divide` and `root`, made
/// of integers, stand for them. Of one component alone that is not 0, `v` over its largest is
/// 0s and a 1 of its sign, the sum of squares 1, its root 1: `f32` holds every step, however the
/// difference of target and eye was rounded. (Squared as it is, that difference would be rounded,
/// and its root might be its neighbour.)
///
/// For every other pose they are those of [`axes`] but for rounding: a component is off by a few
/// roundings of its own size (the difference, the quotients by the largest and by the length, and
/// half of the squares' and their sum's), as no step subtracts numbers near each other once the
/// eye is subtracted. A camera's stated loss holds this together with its rays' own rounding.
macro_rules! aim_wgsl {
    ($rest:literal) => {
        concat!(
            $crate::divide::divide_wgsl!(),
            $crate::divide::root_wgsl!("$self."),
            "
fn $self.over(v: vec3<f32>, d: f32) -> vec3<f32> {
    return vec3<f32>($self.divide(v.x, d), $self.divide(v.y, d), $self.divide(v.z, d));
}
fn $self.unit(v: vec3<f32>) -> vec3<f32> {
    let w = $self.over(v, max(max(abs(v.x), abs(v.y)), abs(v.z)));
    return $self.over(w, $self.root(w.x * w.x + w.y * w.y + w.z * w.z));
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
", $rest, "}
"
        )
    };
}
pub(crate) use aim_wgsl;

/// The WGSL bounds of a camera that does not bound what it sees: the whole frame (always right).
macro_rules! whole_frame_wgsl {
    () => {
        "fn $self.camera.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32> {
    return vec4<u32>(0u, 0u, screen);
}
"
    };
}
pub(crate) use whole_frame_wgsl;

/// For known answers: a camera of given rays, one per pixel, row by row, each sampling at a
/// point.
pub struct Rays(pub Vec<Ray>);

impl Camera for Rays {
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        Cast::point(self.0[(px[1] * screen[0] + px[0]) as usize])
    }
    fn exact(&self, px: [u32; 2], screen: [u32; 2]) -> Option<Through> {
        Some(Through::of(&self.ray(px, screen).ray))
    }
}

/// For tests of a camera: the distance between its rays through pixel `px` and the one below
/// it, `d` along the first, and the width the first's footprint states there ([`Cone::at`]), of
/// a frame `screen` large.
#[cfg(test)]
pub(crate) fn widths<C: Camera + ?Sized>(camera: &C, px: [u32; 2], screen: [u32; 2], d: f64) -> (f64, f64) {
    let (a, b) = (camera.ray(px, screen), camera.ray([px[0], px[1] + 1], screen));
    let len = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let wide = |r: &Ray| r.dir.map(f64::from);
    let at = |r: &Ray| [0, 1, 2].map(|k| f64::from(r.origin[k]) + wide(r)[k] * d / len(wide(r)));
    let (p, q) = (at(&a), at(&b));
    (len([0, 1, 2].map(|k| p[k] - q[k])), a.cone.at(d))
}

/// For tests of a camera: its footprint, at the middle of a frame 33 pixels square looking aslant,
/// is as wide as its rays are apart, 10 and 1000 away; the width 1000 away over the one 10 away is
/// `grows` (100: in proportion to the distance; 1: as wide).
#[cfg(test)]
pub(crate) fn footprint_holds<C: Camera + ?Sized>(camera: &C, grows: f64) {
    let (px, screen) = ([16, 16], [33, 33]);
    let (near, far) = (widths(camera, px, screen, 10.0), widths(camera, px, screen, 1000.0));
    for (gap, stated) in [near, far] {
        assert!((gap - stated).abs() <= 2e-3 * gap, "rays {gap} apart, the footprint {stated} wide");
    }
    assert!((far.1 / near.1 - grows).abs() < 1e-6 * grows, "{} wide 10 away, {} 1000 away", near.1, far.1);
}

/// For tests of a camera: of frames 33 pixels square and 7 by 3, a point of any pixel's ray,
/// half, 10 or 1000 along it, is seen at that pixel's centre.
#[cfg(test)]
pub(crate) fn pixel_holds<C: Camera + ?Sized>(camera: &C) {
    for screen in [[33, 33], [7, 3]] {
        for j in 0..screen[1] {
            for i in 0..screen[0] {
                let ray = camera.ray([i, j], screen).ray;
                for d in [0.5, 10.0, 1000.0] {
                    let p = math::add(ray.origin, math::scale(ray.dir, d));
                    let got = camera.pixel(p, screen);
                    let near = |at: [f32; 2]| (at[0] - i as f32).abs() <= 1e-3 && (at[1] - j as f32).abs() <= 1e-3;
                    assert!(got.is_some_and(near), "pixel {:?} of {screen:?}, {d} along: seen at {got:?}", [i, j]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pinhole's footprint grows in proportion to the distance, as its rays part.
    #[test]
    fn a_pinhole_s_footprint_is_its_rays_width_growing_with_distance() {
        footprint_holds(&Pinhole::looking([-30.0, 12.0, -40.0], [2.5, 0.5, 0.5], 60.0, 0.0), 100.0);
    }

    #[test]
    fn a_pinhole_sees_a_point_of_a_pixel_s_ray_at_that_pixel() {
        let pinhole = Pinhole::looking([-30.0, 12.0, -40.0], [2.5, 0.5, 0.5], 60.0, 0.25);
        pixel_holds(&pinhole);
        assert_eq!(pinhole.pixel([-62.5, 23.5, -80.5], [33, 33]), None);
    }

    /// Looking along an axis of the cells, from the middle of a cell and however far the target:
    /// the axes are unit vectors exactly, and the rays on the frame's diagonals, as far across as
    /// up, meet the edges of cells the diagonals pass through without rounding.
    #[test]
    fn a_pinhole_looking_along_an_axis_has_unit_axes_and_meets_edges_exactly() {
        let eye = [0.5, 1.5, -12.5];
        for k in 0..400 {
            for (a, sign) in [(0, 1.0), (0, -1.0), (2, 1.0), (2, -1.0)] {
                let mut target = eye;
                target[a] += sign * (0.37 + k as f32 * 1.93);
                let c = Pinhole::looking(eye, target, 60.0, 0.0);
                let mut forward = [0.0; 3];
                forward[a] = sign;
                let right = [-forward[2], 0.0, forward[0]];
                assert_eq!([c.forward, c.right, c.up], [forward, right, [0.0, 1.0, 0.0]], "at {target:?}");
                let across = 2 - a;
                for px in [[0, 0], [3, 3], [12, 4], [16, 16], [2, 14]] {
                    let ray = c.exact(px, [17, 17]).expect("a pinhole's ray, unrounded");
                    // The middle of a cell is half a cell from the planes either way.
                    let plane = |k: usize| (k, (eye[k] + 0.5 * f32::from(ray.sign(k))) as i32);
                    assert!(ray.past(plane(across), plane(1)) == 0, "pixel {px:?} at {target:?}");
                }
            }
        }
    }

    /// Given rays have no inverse of their own: the default finds the pixel.
    #[test]
    fn given_rays_see_a_point_of_a_pixel_s_ray_at_that_pixel() {
        let pinhole = Pinhole::looking([-30.0, 12.0, -40.0], [2.5, 0.5, 0.5], 60.0, 0.0);
        let rays = Rays((0..33 * 33).map(|k| pinhole.through([k % 33, k / 33], [33, 33])).collect());
        pixel_holds(&rays);
        assert_eq!(rays.pixel([-62.5, 23.5, -80.5], [33, 33]), None);
    }

    #[test]
    fn a_sample_s_direction_is_measured_in_absolute_steps_of_two_to_the_minus_24() {
        let sample = |dir: Vec3| Sample(Ray { origin: [0.0; 3], dir });
        let steps = |a: Vec3, b: Vec3| {
            let d = (Sample::MEASURE.expect("measured"))(&sample(a), &sample(b));
            assert!(d.iter().all(|d| d.kind == "direction"));
            d.first().map(|d| d.steps.expect("steps"))
        };
        let step = math::UNIT_STEP as f32;
        // One step apart near 1 and near 0, however many rounding steps of its own the small
        // component has: one step.
        assert_eq!(steps([1.0 - step, 0.0, 0.0], [1.0, 0.0, 0.0]), Some(1));
        assert_eq!(steps([0.5, 0.0, 0.5], [0.5, step, 0.5]), Some(1));
        assert_eq!(steps([0.5, 1e-9, 0.5], [0.5, 2e-9, 0.5]), Some(1));
        assert_eq!(steps([0.5, 0.0, 0.5], [0.5, 3.0 * step, 0.5]), Some(3));
        assert_eq!(steps([0.5, 0.25, 0.5], [0.5, 0.25, 0.5]), None);
    }

    /// An orthographic camera's ray at eye (3.7, 1.2, -5.3) looking at 0, 4 cells high, pixel
    /// (58, 19) of 64 x 48: its origin's x, 3.7 cancelled by the offset across the view, is
    /// 1.54018e-4 in `f32` and 1.54276e-4 once rounded from `f64`, 17730 of its own steps apart
    /// but one of the largest coordinate's (-7.716): one step.
    #[test]
    fn a_sample_s_origin_is_measured_in_steps_of_its_largest_coordinate() {
        let sample = |origin: Vec3| Sample(Ray { origin, dir: [0.0, 0.0, 1.0] });
        let steps = |a: Vec3, b: Vec3| {
            let d = (Sample::MEASURE.expect("measured"))(&sample(a), &sample(b));
            assert!(d.iter().all(|d| d.kind == "origin"));
            d.first().map(|d| d.steps.expect("steps"))
        };
        let got = [0.000_154_018_4, 1.9374, -7.715_953];
        let want = [0.000_154_276_4, 1.9374, -7.715_953];
        assert!(math::rounding_steps(got[0], want[0]) > 10_000);
        assert_eq!(steps(got, want), Some(1));
        let step = f32::from_bits(4.0f32.to_bits() + 1) - 4.0;
        assert_eq!(steps([4.0, 0.0, 1.0], [4.0, 3.0 * step, 1.0]), Some(3));
        assert_eq!(steps([4.0, 0.0, 1.0], [4.0 + step, 0.0, 1.0]), Some(1));
        assert_eq!(steps([4.0, 0.0, f32::NAN], [4.0, 0.0, 1.0]), Some(u64::MAX));
        assert_eq!(steps([4.0, 0.0, 1.0], [4.0, 0.0, 1.0]), None);
    }

    /// The direction in `f64` from the same `f32` axes, rounded once to `f32`.
    fn exact_direction(c: &Pinhole, px: [u32; 2], screen: [u32; 2]) -> Vec3 {
        let (w, h) = (f64::from(screen[0]), f64::from(screen[1]));
        let half = f64::from(c.half);
        let u = (f64::from(px[0]) * 2.0 + 1.0 - w) / h * half;
        let v = ((h - 1.0 - f64::from(px[1]) * 2.0) / h + f64::from(c.shift)) * half;
        let d: Vec<f64> = (0..3)
            .map(|k| f64::from(c.forward[k]) + f64::from(c.right[k]) * u + f64::from(c.up[k]) * v)
            .collect();
        let n = d.iter().map(|x| x * x).sum::<f64>().sqrt();
        [(d[0] / n) as f32, (d[1] / n) as f32, (d[2] / n) as f32]
    }

    /// The largest rounding distance per element of the ray's direction (one formula in Rust and
    /// WGSL) from the exact one, over a spread of pixels, sizes and fields of view (printed with
    /// `--nocapture`).
    #[test]
    fn ray_direction_forms_against_f64() {
        let mut worst = [0u64; 3];
        let mut absolute = 0.0f64;
        for (eye, target) in [([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]), ([3.7, 1.2, -5.3], [0.0, 0.0, 0.0]), ([1.0, 9.0, 2.0], [1.5, 0.0, 2.2])] {
            for fov in [20.0, 60.0, 90.0, 120.0] {
                for shift in [0.0, 0.3] {
                    let c = Pinhole::looking(eye, target, fov, shift);
                    for screen in [[64, 48], [640, 480], [1920, 1080], [301, 997]] {
                        for k in 0..4000u32 {
                            let px = [k.wrapping_mul(2_654_435_761) % screen[0], k.wrapping_mul(40_503) % screen[1]];
                            let want = exact_direction(&c, px, screen);
                            let got = c.ray(px, screen).dir;
                            for e in 0..3 {
                                worst[e] = worst[e].max(math::rounding_steps(got[e], want[e]));
                                let d = (f64::from(got[e]) - f64::from(want[e])).abs();
                                absolute = absolute.max(d / math::UNIT_STEP);
                            }
                        }
                    }
                }
            }
        }
        eprintln!("ulp of the element itself from f64: {worst:?}; steps of 2^-24: {absolute:.1}");
        assert!(absolute <= 3.0, "{absolute}");
    }
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/camera.rs"));
}

