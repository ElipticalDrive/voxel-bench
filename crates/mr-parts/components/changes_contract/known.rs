//! Known answers, derived by hand: each item holds 0, or 1 when its cell appeared earlier in
//! the same frame's set.
use std::sync::Arc;

use crate::edges::{
    contract::{self, Breach},
    world_changes::{self, Breaches, Change},
};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Screen;

fn frame(changes: Vec<([i32; 3], u16)>, codes: Vec<u32>) -> Frame {
    let changes: world_changes::Value = Arc::new(changes.into_iter().map(|(cell, material)| Change { cell, material }).collect());
    let want: contract::Value<Breaches> = Arc::new(codes.into_iter().map(Breach::of).collect());
    Frame { inputs: vec![given(changes)], expect: vec![Some(Expect::stored(want))] }
}

pub fn answers() -> Vec<Known> {
    let screen = Screen { w: 1, h: 1 };
    vec![
        // Three distinct cells (one cleared): all kept. Next frame the same cell again, once:
        // a frame's set is judged alone, so kept.
        Known { name: "distinct cells", screen, frames: vec![frame(vec![([0, 0, 0], 1), ([1, 0, 0], 0), ([0, 1, 0], 7)], vec![0, 0, 0]), frame(vec![([0, 0, 0], 2)], vec![0])] },
        // The first cell set twice (third item) and the second cleared twice (fourth): the
        // later item of each pair breaches, its first appearance does not.
        Known { name: "repeated cells", screen, frames: vec![frame(vec![([0, 0, 0], 1), ([5, -2, 3], 0), ([0, 0, 0], 2), ([5, -2, 3], 0)], vec![0, 0, 1, 1])] },
    ]
}
