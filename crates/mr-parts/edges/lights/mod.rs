//! A world's lights and sky, as the world ideally looks, once a frame: the colour seen where a
//! ray meets nothing (the sky), and the light falling on a face by the axis direction it faces
//! (+x, -x, +y, -y, +z, -z), a factor of the face's colour (1: its colour as it is). A plain value
//! set at an input node by the world; read from no words, all zeros (a black sky, no light).
pub mod knobs;
pub mod lit;
pub mod medium;
pub mod sun;

use mr_core::{ApiType, Difference, ElementPart, Feature, Field, Number, Port, Stored, TypePart, Value, Vec3, math::rounding_steps};

/// Lighting: the light falling on a face by its side, and the sky where a ray meets nothing.
/// Without it a face shows its material's colour as it is and a miss is black; a port reading
/// lights exists only with it.
pub const LIGHTING: Feature = Feature {
    name: "lighting",
    doc: "light on each face by the side it faces, the sky on a miss; without it: material colours as they are, a miss black",
};

/// [`LIGHTING`] as a member of the set of features a node is made with (`crate::featured`):
/// its value the lights.
pub struct Lit;

impl ElementPart for Lit {
    const PART: TypePart = TypePart { name: LIGHTING.name, doc: LIGHTING.doc, needs: &[] };
    type Value = Lights;
    const NONE: Lights = Lights { sky: [0.0; 3], sides: [0.0; 6] };
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lights {
    pub sky: Vec3,
    /// The light on a face facing +x, -x, +y, -y, +z, -z.
    pub sides: [f32; 6],
}

impl Lights {
    /// The light on the side a surface of orientation `n` looks most towards: the axis of its
    /// largest component (of equal ones the first), by that component's sign; all zero (no
    /// surface: a ray starting inside a cell) as facing up.
    pub fn side(&self, n: [f32; 3]) -> f32 {
        if n == [0.0; 3] {
            return self.sides[2];
        }
        let mut axis = 0;
        for a in 1..3 {
            if n[a].abs() > n[axis].abs() {
                axis = a;
            }
        }
        self.sides[2 * axis + usize::from(n[axis] < 0.0)]
    }

    /// Its stored form: the sky's r g b, then the six sides, each as `f32` bits.
    pub fn words(&self) -> Vec<u32> {
        self.sky.iter().chain(&self.sides).map(|f| f.to_bits()).collect()
    }

    /// From its stored form; fewer than nine words: all zeros.
    pub fn of(words: &[u32]) -> Lights {
        if words.len() < 9 {
            return Lights { sky: [0.0; 3], sides: [0.0; 6] };
        }
        let f = |i: usize| f32::from_bits(words[i]);
        Lights { sky: [f(0), f(1), f(2)], sides: [3, 4, 5, 6, 7, 8].map(f) }
    }
}

/// A world whose lights and sky are the same every value: what [`feed`] needs of it.
pub trait Lighting {
    const LIGHTS: Lights;
}

/// The lights and sky of a [`Lighting`] world, each value.
pub fn feed<L: Lighting>(_: &[f64]) -> crate::Feed {
    Box::new(|| L::LIGHTS.words())
}

const TYPES: &[ApiType] = &[ApiType {
    api: "wgsl",
    name: "Lights",
    decls: "struct Lights { r: f32, g: f32, b: f32, xp: f32, xn: f32, yp: f32, yn: f32, zp: f32, zn: f32 }\n",
}];

/// The sky's `r g b`, then the light on a face facing `xp` (+x), `xn` (-x), `yp`, `yn`, `zp`, `zn`.
const FIELDS: &[Field] = &[
    Field { name: "r", word: 0, number: Number::F32 },
    Field { name: "g", word: 1, number: Number::F32 },
    Field { name: "b", word: 2, number: Number::F32 },
    Field { name: "xp", word: 3, number: Number::F32 },
    Field { name: "xn", word: 4, number: Number::F32 },
    Field { name: "yp", word: 5, number: Number::F32 },
    Field { name: "yn", word: 6, number: Number::F32 },
    Field { name: "zp", word: 7, number: Number::F32 },
    Field { name: "zn", word: 8, number: Number::F32 },
];

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Lights>().expect("lights").words()
}

fn download(words: &[u32], _: Option<Value>) -> Value {
    Box::new(Lights::of(words))
}

/// Per word, its rounding steps (kinds: the sky, a side's light).
fn measure(a: &[u32], b: &[u32]) -> Vec<Difference> {
    let (a, b) = (Lights::of(a).words(), Lights::of(b).words());
    (0..9)
        .filter(|&i| a[i] != b[i])
        .map(|i| Difference { kind: if i < 3 { "sky" } else { "light" }, steps: Some(rounding_steps(f32::from_bits(a[i]), f32::from_bits(b[i]))) })
        .collect()
}

/// A port carrying lights and sky: one element of nine words; in WGSL a `Lights`.
pub fn port(name: &'static str) -> Port {
    Port::of::<Lights>(name).stored(Stored { types: TYPES, measure: Some(measure), fields: FIELDS, ..Stored::new(9, upload, download) })
}
