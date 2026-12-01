//! A size: a width and a height, once a frame, such as that of the frame a caller asks for. A
//! plain value, set by the caller at an input node; the grids a function runs over or writes
//! are stated from it by its shapes: [`pixels`] (one index per pixel, row by row) and
//! [`columns`] (one index per column).
use mr_core::{ApiType, Field, Number, Port, Stored, Value};

/// What a size edge carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}

impl Size {
    /// Its stored form: width, then height.
    pub fn words(&self) -> Vec<u32> {
        vec![self.w, self.h]
    }

    /// From its stored form; no words: the empty size, 0 by 0.
    pub fn of(words: &[u32]) -> Size {
        match words {
            [w, h, ..] => Size { w: *w, h: *h },
            _ => Size::default(),
        }
    }

    /// Its width and height as one pair, as a grid's extent is given.
    pub fn of_extent([w, h]: [u32; 2]) -> Size {
        Size { w, h }
    }

    pub fn pixels(self) -> usize {
        self.w as usize * self.h as usize
    }
}

/// The grid of one index per pixel of a size, row by row from the top left.
pub fn pixels(words: &[u32]) -> [u32; 2] {
    let s = Size::of(words);
    [s.w, s.h]
}

/// The grid of one index per column of a size.
pub fn columns(words: &[u32]) -> [u32; 2] {
    [Size::of(words).w, 1]
}

const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Size", decls: "alias Size = vec2<u32>;\n" }];

const FIELDS: &[Field] = &[Field { name: "w", word: 0, number: Number::U32 }, Field { name: "h", word: 1, number: Number::U32 }];

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Size>().expect("a size").words()
}

fn download(words: &[u32], _: Option<Value>) -> Value {
    Box::new(Size::of(words))
}

/// The command line and a window give a frame's size as a size.
pub fn dimensions() -> Vec<crate::Dimensions> {
    vec![crate::Dimensions { ty: std::any::TypeId::of::<Size>(), words: |w, h| Size { w, h }.words() }]
}

/// A port carrying a size: one element of two words (fields `w h`); in WGSL a `Size`, a
/// `vec2<u32>`.
pub fn port(name: &'static str) -> Port {
    Port::of::<Size>(name).stored(Stored { words: 2, types: TYPES, shared: None, upload, download, measure: None, fields: FIELDS })
}
