//! Known answers, derived by hand: each tile holds 0, or 1 when it holds no pixel (x1 <= x0 or
//! y1 <= y0).
use std::sync::Arc;

use crate::edges::{
    contract::{self, Breach},
    tiles::{self, Breaches, Tile},
};
use mr_core::Screen;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, tiles: Vec<[u32; 4]>, codes: Vec<u32>) -> Known {
    let tiles: tiles::Value = Arc::new(tiles.into_iter().map(|[x0, y0, x1, y1]| Tile { x0, y0, x1, y1 }).collect());
    let want: contract::Value<Breaches> = Arc::new(codes.into_iter().map(Breach::of).collect());
    Known { name, screen: Screen { w: 4, h: 4 }, frames: vec![Frame { inputs: vec![given(tiles)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        // A 2x2 tile and a 1x4 one: both hold pixels, kept.
        case("tiles with pixels", vec![[0, 0, 2, 2], [3, 0, 4, 4]], vec![0, 0]),
        // No width (x1 = x0), fine, inverted rows (y1 < y0): the first and third are empty.
        case("empty tiles", vec![[1, 0, 1, 2], [0, 0, 1, 1], [0, 3, 2, 2]], vec![1, 0, 1]),
    ]
}
