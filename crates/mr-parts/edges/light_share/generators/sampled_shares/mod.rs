//! The reference of a light's share, as plainly as it is stated ([`exact::sampled`]): with the
//! feature `extent` (its lights read `lights::across`) `rays` rays across the light, checking
//! rounding only: ray i towards d + x u + y v, d the light's direction and (u, v) its
//! `lights::extent`, (x, y) the pixel's place i on the light's shape (`lights::Shape::place` over
//! 2048), the direction computed in f64, rounded to f32 only as the ray is cast; the share in f64,
//! rounded to f32. A light of no extent, or without the feature: one ray along d. It takes the
//! technique's own places, so a score against it shows f32 rounding alone. Beside it the reference
//! gives the truth the places sample ([`exact::seen_fraction`]: rays across the whole shape,
//! whatever `rays` says), so a score also says how far a technique is from the share itself: a
//! technique drawing its places wrongly is far from it at any rounding. With the
//! feature `transparency` the surfaces a ray meets are listed, up to `layers` of them, and the
//! ray brings the product in f64 of the shares they let through, refined by their textures with
//! the feature `textures`; without it every surface stops a ray.
mod known;

use crate::edges::{
    light_share::{self, Coloured, Shares},
    ray_query::{Exiting, Finds, Plain, panes::{layers, layers_knob}},
    the_world::{
        lighting::{lights::{self, Extended}, sky::knobs},
        materials::{self, Kept, transmission::{self, Transparent}},
    },
};
use crate::nodes::light_shares::{self, Around, exact};
use mr_core::{Component, DynNode, FnDecl, Io, Members, Out, Write};

/// The most rays per point and light.
const MOST: u32 = 16;

/// The cells along each side of the shape the truth is told by, a ray each: 256 rays, 16 times the
/// most a technique casts, for the shares of a check by the ten thousand.
const TRUTH: u32 = 16;

/// The node: its rays per point and light, the most surfaces met along one, and the features it is
/// made with.
pub struct Node {
    rays: u32,
    layers: u32,
    /// How far a light with a direction alone reaches.
    far: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// Its shares, asked at any point: by so many rays to the technique's places, or none said, the
/// truth: across the whole of a light.
pub struct Sampled<Q, F>(Around<Q, F>, Option<u32>);

impl<Q: Finds, F: Members> Shares for Sampled<Q, F> {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; N] {
        let Sampled(a, rays) = self;
        let Some(light) = a.light(which) else { return [0.0; N] };
        let (panes, across) = (a.panes(), a.features.holds::<Extended>());
        let shares: [f64; N] = match *rays {
            Some(rays) => {
                let places = (0..rays).map(|i| exact::drawn(lights::shape(&light).place(px, i)));
                exact::sampled::<Plain, Q, Exiting, Q, _, N>(&a.query, panes.as_ref(), p, &light, a.far, across, places)
            }
            None => exact::seen_fraction::<Plain, Q, Exiting, Q, _, N>(&a.query, panes.as_ref(), p, &light, a.far, across, TRUTH),
        };
        shares.map(|s| s as f32)
    }
}

/// Its shares, for scalar code built together (the query compiled in where the build gives it as
/// its provider's own value) and its node's own `call` alike.
#[inline]
pub fn share<Q: Finds, F: Members>(
    node: &Node, lights: &lights::Value, query: Q, f: F, pictures: Kept, transmission: Option<&transmission::Value>,
) -> Sampled<Q, F> {
    Sampled(Around::of(lights, query, f, pictures, transmission, (node.layers, node.far)), Some(node.rays))
}

/// The truth of [`share`], alike.
#[inline]
pub fn truth<Q: Finds, F: Members>(
    node: &Node, lights: &lights::Value, query: Q, f: F, pictures: Kept, transmission: Option<&transmission::Value>,
) -> Sampled<Q, F> {
    Sampled(Around::of(lights, query, f, pictures, transmission, (node.layers, node.far)), None)
}
materials::kept_featured!(share, truth<Q: Finds>(node: &Node, lights: &lights::Value, query: Q) -> Sampled<Q, F>;
    [extent: Extended]; [transparency: Transparent => ref transmission: &transmission::Value, coloured_shadows: Coloured]);

impl DynNode for Node {
    fn call(&mut self, function: usize, io: &mut Io) {
        light_shares::run_into(io, function, self.features, |ls, q, pics, through| match function {
            0 => share(self, ls, q, self.features, pics, through),
            _ => truth(self, ls, q, self.features, pics, through),
        });
    }
}

/// The reference, as the component of its node type declares it: the contract and its truth, each
/// by a function of its own.
pub fn reference() -> Component {
    let contract = component();
    let share = contract.functions[0].clone();
    let truth = FnDecl { name: "truth", writes: vec![Write::Output { port: 1, how: Out::Callable }], ..share.clone() };
    Component {
        outputs: vec![contract.outputs[0].clone(), light_share::port("truth").gives(light_share::COLOUR).truth_of("share")],
        functions: vec![share, truth],
        code: vec![("scalar", materials::kept_code!("share" and "truth"; [extent]; [transparency, coloured_shadows]))],
        meta: &[("is", "reference")],
        ..contract
    }
}

pub type Is<'s> = crate::nodes::light_shares::LightShares<'s>;

/// The generator the type lists: the reference's contract, so that its known answers vouch for
/// what it feeds.
pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: light_shares::ports_through(),
        outputs: vec![light_share::port("share").gives(light_share::COLOUR)],
        knobs: knobs::SOFT_SHADOWS.into_iter().chain([layers_knob()]).collect(),
        functions: vec![light_shares::function_through(vec!["scalar"])],
        code: vec![("scalar", materials::kept_code!("share"; [extent]; [transparency, coloured_shadows]))],
        meta: &[("is", "generator")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: rounding only (the technique's own places); the share of rays towards places across the light (with extent) meeting nothing before it, or with transparency the mean of the products of the shares the surfaces each meets let through, in f64; its truth by rays across the whole of the light.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    rays: (k.get("rays") as u32).clamp(1, MOST),
                    layers: layers(k),
                    far: lights::far(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What stands 1200 away shadows a point where the view's lights reach 2000.
    #[test]
    fn a_light_reaches_as_far_as_the_view_says() {
        let c = reference();
        let new = c.new.clone();
        let farther = move |k: &mr_core::Knobs| {
            let recompiling = k.recompiling.iter().map(|&(n, v)| (n, if n == "light_reach" { 2000.0 } else { v })).collect();
            new(&mr_core::Knobs { recompiling, ..k.clone() })
        };
        let c = Component { new: mr_core::node_maker(farther), ..c };
        mr_core::known::run(&c, &known::far(0.0)).unwrap_or_else(|e| panic!("{e}"));
        assert!(mr_core::known::run(&c, &known::far(1.0)).is_err());
    }

    /// Made without some of its features, the node gives the answers of the rest: each set's its
    /// own (those with every feature are the ones it is trusted by).
    #[test]
    fn each_feature_left_out_gives_its_answers() {
        let sets: [(&[&'static str], _); 4] = [
            (&["extent"], known::answers()),
            (&["coloured_shadows"], known::answers()),
            (&["textures"], known::untextured()),
            (&["transparency", "coloured_shadows"], known::opaque()),
        ];
        for (without, answers) in sets {
            let c = reference();
            let new = c.new.clone();
            let c = Component { new: mr_core::node_maker(move |k| new(&mr_core::Knobs { without: without.to_vec(), ..k.clone() })), ..c };
            for k in answers {
                mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("without {without:?}: {e}"));
            }
        }
    }
}
