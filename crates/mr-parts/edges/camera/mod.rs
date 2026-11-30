//! A camera: once per frame, gives the ray through any pixel of the frame.
use std::sync::Arc;

use mr_core::{Port, Ray, Screen, Vec3};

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

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
