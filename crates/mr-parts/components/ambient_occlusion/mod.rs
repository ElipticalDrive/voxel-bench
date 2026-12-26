//! How open the sky is by a few occlusion rays: the share of them meeting nothing. The rays: the
//! `occlusion_rays` that [`directions::occlusion`] gives, up to four of them the cube's diagonals
//! turned to the surface's side, of more a set spread by the cosine about its orientation, reaching
//! as far as the knob `reach` says (in units of the diagonal); a surface with no orientation is
//! unoccluded. With the feature `transparency` each ray goes on through the surfaces it meets that
//! let light through, up to `layers` of them (a knob), as one towards a light does
//! (`ray_query::panes`), bringing the product of the shares they let through, each the mean of its
//! colours (their material's number, refined by its texture with textures); the mean over the rays.

use crate::edges::{
    field,
    light_share,
    ray_query::{Exiting, Finds, Plain, panes::{self, layers, layers_knob}},
    sky_openness::{self, Openness},
    the_world::{lighting::sky::knobs, materials::{self, Kept, transmission::{self, Transparent}}},
};
use crate::directions;
use crate::nodes::sky_opennesses::{self, Around};
use mr_core::{Component, DynNode, Io, Members, Ray};

const WGSL: &str = concat!(
    field::map::quotient_wgsl!(),
    directions::occlusion_wgsl!(),
    "$with transparency
",
    transmission::let_through_wgsl!(),
    panes::passing_wgsl!(),
    "$else
",
    materials::unread_wgsl!("A texture refines what a surface lets through: here nothing."),
    "$end
fn $self.openness.open(p: vec3<f32>, n: vec3<f32>, px: vec2<u32>) -> f32 {
    if (all(n == vec3<f32>(0.0))) { return 1.0; }
    let rays = clamp(u32($knob.occlusion_rays), 1u, 8u);
$with transparency
    var open = 0.0;
    for (var i = 0u; i < rays; i++) { open += $self.passing(Ray(p, $self.occlusion(rays, i, n)), $knob.reach); }
    return $self.divide(open, f32(rays));
$else
    var free = 0u;
    for (var i = 0u; i < rays; i++) {
        let q = $query.cast(Ray(p, $self.occlusion(rays, i, n)), $knob.reach);
        if (q.material == 0u) { free += 1u; }
    }
    return $self.quotient(i32(free), i32(rays));
$end
}
"
);

/// The node: its occlusion rays, how far each goes, the most surfaces met along one and the features
/// it is made with.
pub struct Node {
    rays: u32,
    reach: f32,
    layers: u32,
    features: mr_core::Chosen<holds::Features>,
}

/// Its openness, asked at any point, by so many rays, each going so far through so many surfaces.
pub struct Few<Q, F>(Around<Q, F>, u32, f32, u32);

impl<Q: Finds, F: Members> Openness for Few<Q, F> {
    #[inline]
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        let Few(around, rays, reach, layers) = self;
        let ray = |i| Ray { origin: p, dir: directions::occlusion(*rays, i, n) };
        let [open] = panes::seen::<Plain, Q, Exiting, Q, _, 1>(&around.query, around.panes(*layers).as_ref(), *reach, *rays, ray, light_share::numbers);
        open
    }
}

/// Its openness, for scalar code built together (the query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn openness<Q: Finds, F: Members>(
    node: &Node, query: Q, f: F, pictures: Kept, transmission: Option<&transmission::Value>,
) -> Few<Q, F> {
    Few(Around::of(query, f, pictures, transmission), node.rays, node.reach, node.layers)
}
materials::kept_featured!(openness<Q: Finds>(node: &Node, query: Q) -> Few<Q, F>; []; [transparency: Transparent => ref transmission: &transmission::Value]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        sky_opennesses::run(io, 0, self.features, |q, pics, through| openness(self, q, self.features, pics, through));
    }
}

pub type Is<'s> = crate::nodes::sky_opennesses::SkyOpennesses<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sky_opennesses::ports(),
        outputs: vec![sky_openness::port("openness")],
        knobs: knobs::OCCLUSION_RAYS.into_iter().chain([layers_knob()]).collect(),
        functions: vec![sky_opennesses::function(vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", materials::kept_code!("openness"; []; [transparency]))],
        meta: &[("is", "technique")],
        // Of a ray through surfaces the product in f32 of what each lets through, and the mean of the
        // rays' products: exact where every surface stops a ray, and the farther a ray goes, the more
        // surfaces it meets.
        loss: mr_core::Loss::RoundingAt(
            &[("cpu", 2), ("gpu", 3)],
            &[
                (mr_core::Departs::Without("transparency"), &[("cpu", 0), ("gpu", 0)]),
                (mr_core::Departs::Without("textures"), &[("cpu", 1), ("gpu", 2)]),
                (mr_core::Departs::Knob("occlusion_rays", 1.0), &[("cpu", 3), ("gpu", 3)]),
                (mr_core::Departs::Knob("occlusion_rays", 8.0), &[("cpu", 1), ("gpu", 3)]),
                (mr_core::Departs::Knob("reach", 0.25), &[("cpu", 1), ("gpu", 1)]),
                (mr_core::Departs::Knob("reach", 64.0), &[("cpu", 3), ("gpu", 3)]),
                (mr_core::Departs::Knob("layers", 1.0), &[("cpu", 0), ("gpu", 0)]),
                (mr_core::Departs::Knob("layers", 64.0), &[("cpu", 2), ("gpu", 3)]),
            ],
        ),
        ..Component::new(
            "The share of a few occlusion rays into the surface's side, up to four along the cube's diagonals, meeting nothing near, or with transparency what the surfaces met let through.",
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
