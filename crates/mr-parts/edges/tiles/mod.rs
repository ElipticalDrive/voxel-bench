//! A set of screen tiles: rectangles of pixels `[x0, x1) x [y0, y1)`, none empty.
use std::sync::Arc;

use mr_core::{ApiType, Port, Screen, Stored};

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

/// A port carrying tiles; stored, one `Tile` per item.
pub fn port(name: &'static str) -> Port {
    const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Tile", decls: WGSL }];
    Port::of::<Value>(name).stored(Stored { words: 4, types: TYPES, shared: None, upload, download, grid: None, measure: None })
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let tiles = v.downcast_ref::<Value>().expect("tiles");
    tiles.iter().flat_map(|t| [t.x0, t.y0, t.x1, t.y1]).collect()
}

fn download(words: &[u32], _: Screen, _: Option<mr_core::Value>) -> mr_core::Value {
    let tiles = words.as_chunks::<4>().0.iter().map(|w| Tile { x0: w[0], y0: w[1], x1: w[2], y1: w[3] }).collect();
    Box::new(Arc::new(tiles) as Value)
}

/// The kinds of breach of the contract of tiles.
pub struct Breaches;

impl crate::edges::contract::Kinds for Breaches {
    const NAMES: &'static [&'static str] = &["empty tile"];
}

/// The contract's test: per tile of a set, 0, or 1 when it holds no pixel.
pub fn breaches(tiles: &[Tile]) -> Vec<u32> {
    tiles.iter().map(|t| u32::from(t.x1 <= t.x0 || t.y1 <= t.y0)).collect()
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
