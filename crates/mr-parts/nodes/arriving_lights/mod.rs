//! The light arriving at any point of a surface from other surfaces and past them from the sky, one
//! bounce of it. Its definition: along a direction drawn per pixel and frame into the side the
//! surface looks to, as densely as the cosine of its angle to the orientation ([`drawn`]), up to a
//! reach, the light the surface met there gives back (its material's colour times the sky's light
//! on its side plus, per light, its strength there times max(0, n . toward) times the share of it
//! seen from there), the sky where nothing is met. Where surfaces let light through (the feature
//! `transparency`) the light coming back is what the eye would see along that way: what each met
//! gives back times the share it stops, and what comes from behind it times the share it lets
//! through, per colour. The shares are asked of another node (`edges::light_share`), so any
//! technique finding shares goes with it.
//!
//! Its components share their inputs ([`ports`]), their functions ([`functions`]), what a point's
//! light is found from ([`Around`]) and the run ([`run`]).
use crate::edges::{
    arriving_light::{self, Arriving},
    camera_data,
    light_share::{self, COLOUR},
    medium_stretch::Gathered,
    ray_query::{self, Asked, Behind, Exiting, Finds, Full, Hit, MeshTextured, Oriented, Placed, RayQuery, Set, panes::{Lets, Panes, Passes, Way, on}},
    the_world::{self, lighting::{lights, sky::{self, Lights, direct}}, materials::{self, Kept, pictures, transmission::{self, Transparent}}},
};
use crate::directions;
use crate::featured::{COLOURED_SHADOWS, MESH_TEXTURES, TRANSPARENCY};
use crate::image::Rgb;
use crate::random::hash;
use mr_core::{Access, Domain, FnDecl, Io, Members, MetaField, Out, Port, Ray, Read, Write};

/// The direction off a surface oriented `n` drawn for pixel `px` in frame `frame` by `seed`, one
/// long: as dense as the cosine of its angle to n, so that the mean of the light along many is the
/// light arriving; over the whole sphere evenly where there is no orientation. A place (x, y) even
/// on the unit disc ([`direct::place`]), r from its centre, is lifted to the sphere's point
/// (2 x sqrt(1 - r^2), 2 y sqrt(1 - r^2), 1 - 2 r^2), as even there, and that turned about n
/// ([`directions::turned`]): no step but a root and a quotient is one devices round apart.
#[inline]
pub(crate) fn drawn(seed: u32, px: [u32; 2], frame: u32, n: [f32; 3]) -> [f32; 3] {
    let [x, y] = direct::place(px, hash(seed ^ hash(frame)));
    // Whole numbers below 2^23, so each step but the root and the product with it is exact.
    let (half, r2) = (direct::HALF as f32, (x * x + y * y) as f32);
    let up = 2.0 * (half * half - r2).sqrt() / (half * half);
    directions::turned(n, [x as f32 * up, y as f32 * up, 1.0 - 2.0 * r2 / (half * half)])
}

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
    may_take {
        pictures: pictures::Value,
        transmission: transmission::Value,
    }
    gives { arriving: arriving_light::Value }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type, in this order: the view, the materials' colours, the
/// sky's light, the lights, the query (its hits holding their orientation, and with textures on
/// meshes their place in the texture map, with transparency where the ray leaves them), the shares
/// (per colour with coloured shadows), the pictures and the light the materials let through.
pub(crate) fn ports() -> Vec<Port> {
    vec![
        camera_data::port("view"),
        the_world::port("materials").reads("materials.colours"),
        sky::lit::port("sky"),
        lights::reading("lights"),
        ray_query::port("query").reads(ray_query::ORIENTATION).reads_with(ray_query::MAPPED, MESH_TEXTURES).reads_with(ray_query::EXIT, TRANSPARENCY),
        light_share::port("share").reads_with(COLOUR, COLOURED_SHADOWS),
        materials::pictures_port(),
        transmission::reading("transmission"),
    ]
}

/// The inputs of [`ports`] called, the pictures' and the light's let through.
pub(crate) const QUERY: usize = 4;
pub(crate) const SHARE: usize = 5;
pub(crate) const PICTURES: usize = 6;
const TRANSMISSION: usize = 7;

/// The output of a component of this type: what its shares support (a light's extent, say), the
/// light brought does too.
pub(crate) fn arriving() -> Port {
    arriving_light::port("arriving").carries("share")
}

/// The functions of a component drawing anew each frame, in `apis`: `advance`, once a frame,
/// writing its state, and the open function `arriving`, reading it and [`ports`].
pub(crate) fn functions(apis: Vec<&'static str>) -> Vec<FnDecl> {
    let own = [(1, Access::AtAny), (2, Access::AtAny), (3, Access::AtAny), (QUERY, Access::Calls), (SHARE, Access::Calls), (PICTURES, Access::AtAny), (TRANSMISSION, Access::AtAny)];
    let arriving = FnDecl {
        reads: [Read::State].into_iter().chain(own.map(|(input, how)| Read::Input { input, how })).collect(),
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: apis.clone(),
        ..FnDecl::new("arriving", Domain::Open)
    };
    vec![FnDecl { reads: vec![Read::State], writes: vec![Write::State], apis, ..FnDecl::new("advance", Domain::Once) }, arriving]
}

/// What the light at a point is found from: the world's materials, sky and lights, the query
/// between surfaces, the shares of the lights and, as the features `F` say, the pictures and what a ray
/// goes on through, at most `layers` surfaces.
pub struct Around<Q, L, F> {
    pub list: materials::Value,
    pub sky: Lights,
    pub lights: lights::Value,
    pub query: Q,
    pub share: L,
    pub features: F,
    pub pictures: Kept,
    pub transmission: Option<transmission::Value>,
    pub layers: u32,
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

    /// What a ray goes on through: only with transparency.
    #[inline]
    pub fn panes(&self) -> Option<Panes<'_, Q, impl Passes>> {
        if !self.features.holds::<Transparent>() {
            return None;
        }
        let (list, pics) = (self.transmission.as_ref()?, self.pictures.seen().textures());
        let share = move |h: &Hit<Full>| transmission::share(list, pics, h.material, || on(h));
        Some(Panes::new(&self.query, self.layers, Lets { share, clear: |material| transmission::number(list, material) > 0.0 }))
    }

    /// The light coming back along `ray` up to `reach` through `panes`, each surface met giving back
    /// what `gives` says (the sky's light on a miss), nearest first, each step an f32 one: the way
    /// of a technique.
    #[inline]
    pub fn through<S: Passes>(&self, panes: &Panes<Q, S>, ray: &Ray, reach: f32, gives: impl Fn(&Hit<Full>, &Ray) -> Rgb) -> [f32; 3] {
        if self.features.holds::<MeshTextured>() {
            gathered::<Behind, _, _>(panes, ray, reach, gives)
        } else {
            gathered::<Exiting, _, _>(panes, ray, reach, gives)
        }
    }
}

/// [`Around::through`] by a query asked for hits holding `I`.
#[inline]
fn gathered<I: Set, Q: RayQuery<I>, S: Passes>(panes: &Panes<Q, S>, ray: &Ray, reach: f32, gives: impl Fn(&Hit<Full>, &Ray) -> Rgb) -> [f32; 3] {
    let mut light = Gathered::EYE;
    panes.each(Way::first(panes.met(ray, reach), ray), |gone| reach - gone, |way, surface| {
        if surface {
            light.surface(*gives(&way.h, &way.ray), panes.share(&way.h));
        }
        light.left != [0.0; 3]
    });
    light.out
}

/// The run of the function `arriving` of a node made with the features `f`: what `arriving` (its
/// element function) makes of the inputs [`ports`], handed over on output
/// `port` as its dynamic form.
pub fn run<F: Members, S: Arriving + Send + Sync + 'static>(
    io: &mut Io, port: usize, f: F,
    arriving: impl Fn(&materials::Value, &Lights, &lights::Value, Asked, light_share::Value, Kept, Option<&transmission::Value>) -> S,
) {
    let pictures = Kept::read(io, &f, PICTURES);
    let share = io.input::<light_share::Value>(SHARE).clone();
    let transmission = f.holds::<Transparent>().then(|| io.input_if::<transmission::Value>(TRANSMISSION)).flatten();
    let made = arriving(io.input(1), io.input(2), io.input(3), ray_query::input(io, QUERY), share, pictures, transmission);
    arriving_light::put(io, port, made);
}

/// Over many pixels, in frames and seeds and about orientations along the axes and between them, the
/// directions drawn are unit vectors into the side looked to, a quarter of them within 30 degrees of
/// the surface and their height 2/3 in the mean, as the cosine has them, turned evenly about the
/// orientation; with none, even over the sphere: each within four deviations of so many draws.
#[cfg(test)]
#[test]
fn directions_are_drawn_as_densely_as_the_cosine() {
    let (side, draws) = (128u32, 128.0 * 128.0);
    let near = |what: &str, got: f64, want: f64, deviation: f64| {
        assert!((got - want).abs() <= 4.0 * deviation / f64::sqrt(draws), "{what}: {got}, by the cosine {want}");
    };
    for (n, across) in [([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]), ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), ([0.6, 0.0, -0.8], [0.8, 0.0, 0.6]), ([0.0; 3], [0.0, 1.0, 0.0])] {
        for (seed, frame) in [(1, 0), (1, 7), (3, 1)] {
            let along = |d: [f32; 3], a: [f32; 3]| (0..3).map(|k| f64::from(d[k]) * f64::from(a[k])).sum::<f64>();
            let all: Vec<_> = (0..side * side).map(|i| drawn(seed, [i % side, i / side], frame, n)).collect();
            assert!(all.iter().all(|&d| (along(d, d) - 1.0).abs() < 1e-4 && along(d, n) >= -1e-3), "{n:?}");
            let mean = |f: &dyn Fn([f32; 3]) -> f64| all.iter().map(|&d| f(d)).sum::<f64>() / draws;
            near("sideways", mean(&|d| along(d, across)), 0.0, 0.58);
            if n == [0.0; 3] {
                near("one way's square", mean(&|d| along(d, across).powi(2)), 1.0 / 3.0, 0.3);
            } else {
                near("within 30 degrees of the surface", mean(&|d| f64::from(u8::from(along(d, n) < 0.5))), 0.25, 0.433);
                near("height", mean(&|d| along(d, n)), 2.0 / 3.0, 0.236);
            }
        }
    }
}
