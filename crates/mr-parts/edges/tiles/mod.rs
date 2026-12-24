//! A set of screen tiles: rectangles of pixels `[x0, x1) x [y0, y1)`, none empty.
use std::sync::Arc;

use mr_core::{ApiType, Category, Field, Number, Port, Stored};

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
    /// Its quarters (halves for a tile one pixel wide or high), none empty: split at the middle,
    /// rounded up, in x and in y.
    pub(crate) fn quarters(&self) -> impl Iterator<Item = Tile> {
        let (xm, ym) = ((self.x0 + self.x1).div_ceil(2), (self.y0 + self.y1).div_ceil(2));
        let t = *self;
        [(t.x0, xm), (xm, t.x1)]
            .into_iter()
            .flat_map(move |(x0, x1)| [(t.y0, ym), (ym, t.y1)].map(|(y0, y1)| Tile { x0, y0, x1, y1 }))
            .filter(|q| q.x0 < q.x1 && q.y0 < q.y1)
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
    let port = Port::of::<Value>(name).category(Category::new(
        "tiles",
        "Rectangles of the frame's points, none empty.",
    )).code("scalar", concat!(module_path!(), "::{at, len, collect}"));
    // The whole frame cut up, and only the tiles still to ask, some of the frame left out.
    port.stored(Stored { types: TYPES, fields: FIELDS, ..Stored::new(4, upload, download) }).generators(&["frame_tiles", "asked_tiles"])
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

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let tiles = words.as_chunks::<4>().0.iter().map(|w| Tile { x0: w[0], y0: w[1], x1: w[2], y1: w[3] }).collect();
    Box::new(Arc::new(tiles) as Value)
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating graphs), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/tiles.rs"));
}
