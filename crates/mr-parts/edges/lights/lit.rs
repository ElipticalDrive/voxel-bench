//! The colour of a face under the lights, written once for the shaders to draw on, in Rust
//! ([`face`], drawing on [`Lights::side`]) and the light on a face in WGSL ([`WGSL`],
//! declared by a shader's lights port through [`port`]).
use mr_core::Port;

use mr_core::Vec3;

use super::Lights;

/// The colour `c` of a face of orientation `n` (asked only when lit) under the lights `lit`:
/// lit, `c` times the light on the face's side; unlit (`None`), `c` as it is.
#[inline]
pub fn face(c: Vec3, n: impl FnOnce() -> [f32; 3], lit: Option<Lights>) -> Vec3 {
    match lit {
        Some(l) => {
            let side = l.side(n());
            c.map(|c| c * side)
        }
        None => c,
    }
}

/// A lights port of a shader drawing on the WGSL light on a face: [`super::port`] declaring
/// [`WGSL`].
pub fn port(name: &'static str) -> Port {
    super::port(name).code("wgsl", WGSL)
}

/// The same as [`Lights::side`] in WGSL: `lights_side(l, n)` the light of `l` on the side a
/// surface of orientation `n` looks most towards.
pub const WGSL: &str = "
fn lights_side(l: Lights, n: vec3<f32>) -> f32 {
    let a = abs(n);
    var axis = 0;
    if (a.y > a.x) { axis = 1; }
    if (a.z > a[axis]) { axis = 2; }
    let neg = n[axis] < 0.0;
    var light = select(l.xp, l.xn, neg);
    if (axis == 1) { light = select(l.yp, l.yn, neg); }
    if (axis == 2) { light = select(l.zp, l.zn, neg); }
    if (all(n == vec3<f32>(0.0))) { light = l.yp; }
    return light;
}
";
