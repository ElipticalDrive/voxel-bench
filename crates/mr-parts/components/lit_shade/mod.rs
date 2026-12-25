//! Shading with the world's lights, one surface as `sky::sun::shade` states it, each light's share
//! asked of the node giving them (`lit_shading::seen`: one number, or per colour with the feature
//! `coloured_shadows`) at the hit point, only where the light counts there and the face looks
//! towards it. With the feature `transparency` (scalar only; its WGSL lacks it): front to back
//! along the camera's ray (`lit_shading::through`), each surface met so shaded, weighted by the
//! share of light the surfaces before it let through and by the share it does not let through
//! itself (its material's number, refined by its texture with textures,
//! `materials::transmission`), the query asked again behind each, up to `layers` surfaces (a
//! knob). Without it, the first surface alone, and no query.
use crate::edges::{
    camera::Camera,
    light_share::{Coloured, Shares},
    ray_query::{self, Exiting, Hit, Orientation, RayQuery, Set, panes::{layers, layers_knob}},
    the_world::lighting::{lights::{self, Light}, sky::{self, sun, Lights}},
    the_world::materials::{self, transmission::{self, Transparent}},
};
use crate::image::Rgb;
use crate::nodes::lit_shading::{self, Inputs};
use mr_core::{Component, DynNode, Io, Members, Ray};

/// The colour of hit `h`, met along `ray` at pixel `px`, its lights' shares by `share`, per colour
/// where `coloured`.
#[allow(clippy::too_many_arguments)]
#[inline]
fn shade<S: Members, L: Shares + ?Sized>(
    h: &Hit<S>, ray: &Ray, px: [u32; 2], coloured: bool, list: &[materials::Material], l: &Lights, ls: &[Light], faintest: f32, share: &L,
    pics: materials::Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let (n, c) = (h.part::<Orientation>(), pics.surface(h, list));
    sun::shade(c, n, h.t, ray, l, ls, faintest, |p, which, _, _| lit_shading::seen(share, coloured, p, which, px))
}

/// The same per pixel, in WGSL: the side's light unoccluded.
const WGSL: &str = concat!(
    materials::seen_wgsl!("hits"),
    sky::sun::shade_wgsl!("hits", "materials", "sky", "lights", "camera"),
    "
fn $self.open(px: vec2<u32>, h: $type.hits, origin: vec3<f32>, n: vec3<f32>) -> f32 { return 1.0; }

$holds share.colour
fn $self.seen(px: vec2<u32>, origin: vec3<f32>, which: u32, l: Light, d: vec3<f32>) -> vec3<f32> { return $share.share(origin, which, px).yzw; }
$else
fn $self.seen(px: vec2<u32>, origin: vec3<f32>, which: u32, l: Light, d: vec3<f32>) -> f32 { return $share.share(origin, which, px); }
$end
"
);

/// The node: the most surfaces met along one ray, how strong a light counts (`lights::faintest`)
/// and the features it is made with.
pub struct Node {
    layers: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits and of
/// the query it calls, so the build names the types: [`holds`]); generic over the camera, the
/// shares and the query, so each is compiled in where the build gives it as its provider's own
/// value. The query and the light let through are given only with transparency.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Members, I: Set, C: Camera + ?Sized, L: Shares + ?Sized, Q: RayQuery<I> + ?Sized, F: Members>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    share: &L,
    query: Option<&Q>,
    f: F,
    seen: materials::Seen,
    transmission: Option<&transmission::Value>,
) -> Rgb {
    let panes = query.and_then(|q| lit_shading::panes(q, transmission, seen.textures(), node.layers));
    lit_shading::through(h, &cam.ray(px, extent), panes.as_ref(), |h, ray| {
        shade(h, ray, px, f.holds::<Coloured>(), list, l, ls, node.faintest, share, seen)
    })
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, L: Shares, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, share: &L, query: Option<&Q>) -> Rgb;
    []; [coloured_shadows: Coloured, transparency: Transparent => ref transmission: &transmission::Value]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let coloured = self.features.holds::<Coloured>();
        lit_shading::run(io, self.features, |px, h, ray, i: &Inputs| {
            lit_shading::through::<_, Exiting, _, _>(h, ray, i.panes(self.layers).as_ref(), |h, ray| {
                shade(h, ray, px, coloured, i.list, &i.sky, i.lights, self.faintest, i.share, i.seen)
            })
        });
    }
}

pub type Is<'s> = crate::nodes::lit_shading::LitShading<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: lit_shading::ports(),
        outputs: vec![lit_shading::colour()],
        knobs: vec![layers_knob()],
        functions: vec![lit_shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", "hits", "query"); []; [coloured_shadows, transparency])),
        ],
        meta: &[("is", "technique")],
        // Rounding: exact on the CPU without transparency; with it its front-to-back sums in f32
        // differ from the reference's back-to-front ones in f64 by up to 2 steps. On a GPU the hit
        // point rounds otherwise (the camera's ray and the query's t by another formula), which a
        // point light's inverse-square term amplifies.
        loss: mr_core::Loss::Rounding(&[("cpu", 2), ("gpu", 172)]),
        ..Component::new(
            "The material's colour times the side's light, plus per light times its strength, n . toward and the share of it seen from the hit point, as the node giving the shares says; sky on a miss.",
            mr_core::node_maker(|k| Box::new(Node { layers: layers(k), faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })),
        )
    })
}
