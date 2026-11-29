//! A voxel volume: answers which material fills any cell. Material 0 is empty; every cell
//! outside the bounds is empty.
use std::sync::Arc;

pub trait VoxelVolume {
    /// The smallest box holding every non-empty cell: `(min, max)`, max exclusive. Empty when
    /// any `max <= min`.
    fn bounds(&self) -> ([i32; 3], [i32; 3]);
    /// The material of `cell`.
    fn material(&self, cell: [i32; 3]) -> u16;
}

/// What a voxel-volume edge carries.
pub type Value = Arc<dyn VoxelVolume + Send + Sync>;

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
