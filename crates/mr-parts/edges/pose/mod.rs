//! A pose: where a viewer stands and the point it looks at, once a frame (y up). A plain value:
//! the nodes reading it make of it what they like (a camera makes rays of it).
use mr_core::{ApiType, Field, Number, Port, Screen, Stored, Value};

/// What a pose edge carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub eye: [f32; 3],
    pub target: [f32; 3],
}

impl Pose {
    /// The empty value of the type (its stored form read from no words): standing above the
    /// corner of the test world, looking at its middle.
    pub const EMPTY: Pose = Pose { eye: [-10.0, 20.0, -10.0], target: [16.0, 4.0, 16.0] };

    /// Its stored form: eye, then target, each x y z as `f32` bits.
    pub fn words(&self) -> Vec<u32> {
        self.eye.iter().chain(&self.target).map(|f| f.to_bits()).collect()
    }

    /// From its stored form; no words: [`Pose::EMPTY`].
    pub fn of(words: &[u32]) -> Pose {
        if words.len() < 6 {
            return Pose::EMPTY;
        }
        let f = |i: usize| f32::from_bits(words[i]);
        Pose { eye: [f(0), f(1), f(2)], target: [f(3), f(4), f(5)] }
    }
}

const TYPES: &[ApiType] = &[ApiType {
    api: "wgsl",
    name: "Pose",
    decls: "struct Pose { x: f32, y: f32, z: f32, tx: f32, ty: f32, tz: f32 }\n",
}];

const FIELDS: &[Field] = &[
    Field { name: "x", word: 0, number: Number::F32 },
    Field { name: "y", word: 1, number: Number::F32 },
    Field { name: "z", word: 2, number: Number::F32 },
    Field { name: "tx", word: 3, number: Number::F32 },
    Field { name: "ty", word: 4, number: Number::F32 },
    Field { name: "tz", word: 5, number: Number::F32 },
];

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Pose>().expect("a pose").words()
}

fn download(words: &[u32], _: Screen, _: Option<Value>) -> Value {
    Box::new(Pose::of(words))
}

/// A port carrying a pose: one element of six words (fields `x y z` the eye, `tx ty tz` the
/// target); in WGSL a `Pose` with those fields.
pub fn port(name: &'static str) -> Port {
    Port::of::<Pose>(name).stored(Stored { words: 6, types: TYPES, shared: None, upload, download, grid: None, measure: None, fields: FIELDS })
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}

/// A fly window steers a pose as eye and target.
pub fn viewpoints() -> Vec<crate::Viewpoint> {
    vec![crate::Viewpoint {
        ty: std::any::TypeId::of::<Pose>(),
        words: |eye, target| Pose { eye: eye.map(|x| x as f32), target: target.map(|x| x as f32) }.words(),
        of: |words| {
            let p = Pose::of(words);
            (p.eye.map(f64::from), p.target.map(f64::from))
        },
    }]
}
