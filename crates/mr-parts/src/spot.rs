//! Where a ray met a surface, as a read of the surface's texture sees it ([`Spot`]): made from a
//! hit by the ray query edge type, read by the world's materials (`materials::Seen`), so neither
//! names the other.
use crate::cone::Cone;

/// The material met, the side of its block it was met on and the place there (each 0 to 1
/// across the side), the distance `t` along the ray, the ray's direction `dir`, the face's
/// orientation `n` and the ray's footprint `cone` (zero width: a sample at a point, as for a
/// ray no camera made); a part the hit does not hold, its value of none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub material: u16,
    pub side: usize,
    pub place: [f32; 2],
    pub t: f32,
    pub dir: [f32; 3],
    pub n: [f32; 3],
    pub cone: Cone,
}
