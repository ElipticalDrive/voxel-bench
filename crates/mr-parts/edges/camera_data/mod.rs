//! The camera data: where a viewer stands, the point it looks at (y up), the size of the
//! output rendered and the properties of the camera itself (its vertical field of view and its
//! lens shift), once a frame. A plain value set by the caller at an input node: the nodes
//! reading it make of it what they like (a camera makes rays of the pose). The grids a function
//! runs over or writes are stated from its size by its shapes: [`pixels`] (one index per pixel,
//! row by row) and [`columns`] (one index per column).
use mr_core::{ApiType, Field, Number, Port, Region, Stored, Takes, Value};

/// What a camera data edge carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// The output's width and height.
    pub w: u32,
    pub h: u32,
    /// The vertical field of view, degrees.
    pub fov: f32,
    /// The lens shift: the image moved up by this many half-heights (looking up or down with
    /// the eye kept level).
    pub shift: f32,
}

impl View {
    /// The empty value of the type (its stored form read from no words): standing above the
    /// corner of the test world, looking at its middle, an output of no pixels, a field of view
    /// of 60 degrees, no lens shift.
    pub const EMPTY: View = View { eye: [-10.0, 20.0, -10.0], target: [16.0, 4.0, 16.0], w: 0, h: 0, fov: 60.0, shift: 0.0 };

    /// Its stored form: eye, then target, each x y z as `f32` bits, then width and height, then
    /// field of view and shift as `f32` bits.
    pub fn words(&self) -> Vec<u32> {
        let bits = |f: &[f32]| f.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
        [bits(&self.eye), bits(&self.target), vec![self.w, self.h], bits(&[self.fov, self.shift])].concat()
    }

    /// From its stored form; no words: [`View::EMPTY`].
    pub fn of(words: &[u32]) -> View {
        if words.len() < WORDS {
            return View::EMPTY;
        }
        let f = |i: usize| f32::from_bits(words[i]);
        View { eye: [f(0), f(1), f(2)], target: [f(3), f(4), f(5)], w: words[6], h: words[7], fov: f(8), shift: f(9) }
    }
}

const TYPES: &[ApiType] = &[ApiType {
    api: "wgsl",
    name: "View",
    decls: "struct View { x: f32, y: f32, z: f32, tx: f32, ty: f32, tz: f32, w: u32, h: u32, fov: f32, shift: f32 }\n",
}];

const FIELDS: &[Field] = &[
    Field { name: "x", word: 0, number: Number::F32 },
    Field { name: "y", word: 1, number: Number::F32 },
    Field { name: "z", word: 2, number: Number::F32 },
    Field { name: "tx", word: 3, number: Number::F32 },
    Field { name: "ty", word: 4, number: Number::F32 },
    Field { name: "tz", word: 5, number: Number::F32 },
    Field { name: "w", word: 6, number: Number::U32 },
    Field { name: "h", word: 7, number: Number::U32 },
    Field { name: "fov", word: 8, number: Number::F32 },
    Field { name: "shift", word: 9, number: Number::F32 },
];

/// The words of its stored form.
const WORDS: usize = 10;

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<View>().expect("camera data").words()
}

fn download(words: &[u32], _: Option<Value>) -> Value {
    Box::new(View::of(words))
}

/// The grid of one index per pixel of the output, row by row from the top left.
pub fn pixels(words: &[u32]) -> [u32; 2] {
    let v = View::of(words);
    [v.w, v.h]
}

/// The grid of one index per column of the output.
pub fn columns(words: &[u32]) -> [u32; 2] {
    [View::of(words).w, 1]
}

/// A port carrying camera data: one element of ten words (fields `x y z` the eye, `tx ty tz`
/// the target, `w h` the output's size, `fov` the vertical field of view in degrees, `shift`
/// the lens shift); in WGSL a `View` with those fields.
pub fn port(name: &'static str) -> Port {
    Port::of::<View>(name).stored(Stored { words: WORDS, types: TYPES, shared: None, upload, download, measure: None, fields: FIELDS })
}

/// Outputs of an odd width and height: they have a middle column and a middle row of pixels.
pub const ODD: Region = Region {
    name: "odd",
    ty: std::any::TypeId::of::<View>,
    takes: Takes::Nothing,
    test: |v, _| v.downcast_ref::<View>().is_some_and(|v| v.w % 2 == 1 && v.h % 2 == 1),
};

/// A fly window steers camera data as eye and target (its fields `x y z`, `tx ty tz`).
pub fn viewpoints() -> Vec<crate::Viewpoint> {
    vec![crate::Viewpoint {
        ty: std::any::TypeId::of::<View>(),
        fields: ["x", "y", "z", "tx", "ty", "tz"],
        of: |words| {
            let v = View::of(words);
            (v.eye.map(f64::from), v.target.map(f64::from))
        },
    }]
}

/// The command line and a window give the output's size as the camera data's fields `w h`.
pub fn dimensions() -> Vec<crate::Dimensions> {
    vec![crate::Dimensions { ty: std::any::TypeId::of::<View>(), fields: ["w", "h"] }]
}
