//! A camera: once per frame, gives the ray through any pixel of the frame.
use std::sync::Arc;

use mr_core::{Port, Ray, Screen};

pub trait Camera {
    /// The ray through the centre of pixel `px` (x right, y down from the top left).
    fn ray(&self, px: [u32; 2], screen: Screen) -> Ray;
}

/// What a camera edge carries.
pub type Value = Arc<dyn Camera + Send + Sync>;

/// A port carrying a camera. In WGSL a camera provides
/// `fn $self.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray`.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).code("wgsl", "// A camera provides: fn $self.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray\n")
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
