//! The share of each of a world's lights seen from any point: how much of it nothing in between
//! stops. Its definition: the share of rays from the point towards the light (across its extent: a
//! direction light's angular size, an area light's edges, a point's none) meeting nothing before
//! it (`lights::reach`), a ray through surfaces letting light through bringing the product of the
//! shares they let through. It takes the view, its hits and its camera for techniques working once
//! a frame on what is seen (a map fitted to it); one casting its rays where it is asked reads none
//! of them, and what no function reads is not made for it.
//!
//! Its components casting rays share their inputs ([`ports`], [`ports_through`]), the function's
//! reads ([`function`]), what a point's share is found from ([`Around`]) and the rays towards a light
//! ([`panes`]); the references the same as plainly as it is stated ([`exact`]).
pub mod exact;
pub mod panes;

pub(crate) use panes::seen_wgsl;

use crate::edges::{
    camera, camera_data, field,
    light_share,
    ray_query::{self, Finds, Full, Hit, laid, panes::{Lets, Panes, Passes, on}},
    the_world::{
        lighting::lights::{self, Light},
        materials::{self, Kept, pictures, transmission::{self, Transparent}},
    },
};
use crate::featured::{COLOURED_SHADOWS, TRANSPARENCY};
use mr_core::{Access, Domain, FnDecl, Io, Members, MetaField, Out, Port, Read, Write};

mr_core::node_type! {
    LightShares: "The share of each of the world's lights seen from any point: of the rays from it towards the light, across its extent, what nothing in between stops.";
    takes {
        hits: laid::Value,
        view: camera_data::View,
        camera: camera::Value,
        lights: lights::Value,
        query: ray_query::Value,
    }
    may_take {
        pictures: pictures::Value,
        transmission: transmission::Value,
    }
    same { [hits, query] }
    gives { share: light_share::Value }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type taking no transparency, in this order; the lights read
/// by `lights` (a port of [`lights::reading`] or [`lights::across`]).
pub(crate) fn ports(lights: Port) -> Vec<Port> {
    vec![field::parted::<ray_query::Hits>("hits"), camera_data::port("view"), camera::port("camera"), lights, ray_query::port("query")]
}

/// The inputs of a component going on through surfaces letting light through: [`ports`], the lights
/// read across their extent, the query read as one whose hits hold their orientation and where the
/// ray leaves them with transparency; after them the pictures refining what a surface lets through
/// and the light let through, which with coloured shadows is followed per colour.
pub(crate) fn ports_through() -> Vec<Port> {
    let mut inputs = ports(lights::across("lights"));
    let query = inputs.pop().expect("the query, last");
    inputs.push(query.reads_with(ray_query::ORIENTATION, TRANSPARENCY).reads_with(ray_query::EXIT, TRANSPARENCY));
    inputs.push(materials::pictures_port());
    inputs.push(transmission::reading("transmission").reads_with("materials.transmission", COLOURED_SHADOWS));
    inputs
}

/// The inputs of [`ports_through`] its function reads.
const LIGHTS: usize = 3;
const QUERY: usize = 4;
const PICTURES: usize = 5;
const TRANSMISSION: usize = 6;

/// The open function `share` of a component taking [`ports`], in `apis`: what it reads.
pub(crate) fn function(apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: LIGHTS, how: Access::AtAny }, Read::Input { input: QUERY, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis,
        ..FnDecl::new("share", Domain::Open)
    }
}

/// [`function`] of a component taking [`ports_through`].
pub(crate) fn function_through(apis: Vec<&'static str>) -> FnDecl {
    let mut f = function(apis);
    f.reads.extend([PICTURES, TRANSMISSION].map(|input| Read::Input { input, how: Access::AtAny }));
    f
}

/// What a point's share is found from: the world's lights, the query between a point and each and,
/// as the features `F` say, what its rays go on through.
pub struct Around<Q, F> {
    lights: lights::Value,
    pub query: Q,
    pub features: F,
    pictures: Kept,
    transmission: Option<transmission::Value>,
    layers: u32,
    /// How far a light with a direction alone reaches ([`lights::far`]).
    pub far: f32,
}

impl<Q: Finds, F: Members> Around<Q, F> {
    /// Of the inputs of [`ports_through`] its function reads, those existing only with a feature
    /// given with it; its rays meeting at most `layers` surfaces and going as `far` as its lights
    /// reach.
    #[inline]
    pub fn of(
        lights: &lights::Value, query: Q, features: F, pictures: Kept, transmission: Option<&transmission::Value>, (layers, far): (u32, f32),
    ) -> Around<Q, F> {
        Around { lights: lights.clone(), query, features, pictures, transmission: transmission.cloned(), layers, far }
    }

    /// Light `which` of the world's list; past it, none.
    #[inline]
    pub fn light(&self, which: usize) -> Option<Light> {
        self.lights.get(which).copied()
    }

    /// What its rays go on through: only with transparency.
    #[inline]
    pub fn panes(&self) -> Option<Panes<'_, Q, impl Passes>> {
        if !self.features.holds::<Transparent>() {
            return None;
        }
        let (list, pics) = (self.transmission.as_ref()?, self.pictures.seen().textures());
        let share = move |h: &Hit<Full>| transmission::share(list, pics, h.material, || on(h));
        Some(Panes::new(&self.query, self.layers, Lets { share, clear: |material| transmission::number(list, material) > 0.0 }))
    }
}

/// The run of a node made with the features `f`: what `share` (its element function) makes of the
/// inputs [`ports_through`], handed over as its dynamic form.
pub fn run<F: Members, S: light_share::Shares + Send + Sync + 'static>(
    io: &mut Io, f: F, share: impl Fn(&lights::Value, ray_query::Asked, Kept, Option<&transmission::Value>) -> S,
) {
    run_into(io, 0, f, share);
}

/// [`run`], handed over on the output `port`.
pub fn run_into<F: Members, S: light_share::Shares + Send + Sync + 'static>(
    io: &mut Io, port: usize, f: F, share: impl Fn(&lights::Value, ray_query::Asked, Kept, Option<&transmission::Value>) -> S,
) {
    let query = ray_query::input(io, QUERY);
    let pictures = Kept::read(io, &f, PICTURES);
    let transmission = f.holds::<Transparent>().then(|| io.input_if::<transmission::Value>(TRANSMISSION)).flatten();
    let made = share(io.input(LIGHTS), query, pictures, transmission);
    light_share::put(io, port, made);
}
