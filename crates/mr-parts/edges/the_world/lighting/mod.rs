//! The world's lighting, a part of the world ([`super`]) whose own parts are members: `sky`
//! (the sky's colour and its light on a face by the side it faces, [`sky`]) and `sun` (one far
//! light, [`sunlight`]).
pub mod lights;
pub mod sky;
pub mod sunlight;

use mr_core::{Category, Parts, Port, TypePart};

/// The lighting as a whole; never a value of its own (its members are).
pub struct Lighting;

const PARTS: &[TypePart] = &[
    TypePart { name: "sky", doc: "the sky's colour and its light on a face by the side it faces", needs: &[] },
    TypePart { name: "sun", doc: "one far light: the direction toward it and its strength", needs: &[] },
];

fn variant(held: u32) -> Port {
    match held {
        1 => sky::port(""),
        2 => sunlight::port(""),
        _ => Port::of::<Lighting>("").category(Category::new("world lighting", "The sky and its light, and the sun.")),
    }
}

/// The lighting as the world's member: a type of members.
pub fn members() -> Port {
    variant(0).parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: &[], members: true })
}

/// The lighting of a world stating `W` of its own, as its members' values: its sky
/// ([`sky::feed`]) and its sun, by the world's day ([`sunlight::day::feed`]).
pub fn member<W: super::Own>(path: &str) -> Option<crate::NewFeed> {
    let sky = |p: &str| crate::feed::leaf(p, sky::feed::<W>);
    crate::feed::member(path, PARTS, &[sky, |p| crate::feed::leaf(p, sunlight::day::feed)])
}
