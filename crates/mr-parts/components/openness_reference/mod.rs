//! The reference of how open the sky is at a point, as plainly as it is stated ([`Rays`]'s
//! `open`): of the `occlusion_rays` rays the technique casts ([`directions::occlusion`]), the share
//! meeting nothing up to the knob `reach` (in units of a cube's diagonal, as long as each is); 1 for
//! a surface with no orientation. With the feature `transparency` the surfaces a ray meets are
//! listed, up to `layers` of them, and the ray brings the product in f64 of the shares they let
//! through, each the mean of its colours, as one towards a light does
//! (`ray_query::panes::exactly`). Beside it the truth those few rays estimate: the same share over
//! every direction of the surface's side ([`directions::about`], as dense as the cosine to its
//! orientation), each ray as long in the world as a diagonal's.
mod known;
#[cfg(test)]
mod planted;

use crate::edges::{
    light_share,
    ray_query::{Exiting, Finds, Plain, panes::{exactly, layers, layers_knob}},
    sky_openness::{self, Openness},
    the_world::{lighting::sky::knobs, materials::{self, Kept, transmission::{self, Transparent}}},
};
use crate::directions;
use crate::nodes::sky_opennesses::{self, Around};
use mr_core::{Component, DynNode, FnDecl, Io, Members, Out, Ray, Write};

/// The node: its occlusion rays per point, how far each goes, the most surfaces met along one and the
/// features it is made with.
pub struct Node {
    rays: u32,
    reach: f32,
    layers: u32,
    features: mr_core::Chosen<holds::Features>,
}

/// The mean over the rays from `p` along `ways`, up to `reach`, through at most `layers` surfaces, of
/// the share of light going along each.
fn mean<Q: Finds, F: Members>(a: &Around<Q, F>, p: [f32; 3], ways: impl ExactSizeIterator<Item = [f32; 3]>, reach: f32, layers: u32) -> f32 {
    let (panes, all) = (a.panes(layers), ways.len());
    let along = |dir| {
        let [open] = exactly::<Plain, Q, Exiting, Q, _, 1>(&a.query, panes.as_ref(), &Ray { origin: p, dir }, reach, light_share::exactly);
        open
    };
    (ways.map(along).sum::<f64>() / all as f64) as f32
}

/// Its openness, asked at any point: its rays per point, how far each goes and the most surfaces met
/// along one.
pub struct Rays<Q, F>(Around<Q, F>, u32, f32, u32);

impl<Q: Finds, F: Members> Openness for Rays<Q, F> {
    /// Over the rays [`directions::occlusion`] gives.
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        let Rays(around, rays, reach, layers) = self;
        mean(around, p, (0..*rays as usize).map(|i| directions::occlusion(*rays, i as u32, n)), *reach, *layers)
    }
}

/// The truth, asked at any point: how far a ray goes, in the world's unit, and the most
/// surfaces met along one.
pub struct Whole<Q, F>(Around<Q, F>, f32, u32);

impl<Q: Finds, F: Members> Openness for Whole<Q, F> {
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        mean(&self.0, p, directions::about(n), self.1, self.2)
    }
}

/// Its openness, for scalar code built together (the query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn openness<Q: Finds, F: Members>(
    node: &Node, query: Q, f: F, pictures: Kept, transmission: Option<&transmission::Value>,
) -> Rays<Q, F> {
    Rays(Around::of(query, f, pictures, transmission), node.rays, node.reach, node.layers)
}

/// Its truth, as [`openness`] its openness: a diagonal is sqrt 3 long, a direction of the truth 1.
#[inline]
pub fn truth<Q: Finds, F: Members>(
    node: &Node, query: Q, f: F, pictures: Kept, transmission: Option<&transmission::Value>,
) -> Whole<Q, F> {
    Whole(Around::of(query, f, pictures, transmission), node.reach * directions::DIAGONAL, node.layers)
}
materials::kept_featured!(openness, truth<Q: Finds>(node: &Node, query: Q) -> impl Openness; []; [transparency: Transparent => ref transmission: &transmission::Value]);

impl DynNode for Node {
    fn call(&mut self, function: usize, io: &mut Io) {
        match function {
            0 => sky_opennesses::run(io, 0, self.features, |q, pics, through| openness(self, q, self.features, pics, through)),
            _ => sky_opennesses::run(io, 1, self.features, |q, pics, through| truth(self, q, self.features, pics, through)),
        }
    }
}

/// Made without some of its features, the node gives the answers of the rest.
#[cfg(test)]
#[test]
fn each_feature_left_out_gives_its_answers() {
    for (without, answers) in [("textures", known::untextured()), ("transparency", known::opaque())] {
        let c = component();
        let new = c.new.clone();
        let c = Component { new: mr_core::node_maker(move |k| new(&mr_core::Knobs { without: vec![without], ..k.clone() })), ..c };
        for k in answers {
            mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("without {without}: {e}"));
        }
    }
}

pub type Is<'s> = crate::nodes::sky_opennesses::SkyOpennesses<'s>;

pub fn component() -> Component {
    let openness = sky_opennesses::function(vec!["scalar"]);
    let truth = FnDecl { name: "truth", writes: vec![Write::Output { port: 1, how: Out::Callable }], ..openness.clone() };
    crate::featured::by_view(Component {
        inputs: sky_opennesses::ports(),
        outputs: vec![sky_openness::port("openness"), sky_openness::port("truth").truth_of("openness")],
        knobs: knobs::OCCLUSION_RAYS.into_iter().chain([layers_knob()]).collect(),
        functions: vec![openness, truth],
        code: vec![("scalar", materials::kept_code!("openness" and "truth"; []; [transparency]))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the share of the occlusion rays into the surface's side, up to four along the cube's diagonals, meeting nothing near, or with transparency the mean of the products of the shares the surfaces each meets let through, in f64; its truth by rays over the whole of that side.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    rays: (k.get("occlusion_rays") as u32).clamp(1, 8),
                    reach: k.get("reach") as f32,
                    layers: layers(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}
