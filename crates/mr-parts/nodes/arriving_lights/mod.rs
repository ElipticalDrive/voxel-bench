//! The light arriving at any point of a surface from other surfaces and past them from the sky, one
//! bounce of it. Its definition: along a direction drawn per pixel and frame into the side the
//! surface looks to, up to a reach, the light the surface met there gives back (its material's
//! colour times the
//! sky's light on its side plus, per light, its strength there times max(0, n . toward) times the
//! share of it seen from there), the sky where nothing is met. The shares are asked of another node
//! (`edges::light_share`), so any technique finding shares goes with it.
//!
//! Its components share their inputs ([`ports`]), their functions ([`functions`]), what a point's
//! light is found from ([`Around`]) and the run ([`run`]).
use crate::edges::{
    arriving_light::{self, Arriving},
    camera_data,
    light_share::{self, COLOUR},
    ray_query::{self, Asked, Finds, Hit, MeshTextured, Oriented, Placed, RayQuery},
    the_world::{self, lighting::{lights, sky::{self, Lights}}, materials::{self, Kept, pictures}},
};
use crate::featured::{COLOURED_SHADOWS, MESH_TEXTURES};
use mr_core::{Access, Domain, FnDecl, Io, Members, MetaField, Out, Port, Ray, Read, Write};

mr_core::node_type! {
    ArrivingLights: "The light arriving at any point of a surface from other surfaces, one bounce: what the surface met along a direction drawn per pixel and frame gives back, the sky where nothing is met.";
    takes {
        view: camera_data::View,
        materials: materials::Value,
        sky: sky::Lights,
        lights: lights::Value,
        query: ray_query::Value,
        share: light_share::Value,
    }
    may_take { pictures: pictures::Value }
    gives { arriving: arriving_light::Value }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type, in this order: the view, the materials' colours, the
/// sky's light, the lights, the query (its hits holding their orientation, and with textures on
/// meshes their place in the texture map), the shares (per colour with coloured shadows) and the
/// pictures.
pub(crate) fn ports() -> Vec<Port> {
    vec![
        camera_data::port("view"),
        the_world::port("materials").reads("materials.colours"),
        sky::lit::port("sky"),
        lights::reading("lights"),
        ray_query::port("query").reads(ray_query::ORIENTATION).reads_with(ray_query::MAPPED, MESH_TEXTURES),
        light_share::port("share").reads_with(COLOUR, COLOURED_SHADOWS),
        materials::pictures_port(),
    ]
}

/// The inputs of [`ports`] called, and the pictures'.
pub(crate) const QUERY: usize = 4;
pub(crate) const SHARE: usize = 5;
pub(crate) const PICTURES: usize = 6;

/// The output of a component of this type: what its shares support (a light's extent, say), the
/// light brought does too.
pub(crate) fn arriving() -> Port {
    arriving_light::port("arriving").carries("share")
}

/// The functions of a component drawing anew each frame, in `apis`: `advance`, once a frame,
/// writing its state, and the open function `arriving`, reading it and [`ports`].
pub(crate) fn functions(apis: Vec<&'static str>) -> Vec<FnDecl> {
    let own = [(1, Access::AtAny), (2, Access::AtAny), (3, Access::AtAny), (QUERY, Access::Calls), (SHARE, Access::Calls), (PICTURES, Access::AtAny)];
    let arriving = FnDecl {
        reads: [Read::State].into_iter().chain(own.map(|(input, how)| Read::Input { input, how })).collect(),
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: apis.clone(),
        ..FnDecl::new("arriving", Domain::Open)
    };
    vec![FnDecl { reads: vec![Read::State], writes: vec![Write::State], apis, ..FnDecl::new("advance", Domain::Once) }, arriving]
}

/// What the light at a point is found from: the world's materials, sky and lights, the query
/// between surfaces, the shares of the lights and, as the features `F` say, the pictures.
pub struct Around<Q, L, F> {
    pub list: materials::Value,
    pub sky: Lights,
    pub lights: lights::Value,
    pub query: Q,
    pub share: L,
    pub features: F,
    pub pictures: Kept,
}

impl<Q: Finds, L, F: Members> Around<Q, L, F> {
    /// What `ray` meets up to `reach`, holding its orientation, on the side the ray came from, and
    /// with textures on meshes its place in the texture map.
    #[inline]
    pub fn met(&self, ray: &Ray, reach: f32) -> Option<Hit<Placed>> {
        if self.features.holds::<MeshTextured>() {
            RayQuery::<Placed>::cast(&self.query, ray, reach)
        } else {
            RayQuery::<Oriented>::cast(&self.query, ray, reach).map(|h| h.to())
        }
    }
}

/// The run of the function `arriving` of a node made with the features `f`: what `arriving` (its
/// element function) makes of the inputs [`ports`], handed over on output
/// `port` as its dynamic form.
pub fn run<F: Members, S: Arriving + Send + Sync + 'static>(
    io: &mut Io, port: usize, f: F,
    arriving: impl Fn(&materials::Value, &Lights, &lights::Value, Asked, light_share::Value, Kept) -> S,
) {
    let pictures = Kept::read(io, &f, PICTURES);
    let share = io.input::<light_share::Value>(SHARE).clone();
    let made = arriving(io.input(1), io.input(2), io.input(3), ray_query::input(io, QUERY), share, pictures);
    arriving_light::put(io, port, made);
}
