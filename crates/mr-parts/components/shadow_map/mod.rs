//! Shading with the world's lights seen by shadow maps, cast once a frame through the query
//! ([`map`]): one surface as `sky::sun::shade` states it, a light's share seen from the hit
//! point being read from the light's map (Lance Williams, "Casting curved shadows on curved
//! surfaces", SIGGRAPH 1978), a direction light's fitted to what the frame shows (Lauritzen,
//! Salvi, Lefohn, "Sample distribution shadow maps", I3D 2011), as the mean of the tests of the
//! texels around the point's (percentage closer filtering: Reeves, Salesin, Cook, "Rendering
//! antialiased shadows with depth maps", SIGGRAPH 1987). With the feature `extent` (the lights
//! read `lights::across`) that filter is as wide as the penumbra a search for blockers finds
//! (percentage closer soft shadows: Fernando, SIGGRAPH 2005 sketches); a light of no extent, or
//! made without the feature: `filter` texels wide. Only the first surface is shaded (no
//! transparency). Lossy by design (lossy: a texel's one depth stands for all it covers, where
//! the reference casts a ray per hit; and a depth has no way on through a surface letting light
//! through, so every surface stops the light, and a view asking transparency is refused).
//!
//! Two functions: `maps`, once a frame, reads the hits, casts every light's map and keeps them
//! as the node's state; `colour`, per pixel, reads them. Scalar, by its node object and
//! built together by its element functions.
mod known;
mod map;

use crate::edges::{
    camera::{self, Camera},
    camera_data::View,
    field,
    ray_query::{self, Finds, Hit, Orientation, Plain, RayQuery, Set, laid},
    the_world::{lighting::{lights::{self, Extended, Light}, sky::{self, Lights, sun}}, materials},
};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs};
use map::{Knobs, Map};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Members, Ray, Read, Spacing, Write};

/// The node: its knobs, how strong a light counts (`lights::faintest`), the features it is
/// made with and its state, the frame's map per light in the list's order.
pub struct Node {
    knobs: Knobs,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
    maps: Vec<Map>,
}

/// Casts the frame's maps, for the points its hits are shaded at (as `sky::sun::shade` gives them
/// to the share asked of it), for scalar code built together and its node's own `call` alike.
#[inline]
pub fn maps<S: Members, H: laid::Indexed<S> + ?Sized, C: Camera + ?Sized, Q: Finds + ?Sized>(
    node: &mut Node, hits: &H, view: &View, ls: &lights::Value, cam: &C, query: &Q,
) {
    let place = |i: usize| [i as u32 % view.w, i as u32 / view.w];
    let points: Vec<[f32; 3]> = hits
        .each()
        .enumerate()
        .filter(|(_, h)| h.material != 0)
        .map(|(i, h)| sun::point(sun::at(&cam.ray(place(i), [view.w, view.h]), h.t), h.part::<Orientation>()))
        .collect();
    let across = node.features.holds::<Extended>();
    node.maps = ls.iter().map(|l| Map::cast::<Plain, _>(l, across, &points, query, &node.knobs)).collect();
}

/// The colour of hit `h`, met along `ray`, each light's share read from its map.
fn shade<S: Members>(node: &Node, h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], pics: materials::Seen) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    sun::shade(pics.surface(h, list), h.part::<Orientation>(), h.t, ray, l, ls, node.faintest, |p, light, _| {
        let k = ls.iter().position(|x| std::ptr::eq(x, light)).expect("a light of the list");
        [node.maps[k].share(p, &node.knobs); 3]
    })
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits and
/// of the query, which it does not call: `maps` did).
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Members, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Members>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    _: &Q,
    _: F,
    seen: materials::Seen,
) -> Rgb {
    shade(node, h, &cam.ray(px, extent), list, l, ls, seen)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [extent: Extended]);

/// [`maps`] of the field of hits holding `O`, as built code views it.
impl<I: Set, O: Set, F: Set> holds::Holds<I, O, F> {
    #[inline]
    pub fn maps<C: Camera + ?Sized, Q: Finds + ?Sized>(node: &mut Node, hits: &[Hit<O>], view: &View, ls: &lights::Value, cam: &C, query: &Q) {
        maps(node, hits, view, ls, cam, query)
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let (hits, cam): (&laid::Value, &camera::Value) = (io.input(0), io.input(5));
            maps(self, &**hits, io.input(1), io.input(4), &**cam, &ray_query::input(io, 6));
        } else {
            sunlit_shading::run(io, self.features, |_, h, ray, i: &Inputs| shade(self, h, ray, i.list, &i.sky, i.lights, i.seen));
        }
    }
}

/// A knob of whole steps from `range.0` to `range.1`.
const fn knob(name: &'static str, default: f64, range: (f64, f64), spacing: Spacing, doc: &'static str) -> KnobDecl {
    KnobDecl { name, default, doc, range: Some(range), step: 1.0, spacing, ..KnobDecl::NONE }
}

pub type Is<'s> = crate::nodes::sunlit_shading::SunlitShading<'s>;

pub fn component() -> Component {
    let mut colour = sunlit_shading::function(vec!["scalar"]);
    colour.reads.insert(0, Read::State);
    let reads = [(0, Access::AtAny), (1, Access::AtAny), (4, Access::AtAny), (5, Access::Calls), (6, Access::Calls)];
    let maps = FnDecl {
        reads: reads.map(|(input, how)| Read::Input { input, how }).to_vec(),
        writes: vec![Write::State],
        apis: vec!["scalar"],
        ..FnDecl::new("maps", Domain::Once)
    };
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_reading(sunlit_shading::hits(), sky::lit::port("sky"), lights::across("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![
            knob("size", 256.0, (64.0, 512.0), Spacing::Logarithmic, "how many texels along each side of a shadow map (a point's or an area's has six)"),
            knob("filter", 1.0, (0.0, 3.0), Spacing::Linear, "how many texels to each side of the point's a light of no extent is tested at"),
            KnobDecl {
                step: 1.0 / 8.0,
                ..knob("bias", 2.0, (0.0, 4.0), Spacing::Linear, "how much farther than what a texel met a point may lie and be lit, in sides of a texel there per texel of the filter's reach (its radius + 1)")
            },
            knob("search", 8.0, (1.0, 16.0), Spacing::Logarithmic, "with extent: the most texels to each side of the point's searched for blockers and tested"),
        ],
        functions: vec![maps, colour],
        code: vec![("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", [; "maps"], "hits", "query"); []; [extent]))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "The material's colour times the side's light, plus per light times its strength, n . toward and the share of the texels around the hit point's of the light's shadow map, cast once a frame, that show the point (with extent as many as the penumbra covers) (lossy: a texel's one depth for all it covers); sky on a miss.",
            mr_core::node_maker(|k| {
                let whole = |name| k.get(name).max(0.0) as i32;
                let knobs = Knobs { size: whole("size").max(1), filter: whole("filter"), bias: k.get("bias") as f32, search: whole("search") };
                Box::new(Node { knobs, faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k), maps: vec![] })
            }),
        )
    })
}
