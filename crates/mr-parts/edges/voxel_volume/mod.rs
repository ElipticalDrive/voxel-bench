//! A voxel volume: answers which material fills any cell. Material 0 is empty; every cell
//! outside the bounds is empty.
use std::sync::Arc;

use mr_core::{ApiType, Element, Port};

pub trait VoxelVolume {
    /// A box holding every non-empty cell, perhaps larger (a tighter box only saves work):
    /// `(min, max)`, max exclusive. Empty when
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

/// What a volume says of one cell, as a probe stores it: the cell, its material, and 1 in
/// `stray` if the cell is non-empty but outside the bounds (which breaks the bounds' rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub cell: [i32; 3],
    pub material: u32,
    pub stray: u32,
}

const SAMPLE_WGSL: &str = "struct VolumeSample { cx: i32, cy: i32, cz: i32, material: u32, stray: u32 }\n";

impl Element for Sample {
    const WORDS: usize = 5;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "VolumeSample", decls: SAMPLE_WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.cell.map(|c| c as u32));
        out.push(self.material);
        out.push(self.stray);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Sample { cell: [w[0] as i32, w[1] as i32, w[2] as i32], material: w[3], stray: w[4] }
    }
}
