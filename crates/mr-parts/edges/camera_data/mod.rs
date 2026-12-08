//! The camera data: where a viewer stands, the point it looks at (y up), the size of the
//! output rendered and the properties of the camera itself (its vertical field of view and its
//! lens shift), once a frame. A plain value set by the caller at an input node: the nodes
//! reading it make of it what they like (a camera makes rays of the pose). The grids a function
//! runs over or writes are stated from its size by its shapes: [`pixels`] (one index per pixel,
//! row by row) and [`columns`] (one index per column).
//!
//! The frame's number ([`FRAME`]: which frame this one is, counted from the first, 1) belongs to
//! the view and is set with it from outside, once a frame ([`crate::frames`]); no node counts
//! frames for it. It is a part given on demand: held only where a reader states it reads it
//! ([`Port::reads`]), so the view of a graph none of whose nodes reads it does not change as
//! the frames go by.
//!
//! The view also holds the features requested with it ([`Parts::stated`](field@Parts::stated)):
//! [`LIGHTING`] and [`TEXTURES`] (declared once, in [`crate::featured`], where every part may
//! name them), stated by knobs of the input node giving it (`input view : camera data lighting=1`),
//! each 0 (not requested, as where nothing is said) or 1. They change nothing of its value: a node taking its features from the view
//! ([`crate::featured::by_view`]) is made with those its view holds.
use mr_core::{ApiType, Category, Field, Number, Parts, Port, Region, Stored, Takes, TypePart, Value};

use crate::featured::{LIGHTING, TEXTURES, part};

/// The part of the view given on demand: the frame's number.
pub const FRAME: &str = "frame";

const PARTS: &[TypePart] = &[
    TypePart {
        name: FRAME,
        doc: "which frame this one is, counted from the first (1); 0 where no number was set",
        needs: &[],
    },
    part(LIGHTING),
    part(TEXTURES),
];

/// The features a view can request: the full set, stated by knobs of its input node.
const FEATURES: &[&str] = &[LIGHTING.name, TEXTURES.name];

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
    /// The frame's number ([`FRAME`]), where the value holds it; else 0.
    pub frame: u32,
}

impl View {
    /// The empty value of the type (its stored form read from no words): standing above the
    /// corner of the test world, looking at its middle, an output of no pixels, a field of view
    /// of 60 degrees, no lens shift.
    pub const EMPTY: View = View { eye: [-10.0, 20.0, -10.0], target: [16.0, 4.0, 16.0], w: 0, h: 0, fov: 60.0, shift: 0.0, frame: 0 };

    /// Its stored form: eye, then target, each x y z as `f32` bits, then width and height, then
    /// field of view and shift as `f32` bits.
    pub fn words(&self) -> Vec<u32> {
        let bits = |f: &[f32]| f.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
        [bits(&self.eye), bits(&self.target), vec![self.w, self.h], bits(&[self.fov, self.shift])].concat()
    }

    /// Its stored form holding the frame's number: [`View::words`], then the number.
    pub fn words_numbered(&self) -> Vec<u32> {
        [self.words(), vec![self.frame]].concat()
    }

    /// From its stored form, with or without the frame's number (0 without); no words:
    /// [`View::EMPTY`].
    pub fn of(words: &[u32]) -> View {
        if words.len() < WORDS {
            return View::EMPTY;
        }
        let f = |i: usize| f32::from_bits(words[i]);
        let frame = words.get(WORDS).copied().unwrap_or(0);
        View { eye: [f(0), f(1), f(2)], target: [f(3), f(4), f(5)], w: words[6], h: words[7], fov: f(8), shift: f(9), frame }
    }
}

const TYPES: &[ApiType] = &[ApiType {
    api: "wgsl",
    name: "View",
    decls: "struct View { x: f32, y: f32, z: f32, tx: f32, ty: f32, tz: f32, w: u32, h: u32, fov: f32, shift: f32 }\n",
}];

const NUMBERED_TYPES: &[ApiType] = &[ApiType {
    api: "wgsl",
    name: "ViewNumbered",
    decls: "struct ViewNumbered { x: f32, y: f32, z: f32, tx: f32, ty: f32, tz: f32, w: u32, h: u32, fov: f32, shift: f32, frame: u32 }\n",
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

const NUMBERED_FIELDS: &[Field] = &[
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
    Field { name: "frame", word: 10, number: Number::U32 },
];

/// The words of its stored form.
const WORDS: usize = 10;

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<View>().expect("camera data").words()
}

fn upload_numbered(v: &Value) -> Vec<u32> {
    v.downcast_ref::<View>().expect("camera data").words_numbered()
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
/// the lens shift); in WGSL a `View` with those fields. Where it holds the frame's number
/// ([`FRAME`], asked by `.reads(FRAME)` on a reader's input), eleven words, the number last
/// (field `frame`), in WGSL a `ViewNumbered`.
pub fn port(name: &'static str) -> Port {
    Port { name, ..variant(0) }
}

/// The port of the type holding the parts `held` names (bit 0: [`FRAME`]; the features, bits 1
/// and 2, change nothing of the value).
fn variant(held: u32) -> Port {
    let stored = match held & 1 {
        0 => Stored { types: TYPES, fields: FIELDS, ..Stored::new(WORDS, upload, download) },
        _ => Stored { types: NUMBERED_TYPES, fields: NUMBERED_FIELDS, ..Stored::new(WORDS + 1, upload_numbered, download) },
    };
    Port::of::<View>("view").category(Category::new(
        "camera data",
        "Where a viewer stands, the point it looks at, the size of the output and the lens.",
    )).stored(stored).parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: FEATURES, members: false })
}

/// Outputs of an odd width and height: they have a middle column and a middle row of pixels.
pub const ODD: Region = Region {
    name: "odd",
    ty: std::any::TypeId::of::<View>,
    takes: Takes::Nothing,
    test: |v, _| v.downcast_ref::<View>().is_some_and(|v| v.w % 2 == 1 && v.h % 2 == 1),
};

/// The frame's number is set as the view's field `frame` where its value holds it.
pub fn frame_numbers() -> Vec<crate::FrameNumber> {
    vec![crate::FrameNumber { ty: std::any::TypeId::of::<View>(), part: FRAME, field: "frame" }]
}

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
