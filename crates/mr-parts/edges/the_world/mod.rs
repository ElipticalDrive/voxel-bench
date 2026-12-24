//! The world, as the program around a graph feeds it: one value in three parts, each a member
//! held as a value of its own ([`mr_core::Parts::members`]) and given only where a node reads
//! it: `geometry` (this frame's changes to the cells, [`geometry`]), `materials` (the colours
//! of the materials, and their pictures where textures are read: [`materials`]) and `lighting`
//! (the sky and its light, and its lights: [`lighting`]). A node reads a part as `PART`, a part of
//! a part as `PART.SUB` ([`Port::reads`]).
pub mod geometry;
pub mod lighting;
pub mod materials;

use mr_core::{Category, Parts, Port, TypePart};

/// The world as a whole; never a value of its own (its members are).
pub struct World;

impl mr_core::structure::Holds<materials::Value> for World {}
impl mr_core::structure::Holds<lighting::sky::Lights> for World {}

const PARTS: &[TypePart] = &[
    TypePart { name: "geometry", doc: "this frame's changes to the cells, the whole world first", needs: &[] },
    TypePart { name: "materials", doc: "the materials' colours, and their pictures", needs: &[] },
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

/// The world's generators ([`generators`]), each giving one member part; per part, the one
/// covering most first: the geometry (random cells, growing and shrinking), the colours, the
/// pictures, the sky (a random one before a day's), the lights (a day's sun with a direction
/// and a point light, before the sun alone and a random sun) and the media (of every shape,
/// before one filling all of space). `stated_cells` is for tests planting a world by its knobs,
/// no check's input.
const GENERATORS: &[&str] = &[
    "random_changes",
    "random_materials",
    "random_pictures",
    "random_lights",
    "day_lights",
    "light_mix",
    "day_sunlight",
    "random_sunlight",
    "varied_media",
    "one_medium",
];

/// What a world states of its own: its geometry, its colours ([`materials::Coloured`]), its
/// lights ([`lighting::sky::Lighting`]) and, where they are not made from its colours, its
/// pictures. The rest of its value every world shares ([`world`]).
pub trait Own: materials::Coloured + lighting::sky::Lighting + Sized + 'static {
    /// Its geometry value by value: [`geometry::feed`] of its shape, mostly.
    const GEOMETRY: crate::NewFeed;
    /// Its pictures: by default each material's made from its colour.
    const PICTURES: crate::NewFeed = materials::patterned::feed::<Self>;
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
pub fn world<W: Own>(doc: &'static str, settings: &'static [(&'static str, f64, &'static str)]) -> crate::World {
    crate::World { doc, settings: lighting::lights::day::with_day(settings), port, feed: feed::<W>, small: W::SMALL }
}

/// What its members' values use: the sky lighting, lights of a size their extent, pictures
/// textures (and transparency where one names the share of light let through), media media.
pub fn uses() -> Vec<crate::Uses> {
    vec![lighting::sky::uses(), lighting::lights::uses(), materials::pictures::uses(), lighting::media::uses()]
}

/// Textures are shown as a sheet of the materials' faces ([`materials::sheet`]).
pub fn observers() -> Vec<crate::Observer> {
    materials::observers()
}

pub mod generators;

/// The generators this type supplies, by name, for the library ([`generators`]).
pub fn generators() -> Vec<(&'static str, mr_core::MakeComponent)> {
    vec![
        ("day_lights", mr_core::component_maker(generators::day_lights::component)),
        ("day_sunlight", mr_core::component_maker(generators::day_sunlight::component)),
        ("light_mix", mr_core::component_maker(generators::light_mix::component)),
        ("one_medium", mr_core::component_maker(generators::one_medium::component)),
        ("random_changes", mr_core::component_maker(generators::random_changes::component)),
        ("random_lights", mr_core::component_maker(generators::random_lights::component)),
        ("random_materials", mr_core::component_maker(generators::random_materials::component)),
        ("random_pictures", mr_core::component_maker(generators::random_pictures::component)),
        ("random_sunlight", mr_core::component_maker(generators::random_sunlight::component)),
        ("stated_cells", mr_core::component_maker(generators::stated_cells::component)),
        ("varied_media", mr_core::component_maker(generators::varied_media::component)),
    ]
}
