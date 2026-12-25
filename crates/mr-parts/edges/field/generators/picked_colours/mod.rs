//! A generator of fields of colour for the checks of components: patterns of 8 by 8 pixels
//! picked by hand below, side by side over the grid of the camera data's pixels, one after
//! another in their order, row by row of patterns. `seed` chooses where in their list the first
//! starts.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use crate::picked::{self, places, which};
use mr_core::{Component, Domain, DynNode, Extent, FnDecl, Io, Out, Write, check::Sampling};

/// The pixels a pattern is wide and high.
const SIDE: u32 = 8;

/// A pattern: the colour of its pixel (column, row).
type Pattern = fn(u32, u32) -> [f32; 3];

/// The patterns, each with why it is there. Every channel lies in [0, 4).
fn patterns() -> picked::Cases<Pattern> {
    vec![
        ("flat black", |_, _| [0.0; 3]),
        ("flat full white", |_, _| [1.0; 3]),
        ("an edge along a column, black to full white", |x, _| [if x < SIDE / 2 { 0.0 } else { 1.0 }; 3]),
        ("one bright pixel alone", |x, y| [if (x, y) == (3, 4) { 4f32.next_down() } else { 0.0 }; 3]),
        ("a ramp from black to two", |x, y| [(y * SIDE + x) as f32 / 31.5; 3]),
        ("a checker of single pixels", |x, y| [((x + y) % 2) as f32; 3]),
        ("flat, twice full white", |_, _| [2.0; 3]),
        ("an edge along a diagonal, between two colours", |x, y| if x > y { [0.9, 0.2, 0.1] } else { [0.1, 0.3, 0.8] }),
        ("flat, just below four", |_, _| [4f32.next_down(); 3]),
        ("one channel alone", |_, _| [0.0, 0.7, 0.0]),
        ("neighbours a last bit apart, about full white", |x, _| [if x % 2 == 0 { 1.0 } else { 1f32.next_up() }; 3]),
    ]
}

/// The pattern pixel `px` of a grid `w` wide shows, and its pixel of it.
fn place([x, y]: [u32; 2], w: u32, seed: u32, n: usize) -> (usize, [u32; 2]) {
    // A row goes on where the whole patterns of the one before end, a cut one counting for none.
    let before = y / SIDE * (w / SIDE).max(1) + x / SIDE;
    // The places of a check, round and round, each seed from its own: a frame shows them all.
    let start = u64::from(seed.wrapping_sub(1)) * Sampling::FRAMES as u64;
    let at = (start + u64::from(before)) % places() as u64;
    (which(1, at as u32, n), [x % SIDE, y % SIDE])
}

struct Node {
    patterns: picked::Cases<Pattern>,
    seed: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let w = io.extent[0];
        let out = Field::from_fn(io, |px| {
            let (k, [x, y]) = place(px, w, self.seed, self.patterns.len());
            Rgb(self.patterns[k].1(x, y))
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::view_colours::ViewColours<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![picked::seed()],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 0, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Fields of colours in patterns picked by hand, side by side.",
            mr_core::node_maker(|k| Box::new(Node { patterns: patterns(), seed: k.get("seed") as u32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of the size the generators of views give holds every pattern whole, whatever the
    /// seed; every channel lies in [0, 4).
    #[test]
    fn one_frame_holds_every_pattern_whole() {
        let all = patterns();
        picked::holds(&all);
        for seed in 1..=12 {
            let mut pixels = vec![0; all.len()];
            for y in 0..31 / SIDE * SIDE {
                for x in 0..33 / SIDE * SIDE {
                    pixels[place([x, y], 33, seed, all.len()).0] += 1;
                }
            }
            assert!(pixels.iter().all(|&n| n >= SIDE * SIDE), "seed {seed}: {pixels:?}");
        }
        for (why, pattern) in &all {
            let channels = (0..SIDE * SIDE).flat_map(|i| pattern(i % SIDE, i / SIDE));
            assert!(channels.into_iter().all(|c| (0.0..4.0).contains(&c)), "{why}");
        }
    }
}
