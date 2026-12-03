//! A set of screen tiles: rectangles of pixels `[x0, x1) x [y0, y1)`, none empty.
use std::sync::Arc;

use mr_core::{ApiType, Field, Number, Port, Stored};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Tile {
    /// Its pixels, one past the last in each direction.
    pub fn size(&self) -> [u32; 2] {
        [self.x1 - self.x0, self.y1 - self.y0]
    }
}

/// What a tiles edge carries: this frame's (or round's) set.
pub type Value = Arc<Vec<Tile>>;

const WGSL: &str = "struct Tile { x0: u32, y0: u32, x1: u32, y1: u32 }\n";

/// A tile's rectangle: `x0 y0` its first pixel, `x1 y1` one past the last.
const FIELDS: &[Field] = &[
    Field { name: "x0", word: 0, number: Number::U32 },
    Field { name: "y0", word: 1, number: Number::U32 },
    Field { name: "x1", word: 2, number: Number::U32 },
    Field { name: "y1", word: 3, number: Number::U32 },
];

/// A port carrying tiles; stored, one `Tile` per item.
/// A port carrying tiles; stored, one `Tile` per item. Scalar code built together reads it with
/// [`at`] and [`len`] and writes it with [`collect`].
pub fn port(name: &'static str) -> Port {
    const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Tile", decls: WGSL }];
    let port = Port::of::<Value>(name).code("scalar", concat!(module_path!(), "::{at, len, collect}"));
    port.stored(Stored { words: 4, types: TYPES, shared: None, upload, download, measure: None, fields: FIELDS })
}

/// The tile at index `i`.
#[inline]
pub fn at(v: &Value, i: usize) -> &Tile {
    &v[i]
}

/// Its number of tiles.
#[inline]
pub fn len(v: &Value) -> usize {
    v.len()
}

/// Tiles emitted: `f` called once per index of `rows` of a grid `extent` wide.
#[inline]
pub fn collect(extent: [u32; 2], rows: [u32; 2], mut f: impl FnMut([u32; 2]) -> Tile) -> Value {
    Arc::new((rows[0]..rows[1]).flat_map(|y| (0..extent[0]).map(move |x| [x, y])).map(&mut f).collect())
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let tiles = v.downcast_ref::<Value>().expect("tiles");
    tiles.iter().flat_map(|t| [t.x0, t.y0, t.x1, t.y1]).collect()
}

fn download(words: &[u32], _: Option<mr_core::Value>) -> mr_core::Value {
    let tiles = words.as_chunks::<4>().0.iter().map(|w| Tile { x0: w[0], y0: w[1], x1: w[2], y1: w[3] }).collect();
    Box::new(Arc::new(tiles) as Value)
}
