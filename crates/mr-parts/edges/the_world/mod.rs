//! The world, as the program around a graph feeds it: one value in three parts, each a member
//! held as a value of its own ([`mr_core::Parts::members`]) and given only where a node reads
//! it: `geometry` (this frame's changes to the cells, [`geometry`]), `materials` (the colours
//! of the materials, and their pictures where textures are read: [`materials`]) and `lighting`
//! (the sky and its light, and the sun: [`lighting`]). A node reads a part as `PART`, a part of
//! a part as `PART.SUB` ([`Port::reads`]).
pub mod geometry;
pub mod lighting;
pub mod materials;

use mr_core::{Category, Parts, Port, TypePart};

/// The world as a whole; never a value of its own (its members are).
pub struct World;

const PARTS: &[TypePart] = &[
    TypePart { name: "geometry", doc: "this frame's changes to the cells, the whole world first", needs: &[] },
    TypePart { name: "materials", doc: "the materials' colours, and their pictures", needs: &[] },
    TypePart { name: "lighting", doc: "the sky and its light, and the sun", needs: &[] },
];

fn variant(held: u32) -> Port {
    match held {
        1 => geometry::port(""),
        2 => materials::members(),
        4 => lighting::members(),
        _ => Port::of::<World>("").category(Category::new(
            "world",
            "The world: its geometry, its materials and its lighting, each part given where it is read.",
        )),
    }
}

/// A port carrying the world, holding the parts its node reads ([`Port::reads`]) or gives
/// ([`Port::gives`]).
pub fn port(name: &'static str) -> Port {
    Port { name, ..variant(0) }.parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: &[], members: true })
}

/// Textures are shown as a sheet of the materials' faces ([`materials::sheet`]).
pub fn observers() -> Vec<crate::Observer> {
    materials::observers()
}
