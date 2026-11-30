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

/// How many rounding steps apart two floats are: the representable floats between them, plus
/// one (0 for the same bits; +0 and -0 are one step apart).
pub fn rounding_steps(a: f32, b: f32) -> u64 {
    // Floats in the order of their values as unsigned integers: negative ones flipped.
    let ordered = |x: f32| {
        let b = x.to_bits();
        if b >> 31 == 1 { !b } else { b | 1 << 31 }
    };
    ordered(a).abs_diff(ordered(b)) as u64
}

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
    /// Per channel, its rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<crate::Difference>> = Some(|a, b| {
        ["red", "green", "blue"]
            .into_iter()
            .zip(a.iter().zip(b))
            .filter(|(_, (x, y))| x.to_bits() != y.to_bits())
            .map(|(kind, (x, y))| crate::Difference { kind, steps: Some(rounding_steps(*x, *y)) })
            .collect()
    });
}
