//! The quadtree sampler (the user's discovery): rays at the corners of screen
//! tiles; a coherent tile adds the exposed faces of its plane in its footprint to the face
//! set, an incoherent one splits. CPU: [`cpu`]. GPU: [`GPU_WGSL`] (the sampler's root:
//! survivors, rays, classification, footprints, audit, painter sort, row merge) over
//! [`SET_WGSL`] (module [`SET`]: the face set, the lattice and the buffers it shares with
//! hole detection, `crate::holes`).

pub mod cpu;

/// Module path of the GPU face set and discovery buffers.
pub const SET: &str = "quadtree::set";
pub const SET_WGSL: &str = include_str!("set.wgsl");
pub const GPU_WGSL: &str = include_str!("gpu.wgsl");
/// The face set as splat points (a root over [`SET_WGSL`], entries `set_points` and
/// `set_points_args`; its points at group 0 binding 28, the splats' dispatch at 29).
pub const POINTS_WGSL: &str = include_str!("points.wgsl");
