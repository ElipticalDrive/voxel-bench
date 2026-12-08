//! Values every part may share: small vector helpers and rays. None of these
//! is an edge type; edge types are built from them.

/// Three `f32` components: a position or a direction.
pub type Vec3 = [f32; 3];

/// The sum, componentwise.
pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `a - b`, componentwise.
pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a` times `s`, componentwise.
pub fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

/// The dot product.
pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The cross product `a × b` (right-handed).
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a` with length 1; not defined for a zero vector (the result is NaN).
pub fn normalize(a: Vec3) -> Vec3 {
    scale(a, 1.0 / dot(a, a).sqrt())
}

/// A ray: `origin + t * dir` for `t >= 0`. `dir` need not be normalised; `t` is in its units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// Where the ray starts.
    pub origin: Vec3,
    /// The direction `t` is counted along; not necessarily of length 1.
    pub dir: Vec3,
}

impl Ray {
    /// The point at `t`.
    pub fn at(&self, t: f32) -> Vec3 {
        add(self.origin, scale(self.dir, t))
    }
}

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

/// The step a unit vector is measured in: 2^-24, the rounding step of its largest component. A
/// component near 0 has finer steps of its own, but it is a sum of products rounded in steps of
/// the largest, so its own steps say nothing of the vector's error.
pub const UNIT_STEP: f64 = 1.0 / 16_777_216.0;

/// How far apart two unit vectors are, in whole steps of [`UNIT_STEP`]: the most of the three
/// components' differences (each exact in f64), rounded up (so never 0 for different values),
/// saturating.
pub fn unit_steps(a: &Vec3, b: &Vec3) -> u64 {
    (0..3)
        .map(|k| {
            let d = (f64::from(a[k]) - f64::from(b[k])).abs() / UNIT_STEP;
            if d.is_nan() { u64::MAX } else { d.ceil() as u64 }
        })
        .max()
        .unwrap_or(0)
}

/// A value the core shares with every API: each API part holding words declares `Vec3` (three
/// floats, no padding) itself.
impl crate::Element for Vec3 {
    const WORDS: usize = 3;
    const TYPES: &'static [crate::ApiType] = &[];
    const SHARED: Option<&'static str> = Some("Vec3");
    const CATEGORY: crate::Category = crate::Category::new("vectors", "Three numbers, x, y and z.");
    const FIELDS: &'static [crate::Field] = &[
        crate::Field { name: "x", word: 0, number: crate::Number::F32 },
        crate::Field { name: "y", word: 1, number: crate::Number::F32 },
        crate::Field { name: "z", word: 2, number: crate::Number::F32 },
    ];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.map(f32::to_bits));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        [0, 1, 2].map(|i| f32::from_bits(w[i]))
    }
    /// Per component, its rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<crate::Difference>> = Some(|a, b| {
        ["x", "y", "z"]
            .into_iter()
            .zip(a.iter().zip(b))
            .filter(|(_, (x, y))| x.to_bits() != y.to_bits())
            .map(|(kind, (x, y))| crate::Difference { kind, steps: Some(rounding_steps(*x, *y)) })
            .collect()
    });
}
