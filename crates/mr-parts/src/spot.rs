//! Where a ray met a surface, as a read of the surface's texture sees it ([`Spot`]): made from a
//! hit by the ray query edge type, read by the world's materials (`materials::Seen`), so neither
//! names the other.
use crate::cone::Cone;

/// A hit's place in the world's texture map, as the hit states it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct InPicture {
    /// 0: none stated (a block's face, whose material and side say it); 1: a place showing no
    /// picture (the material's colour); `n + 2`: in texture `n`.
    pub picture: u32,
    /// The coordinates there, in the picture's own units (`[0, 0]` its top left, `[1, 1]` its
    /// bottom right), not kept to them.
    pub at: [f32; 2],
    /// How far u and v each go at most per unit of the world along the surface (the lengths of
    /// their gradients).
    pub stretch: [f32; 2],
}

impl InPicture {
    pub const NONE: InPicture = InPicture { picture: 0, at: [0.0; 2], stretch: [0.0; 2] };
    /// A place showing no picture.
    pub const PLAIN: InPicture = InPicture { picture: 1, ..InPicture::NONE };
}

/// The material met, the side of its block it was met on and the place there (each 0 to 1
/// across the side), the distance `t` along the ray, the ray's direction `dir`, the face's
/// orientation `n`, the ray's footprint `cone` (zero width: a sample at a point, as for a
/// ray no camera made) and the place in the texture map the hit states, `mapped`; a part the hit
/// does not hold, its value of none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub material: u16,
    pub side: usize,
    pub place: [f32; 2],
    pub t: f32,
    pub dir: [f32; 3],
    pub n: [f32; 3],
    pub cone: Cone,
    pub mapped: InPicture,
}
