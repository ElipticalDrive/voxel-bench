//! A voxel volume: answers which material fills any cell. Material 0 is empty; every cell
//! outside the bounds is empty.
use std::sync::Arc;

use mr_core::Port;

pub trait VoxelVolume {
    /// The smallest box holding every non-empty cell: `(min, max)`, max exclusive. Empty when
    /// any `max <= min`.
    fn bounds(&self) -> ([i32; 3], [i32; 3]);
    /// The material of `cell`.
    fn material(&self, cell: [i32; 3]) -> u16;
}

/// What a voxel-volume edge carries.
pub type Value = Arc<dyn VoxelVolume + Send + Sync>;

/// A port carrying a voxel volume.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).code("wgsl", 
        "// A voxel volume provides: fn $self.PORT.bounds_min() -> vec3<i32>, fn $self.PORT.bounds_max() -> vec3<i32>\n\
         // (max exclusive; empty when any max <= min), fn $self.PORT.material(cell: vec3<i32>) -> u32\n",
    )
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
