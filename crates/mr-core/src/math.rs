//! Values every part may share: small vector helpers, rays, colours, the screen. None of these
//! is an edge type; edge types are built from them.

pub type Vec3 = [f32; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn normalize(a: Vec3) -> Vec3 {
    scale(a, 1.0 / dot(a, a).sqrt())
}

/// A ray: `origin + t * dir` for `t >= 0`. `dir` need not be normalised; `t` is in its units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    pub fn at(&self, t: f32) -> Vec3 {
        add(self.origin, scale(self.dir, t))
    }
}

/// A linear colour, nominally 0..1 per channel.
pub type Rgb = [f32; 3];

/// The size of the frame being made: the domain of every screen-sized function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub w: u32,
    pub h: u32,
}

impl Screen {
    pub fn pixels(self) -> usize {
        self.w as usize * self.h as usize
    }
}

/// A value the core shares with every API: each API part holding words declares `Rgb` (three
/// floats) itself.
impl crate::Element for Rgb {
    const WORDS: usize = 3;
    const TYPES: &'static [crate::ApiType] = &[];
    const SHARED: Option<&'static str> = Some("Rgb");
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.map(f32::to_bits));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        [0, 1, 2].map(|i| f32::from_bits(w[i]))
    }
}
