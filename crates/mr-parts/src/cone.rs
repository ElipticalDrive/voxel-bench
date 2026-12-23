//! The footprint of a ray ([`Cone`]) and a camera's ray with it ([`Cast`]): what a camera states
//! of each ray it gives and whoever casts the ray carries into the hit (the part `footprint` of
//! hits), shared by the camera and the ray query edge types.
use mr_core::Ray;

/// The footprint of a ray: as wide as `width` where it starts, `spread` wider per unit of
/// distance along it, both in units of the world; at distance `d` it is `width + spread * d`
/// wide ([`Cone::at`]). A camera's ray is as wide as its pixel; [`Cone::POINT`], zero width, is a
/// ray sampling at a point, the value of a ray no camera made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Cone {
    pub width: f32,
    pub spread: f32,
}

impl Cone {
    /// No width at all: a sample at a point.
    pub const POINT: Cone = Cone { width: 0.0, spread: 0.0 };
    /// Its width at distance `d` along the ray, in `f64`.
    #[inline]
    pub fn at(&self, d: f64) -> f64 {
        f64::from(self.width) + f64::from(self.spread) * d
    }
}

/// A camera's ray through a pixel with its footprint, read as the ray it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    pub ray: Ray,
    pub cone: Cone,
}

impl Cast {
    /// `ray` sampling at a point ([`Cone::POINT`]).
    #[inline]
    pub const fn point(ray: Ray) -> Cast {
        Cast { ray, cone: Cone::POINT }
    }
}

impl std::ops::Deref for Cast {
    type Target = Ray;
    #[inline]
    fn deref(&self) -> &Ray {
        &self.ray
    }
}

impl std::ops::DerefMut for Cast {
    #[inline]
    fn deref_mut(&mut self) -> &mut Ray {
        &mut self.ray
    }
}
