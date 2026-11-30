//! A heightfield: the world as solid columns standing on a grid of (x, z) cells, one material
//! per column.
use std::sync::Arc;

use mr_core::Port;

/// One column: the cells `bottom..=top` at its (x, z) are solid, all of `material` (never 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub bottom: i32,
    pub top: i32,
    pub material: u16,
}

pub trait Heightfield {
    /// The smallest (x, z) box holding every column: `(min, max)`, max exclusive. Empty when
    /// any `max <= min`.
    fn bounds(&self) -> ([i32; 2], [i32; 2]);
    /// The column at `(x, z)`, if any.
    fn column(&self, x: i32, z: i32) -> Option<Column>;
}

/// What a heightfield edge carries.
pub type Value = Arc<dyn Heightfield + Send + Sync>;

/// A port carrying a heightfield. In WGSL a heightfield provides
/// `fn $self.PORT.bounds_min() -> vec2<i32>`, `fn $self.PORT.bounds_max() -> vec2<i32>` (x, z; max
/// exclusive) and `fn $self.PORT.column(x: i32, z: i32) -> Column` (material 0: no column there).
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).code(
        "wgsl",
        "struct Column { bottom: i32, top: i32, material: u32 }\n\
         // A heightfield provides: fn $self.PORT.bounds_min() -> vec2<i32>, fn $self.PORT.bounds_max() -> vec2<i32>\n\
         // (x, z; max exclusive; empty when any max <= min), fn $self.PORT.column(x: i32, z: i32) -> Column\n\
         // (material 0: no column)\n",
    )
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
