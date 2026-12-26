//! The share of a light by rays cast where it is asked: `rays` of them towards the light
//! (`lights::reach`, in units of their direction), ray i along d + x u + y v, d the light's
//! direction, (u, v) its `lights::extent` (a direction light's disc of its angular size, an
//! area's edges), (x, y) the pixel's place i on the light's shape (`lights::Shape::place`, divided
//! by 2048), each step an f32 one; the share k / rays of those meeting nothing correctly rounded
//! (in WGSL by `field::map::quotient_wgsl!`). A light of no extent (angular size 0, a point), or
//! made without the feature `extent` (its lights read `lights::across`): one ray along d. With the
//! feature `transparency` (scalar only; its WGSL lacks it) each ray goes on through the surfaces it
//! meets, up to `layers` of them (a knob), bringing the product of the shares they let through
//! (their material's number, refined by its texture with textures, `materials::transmission`),
//! exactly summed over the rays (`light_shares::panes`): followed as one number, or per colour where
//! its reader asks (the feature `coloured_shadows`), by one cast. Without it every surface stops a
//! ray, for every colour alike.
use crate::edges::{
    field,
    light_share::{self, Coloured, Shares},
    ray_query::{Exiting, Finds, Plain, panes::{layers, layers_knob}},
    the_world::{
        lighting::{lights::{self, Extended}, sky},
        materials::{self, Kept, transmission::{self, Transparent}},
    },
};
use crate::nodes::light_shares::{self, Around, panes};
use mr_core::{Component, DynNode, Io, Members};

/// The most rays per point and light.
const MOST: u32 = 16;

const WGSL: &str = concat!(
    crate::random::hash_wgsl!(),
    sky::direct::place_wgsl!(),
    field::map::quotient_wgsl!(),
    light_shares::seen_wgsl!(),
    "
fn $self.share.share(p: vec3<f32>, which: u32, px: vec2<u32>) -> $type.share {
    if (which >= $count.lights) { return $type.share(0.0); }
    let l = $any.lights(which);
    let s = $self.seen(px, p, l, light_toward(l, p));
",
    materials::unread_wgsl!("A texture refines what a surface lets through: here nothing."),
    "$with coloured_shadows
    // Every surface stops every colour alike.
    return $type.share(s);
$else
    return s;
$end
}
"
);

/// The node: its rays per point and light, the most surfaces met along one, and the features it is
/// made with.
pub struct Node {
    rays: u32,
    layers: u32,
    /// How far a light with a direction alone reaches.
    far: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// Its shares, asked at any point.
pub struct Cast<Q, F>(Around<Q, F>, u32);

impl<Q: Finds, F: Members> Shares for Cast<Q, F> {
    #[inline]
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; N] {
        let Cast(a, rays) = self;
        let Some(light) = a.light(which) else { return [0.0; N] };
        let (panes, across) = (a.panes(), a.features.holds::<Extended>());
        panes::across::<Plain, Q, Exiting, Q, _, N>(&a.query, panes.as_ref(), p, &light, a.far, lights::toward(&light, p), px, *rays, across)
    }
}

/// Its shares, for scalar code built together (the query compiled in where the build gives it as
/// its provider's own value) and its node's own `call` alike.
#[inline]
pub fn share<Q: Finds, F: Members>(
    node: &Node, lights: &lights::Value, query: Q, f: F, pictures: Kept, transmission: Option<&transmission::Value>,
) -> Cast<Q, F> {
    Cast(Around::of(lights, query, f, pictures, transmission, (node.layers, node.far)), node.rays)
}
materials::kept_featured!(share<Q: Finds>(node: &Node, lights: &lights::Value, query: Q) -> Cast<Q, F>;
    [extent: Extended]; [transparency: Transparent => ref transmission: &transmission::Value, coloured_shadows: Coloured]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        light_shares::run(io, self.features, |ls, q, pics, through| share(self, ls, q, self.features, pics, through));
    }
}

pub type Is<'s> = crate::nodes::light_shares::LightShares<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: light_shares::ports_through(),
        outputs: vec![light_share::port("share").gives(light_share::COLOUR)],
        knobs: sky::knobs::SOFT_SHADOWS.into_iter().chain([layers_knob()]).collect(),
        functions: vec![light_shares::function_through(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", materials::kept_code!("share"; [extent]; [transparency, coloured_shadows])),
        ],
        meta: &[("is", "technique")],
        // Of a ray through surfaces the product in f32 of what each lets through, met behind one
        // another by up to 4 steps: more the more surfaces it goes through, and fewer where what they
        // let through is of no texture; where every surface stops a ray, as on a GPU, exact. One
        // ray's product is averaged with no other's.
        loss: mr_core::Loss::RoundingAt(
            &[("cpu", 4)],
            &[
                (mr_core::Departs::Without("transparency"), &[("cpu", 0), ("gpu", 0)]),
                (mr_core::Departs::Without("textures"), &[("cpu", 2), ("gpu", 0)]),
                (mr_core::Departs::Knob("rays", 1.0), &[("cpu", 5), ("gpu", 0)]),
                (mr_core::Departs::Knob("rays", 16.0), &[("cpu", 4), ("gpu", 0)]),
                (mr_core::Departs::Knob("layers", 1.0), &[("cpu", 0), ("gpu", 0)]),
                (mr_core::Departs::Knob("layers", 64.0), &[("cpu", 6), ("gpu", 0)]),
            ],
        ),
        ..Component::new(
            "The share of a light by shadow rays towards places across its extent, cast where it is asked: those meeting nothing, or with transparency what the surfaces met let through.",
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
