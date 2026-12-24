//! The reference of a view's hits given with half of them cast: the ideal, the hits cast at
//! every pixel. Its input holds them, so it gives each pixel its hit of the input, those of the
//! pixels of odd x + y too, which only a reference may read: a technique takes them as not cast.
mod known;

use crate::edges::ray_query::{Held, Hit, laid};
use crate::nodes::hits_filled::filler;
use mr_core::{Access, Component};

/// The hit cast at pixel `px` of a `screen`, of its hits `hits`.
fn kept(hits: &laid::HitField, px: [u32; 2], screen: [u32; 2]) -> Hit<Held> {
    hits.get((px[1] * screen[0] + px[0]) as usize)
}

pub type Is<'s> = crate::nodes::hits_filled::HitsFilled<'s>;

pub fn component() -> Component {
    Component {
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..filler(
            "Reference: the hit cast at each pixel, those a technique takes as not cast too.",
            Access::AtOwn,
            vec!["scalar"],
            kept,
        )
    }
}
