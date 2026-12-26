//! The colour of a face under the lights, written once for the shaders to draw on, in Rust
//! ([`face`], drawing on [`Lights::side`]) and the light on a face in WGSL ([`WGSL`],
//! declared by a shader's lights port through [`port`]); the colour of a hit, a miss's sky or
//! the lit surface each passed on by the shader, in Rust ([`colour`]) and WGSL
//! ([`colour_wgsl!`]).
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

/// The colour of a hit of `material` (0: a miss) under the lights `lit`: lit, `miss(sky)` on a
/// miss and on a hit `then(c, lights)` of `c` the surface's colour `surface()` by [`face`]
/// (orientation `n()`); unlit, black on a miss and `surface()` as it is; each bare (the system puts it in
/// its form).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn colour(
    material: u16, lit: Option<Lights>,
    miss: impl FnOnce(Vec3) -> Vec3, surface: impl FnOnce() -> Vec3,
    n: impl FnOnce() -> [f32; 3], then: impl FnOnce(Vec3, &Lights) -> Vec3,
) -> crate::image::Rgb {
    if material == 0 {
        return crate::image::Rgb(lit.map_or([0.0; 3], |l| miss(l.sky)));
    }
    let c = face(surface(), n, lit);
    crate::image::Rgb(match lit {
        Some(l) => then(c, &l),
        None => c,
    })
}

/// The same as [`colour`] per pixel in WGSL, for a shader whose input ports are named `hits`
/// (holding their orientation when lit, and their place with textures), `materials`, `sky`
/// and `pictures`: `fn $self.colour(px, screen, h) -> Rgb`, the
/// materials' colour black where the list is empty (a picture shows all the same); `$miss` a
/// WGSL expression of the colour on a miss (of `l` the lights, `px`, `screen`), `$then` one of
/// the colour on a hit (of `c` the surface's colour times the light on its side, `l`, `h`).
/// With the feature `textures` it calls the node's own `$self.surface(h, c)`
/// (`materials::seen_wgsl!`, which the node holds).
macro_rules! colour_wgsl {
    ($miss:literal, $then:literal) => {
        concat!(
            "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
$with lighting
    let l = $any.sky(0u);
    if (h.material == 0u) {
        let o = ", $miss, ";
        return Rgb(o.x, o.y, o.z);
    }
$else
    if (h.material == 0u) { return Rgb(0.0, 0.0, 0.0); }
$end
    let count = $count.materials;
    var s = vec3<f32>(0.0);
    if (count > 0u) {
        let m = $any.materials(min(h.material - 1u, count - 1u));
        s = vec3<f32>(m.r, m.g, m.b);
    }
$with textures
    s = $self.surface(h, s);
$end
$with lighting
    let c = s * lights_side(l, vec3<f32>(h.nx, h.ny, h.nz));
    let o = ", $then, ";
    return Rgb(o.x, o.y, o.z);
$else
    return Rgb(s.x, s.y, s.z);
$end
}
"
        )
    };
}
pub(crate) use colour_wgsl;

/// A port of a shader reading the world's sky (`lighting.sky`) and drawing on the WGSL light on
/// a face: declaring [`WGSL`].
pub fn port(name: &'static str) -> Port {
    crate::edges::the_world::port(name).reads("lighting.sky").code("wgsl", WGSL)
}

/// [`port`] of a shader lighting always: it supports lighting, and is the same not asked for it.
pub(crate) fn always(name: &'static str) -> Port {
    port(name).reads_with("lighting.sky", super::LIGHTING)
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
