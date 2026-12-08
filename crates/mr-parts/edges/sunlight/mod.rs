//! A world's sunlight, as the world ideally looks, once a frame: one far light, given by the
//! unit direction `toward` it (from any point, the same everywhere) and its strength, a factor
//! per colour component of a face's colour where it falls square on (1: the colour as it is). A
//! plain value set at an input node; read from fewer than six words, all zeros (no direction,
//! no strength: no sunlight).
pub mod day;

use mr_core::{ApiType, Category, Difference, Field, Number, Port, Stored, Value, Vec3, math::rounding_steps};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sunlight {
    /// The unit direction towards the light.
    pub toward: Vec3,
    /// Its strength per colour component (r, g, b).
    pub strength: Vec3,
}

impl Sunlight {
    /// Its stored form: `toward`'s x y z, then the strength's r g b, each as `f32` bits.
    pub fn words(&self) -> Vec<u32> {
        self.toward.iter().chain(&self.strength).map(|f| f.to_bits()).collect()
    }

    /// From its stored form; fewer than six words: all zeros.
    pub fn of(words: &[u32]) -> Sunlight {
        if words.len() < 6 {
            return Sunlight::default();
        }
        let f = |i: usize| f32::from_bits(words[i]);
        Sunlight { toward: [f(0), f(1), f(2)], strength: [f(3), f(4), f(5)] }
    }
}

/// `d` scaled to length 1 (each step an f32 one: the root of the sum of squares, then a
/// quotient per component).
pub fn unit(d: Vec3) -> Vec3 {
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    d.map(|c| c / len)
}

const TYPES: &[ApiType] = &[ApiType {
    api: "wgsl",
    name: "Sunlight",
    decls: "struct Sunlight { dx: f32, dy: f32, dz: f32, r: f32, g: f32, b: f32 }\n",
}];

/// The direction towards the light `dx dy dz`, then its strength `r g b`.
const FIELDS: &[Field] = &[
    Field { name: "dx", word: 0, number: Number::F32 },
    Field { name: "dy", word: 1, number: Number::F32 },
    Field { name: "dz", word: 2, number: Number::F32 },
    Field { name: "r", word: 3, number: Number::F32 },
    Field { name: "g", word: 4, number: Number::F32 },
    Field { name: "b", word: 5, number: Number::F32 },
];

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Sunlight>().expect("sunlight").words()
}

fn download(words: &[u32], _: Option<Value>) -> Value {
    Box::new(Sunlight::of(words))
}

/// Per word, its rounding steps (kinds: the direction, the strength).
fn measure(a: &[u32], b: &[u32]) -> Vec<Difference> {
    let (a, b) = (Sunlight::of(a).words(), Sunlight::of(b).words());
    (0..6)
        .filter(|&i| a[i] != b[i])
        .map(|i| Difference { kind: if i < 3 { "direction" } else { "strength" }, steps: Some(rounding_steps(f32::from_bits(a[i]), f32::from_bits(b[i]))) })
        .collect()
}

/// A port carrying sunlight: one element of six words; in WGSL a `Sunlight`.
pub fn port(name: &'static str) -> Port {
    Port::of::<Sunlight>(name).category(Category::new(
        "sunlight",
        "One far light: the direction toward it and its strength.",
    )).stored(Stored { types: TYPES, measure: Some(measure), fields: FIELDS, ..Stored::new(6, upload, download) })
}
