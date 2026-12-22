//! The world's lighting, a part of the world ([`super`]) whose own parts are members: `sky`
//! (the sky's colour and its light on a face by the side it faces, [`sky`]) and `lights` (a list of
//! lights: points, directions and areas, [`lights`]) and `media` (a list of media: boxes of
//! space filled with matter taking light away and scattering it, [`media`]).
pub mod lights;
pub mod media;
pub mod sky;

use mr_core::{Category, Parts, Port, TypePart};

/// The lighting as a whole; never a value of its own (its members are).
pub(crate) struct Lighting;

const PARTS: &[TypePart] = &[
    TypePart { name: "sky", doc: "the sky's colour and its light on a face by the side it faces", needs: &[] },
    TypePart { name: "lights", doc: "a list of lights: points, directions and areas", needs: &[] },
    TypePart { name: "media", doc: "a list of media: boxes of space filled with matter taking light away and scattering it", needs: &[] },
];

fn variant(held: u32) -> Port {
    match held {
        1 => sky::port(""),
        2 => lights::port(""),
        4 => media::port(""),
        _ => Port::of::<Lighting>("").category(Category::new("world lighting", "The sky and its light, and a list of lights.")),
    }
}

/// The lighting as the world's member: a type of members.
pub fn members() -> Port {
    variant(0).parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: &[], members: true, input_knobs: &[] })
}

/// The lighting of a world stating `W` of its own, as its members' values: its sky
/// ([`sky::feed`]), its lights, the sun of the world's day and what it states beside it
/// ([`lights::feed`]), and its media ([`media::feed`]).
pub fn member<W: super::Own>(path: &str) -> Option<crate::NewFeed> {
    let lights = |p: &str| crate::feed::leaf(p, lights::feed::<W>);
    let sky = |p: &str| crate::feed::leaf(p, sky::feed::<W>);
    let media = |p: &str| crate::feed::leaf(p, media::feed::<W>);
    crate::feed::member(path, PARTS, &[sky, lights, media])
}
