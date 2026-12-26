//! The world, as the program around a structure feeds it: one value in three parts, each a member
//! held as a value of its own ([`mr_core::Parts::members`]) and given only where a node reads
//! it: `geometry` (this frame's changes to the cells, [`geometry`]), `materials` (the colours
//! of the materials, their pictures where textures are read, and the light they let through where
//! transparency is: [`materials`]) and `lighting` (the sky and its light, and its lights:
//! [`lighting`]). A node reads a part as `PART`, a part of
//! a part as `PART.SUB` ([`Port::reads`]).
pub mod geometry;
pub mod lighting;
pub mod materials;

use mr_core::{Category, Parts, Port, TypePart};

/// The world as a whole; never a value of its own (its members are).
pub struct World;

impl mr_core::structure::Holds<geometry::Value> for World {}
impl mr_core::structure::Holds<materials::Value> for World {}
impl mr_core::structure::Holds<materials::pictures::Value> for World {}
impl mr_core::structure::Holds<materials::transmission::Value> for World {}
impl mr_core::structure::Holds<lighting::sky::Lights> for World {}
impl mr_core::structure::Holds<lighting::lights::Value> for World {}
impl mr_core::structure::Holds<lighting::media::Value> for World {}

const PARTS: &[TypePart] = &[
    TypePart { name: "geometry", doc: "this frame's changes to the cells, what is held first", needs: &[] },
    TypePart { name: "materials", doc: "the materials' colours, their pictures and the light they let through", needs: &[] },
    TypePart { name: "lighting", doc: "the sky and its light, and the lights", needs: &[] },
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
/// ([`Port::gives`]); its input node's knobs are the day it is shown at
/// ([`lighting::lights::day::INPUT_KNOBS`]).
pub fn port(name: &'static str) -> Port {
    Port { name, ..variant(0) }.parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: &[], members: true, input_knobs: lighting::lights::day::INPUT_KNOBS }).generators(GENERATORS)
}

/// The world's generators ([`generators`]), each giving one member part; per part, its cases
/// picked by hand first: the geometry (picked scripts, random cells growing and shrinking, a
/// world held in part, its parts arriving and leaving), the colours, the pictures, the light let
/// through, the sky (picked, random, a day's), the lights (a day's sun with a direction and a
/// point light, before the sun alone and a random direction light) and the media (of every
/// shape, before one filling all of space). `stated_cells` is for tests planting a world by its
/// knobs, no check's input.
const GENERATORS: &[&str] = &[
    "picked_changes",
    "random_changes",
    "passing_cells",
    "picked_materials",
    "random_materials",
    "picked_pictures",
    "random_pictures",
    "picked_transmission",
    "random_transmission",
    "picked_sky",
    "random_lights",
    "day_lights",
    "light_mix",
    "day_light",
    "random_direction_light",
    "varied_media",
    "one_medium",
];

/// What a world states of its own: its geometry, its colours ([`materials::Coloured`]), its
/// lights ([`lighting::sky::Lighting`]) and, where they are not made from its colours, its
/// pictures. The rest of its value every world shares ([`world`]).
pub trait Own: materials::Coloured + lighting::sky::Lighting + Sized + 'static {
    /// Its geometry value by value: [`geometry::feed`] of its shape, mostly.
    const GEOMETRY: crate::NewFeed;
    /// Its pictures: by default none of its own, each material's made from its colour
    /// ([`materials::patterned`]), given where a view asks for them and used by no feature.
    const PICTURES: Option<crate::NewFeed> = None;
    /// The share of light materials 1, 2, ... let through ([`materials::transmission`]): by
    /// default none, every material opaque.
    const TRANSMISSION: &'static [f32] = &[];
    /// Its media ([`lighting::media`]): by default none.
    const MEDIA: &'static [lighting::media::Medium] = &[];
    /// Its settings for a test running it whole at a small size ([`crate::World::small`]): by
    /// default none, its defaults small already.
    const SMALL: &'static [(&'static str, f64)] = &[];

    /// The lights it states beside the day's sun at its value number `value` (0 the first
    /// value it is fed): by default none.
    fn beside(_value: u32) -> Vec<lighting::lights::Light> {
        vec![]
    }
}

/// The value of a world stating `W` of its own, as its members' values ([`crate::World::feed`]).
pub fn feed<W: Own>(path: &str) -> Option<crate::NewFeed> {
    let geometry = |p: &str| crate::feed::leaf(p, W::GEOMETRY);
    crate::feed::member(path, PARTS, &[geometry, materials::member::<W>, lighting::member::<W>])
}

/// The world stating `W` of its own, the settings `settings` and the doc `doc`: its settings
/// followed by its sun's size ([`lighting::lights::day::size_knob`]), its value of this type.
pub fn world<W: Own>(doc: &'static str, settings: &'static [mr_core::KnobDecl]) -> crate::World {
    let repeats: &[&str] = if W::PICTURES.is_none() { &["materials.pictures"] } else { &[] };
    crate::World { doc, settings: lighting::lights::day::with_day(settings), port, feed: feed::<W>, repeats, small: W::SMALL }
}

/// What its members' values use: the sky lighting, lights of a size their extent, pictures
/// textures (fractional coordinates where a face's corners do not cover its picture once, and transparency where one refines the light let through), a material letting light
/// through transparency, media media.
pub fn uses() -> Vec<crate::Uses> {
    vec![lighting::sky::uses(), lighting::lights::uses(), materials::pictures::uses(), materials::transmission::uses(), lighting::media::uses()]
}

/// What lies between two values of its changes to the cells ([`geometry::between`]).
pub fn between() -> Vec<crate::Between> {
    vec![geometry::between()]
}

/// Textures are shown as a sheet of the materials' faces ([`materials::sheet`]).
pub fn observers() -> Vec<crate::Observer> {
    materials::observers()
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/the_world.rs"));
}

