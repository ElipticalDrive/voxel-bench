//! The reference of directionally localised antialiasing on one finished image, its lumas
//! (0.299 r + 0.587 g + 0.114 b) held exactly ([`exactly`]) over each pixel's 3 x 3 window
//! ([`field::window::square`]: a pixel beyond the frame's edge the edge's own, one past the
//! colours' end black). The second differences of the lumas along the row ((west + east) - 2
//! centre) and along the column ((north + south) - 2 centre), in size, compared as the real
//! numbers they are, so that a tie falls as stated here: where the column's exceeds
//! `threshold` and is at least the row's, the pixel's row is its edge; where the row's exceeds
//! it and the column's, its column; else the pixel stays. Along the edge the window of reach r
//! (the knob's whole part held to 1 ..= 2) gives the 2 r + 1 pixels centred on it, their mean
//! per channel exact by f64 expansions and rounded once ([`field::mean::rounded`]), then the mean
//! of the pixel weighted 16384 - q and that mean weighted q, q = 16384 `strength` (its steps)
//! (`strength` held to 0 ..= 1 in f32, as the knob is stated), rounded once again. Its loss
//! against an f32 technique: only the comparisons of the second differences, which its rounding can
//! turn where the operands lie within rounding steps of each other.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, exactly::{self, Exactly}},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    /// In thousandths, as the lumas are.
    threshold: Exactly,
    /// The half length of the line along the edge.
    reach: i64,
    /// The line's weight of 16384.
    q: i32,
}

impl Node {
    /// The colour of pixel `x`, `y` of `colours` in a frame `size` large.
    fn pixel(&self, colours: &[Rgb], size: [i64; 2], x: i64, y: i64) -> Rgb {
        let l: Vec<Exactly> = field::window::square(colours, size, x, y, 1).into_iter().map(exactly::luma).collect();
        let bend = |a: usize, b: usize| (&(&l[a] + &l[b]) - &l[4].times(2.0)).abs();
        let (along_row, along_column) = (bend(3, 5), bend(1, 7));
        let (r, n) = (self.reach as usize, 2 * self.reach as usize + 1);
        let window = field::window::square(colours, size, x, y, self.reach);
        let c = window[r * n + r];
        let line: Vec<Rgb> = if along_column > self.threshold && along_column >= along_row {
            window[r * n..(r + 1) * n].to_vec()
        } else if along_row > self.threshold && along_row > along_column {
            window.iter().skip(r).step_by(n).copied().collect()
        } else {
            return c;
        };
        let q = self.q;
        Rgb([0, 1, 2].map(|k| {
            let mean = field::mean::rounded(&line.iter().map(|p| (p[k], 1)).collect::<Vec<_>>());
            field::mean::rounded(&[(c[k], 16384 - q), (mean, q)])
        }))
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let out = Field::from_fn(io, |[x, y]| self.pixel(&colours.values, [w as i64, h as i64], x as i64, y as i64));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::DIRECTIONAL_AA.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "reference"), ("effect", "directional")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: directionally localised antialiasing on one image, its lumas and second differences exact, the line's mean and the mix each exact and rounded once.",
            mr_core::node_maker(|k| {
                let step = crate::edges::field::knobs::step(&crate::edges::field::knobs::DIRECTIONAL_AA, "strength");
                let q = mr_core::in_steps(k.get("strength").clamp(0.0, 1.0), step) as i32;
                let reach = i64::from((k.get("reach") as u32).clamp(1, 2));
                Box::new(Node { threshold: Exactly::from(k.get("threshold")).times(1000.0), reach, q })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{component, known};

    #[test]
    fn its_known_answers_hold() {
        for k in known::answers() {
            mr_core::known::run(&component(), &k).unwrap_or_else(|e| panic!("{e}"));
        }
    }
}
