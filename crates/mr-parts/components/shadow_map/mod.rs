//! The share of a light by shadow maps, cast once a frame through the query ([`map`]): read from
//! the light's map (Lance Williams, "Casting curved shadows on curved surfaces", SIGGRAPH 1978), a
//! direction light's fitted to what the frame shows (Lauritzen, Salvi, Lefohn, "Sample
//! distribution shadow maps", I3D 2011), as the mean of the tests of the texels around the
//! point's (percentage closer filtering: Reeves, Salesin, Cook, "Rendering antialiased shadows
//! with depth maps", SIGGRAPH 1987). With the feature `extent` (the lights read `lights::across`)
//! that filter is as wide as the penumbra a search for blockers finds (percentage closer soft
//! shadows: Fernando, SIGGRAPH 2005 sketches); a light of no extent, or made without the feature:
//! `filter` texels wide. Of a point no map was cast for (asked beside what the frame shows: a
//! bounce's, one behind a surface) one ray towards the light's centre says it. Lossy by design
//! (lossy: a texel's one depth stands for all it covers, where the reference casts a ray per
//! point; and a depth has no way on through a surface letting light through, so every surface
//! stops the light, and a view asking transparency is refused).
//!
//! Two functions: `maps`, once a frame, reads the hits, casts every light's map and keeps them
//! as the node's state; `share`, asked at any point, reads them. Scalar.
mod known;
mod map;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::View,
    light_share::{self, Shares},
    ray_query::{self, Exiting, Finds, Hit, Orientation, Plain, laid, panes::Panes},
    the_world::lighting::{lights::{self, Extended, Light}, sky::direct},
};
use crate::nodes::light_shares::{self, Around, panes};
use map::{Knobs, Map};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Members, Nil, Read, Spacing, Write};

/// The node: its knobs, the features it is made with (lights seen across their extent) and its state,
/// the frame's map per light in the list's order.
pub struct Node {
    knobs: Knobs,
    /// How far a light with a direction alone reaches.
    far: f32,
    features: mr_core::Chosen<holds::Features>,
    maps: Arc<Vec<Map>>,
}

/// Casts the frame's maps, for the points its hits are shaded at (the hit
/// moved off its face, `sky::direct::point`), for scalar code built together and its node's own `call` alike.
#[inline]
pub fn maps<S: Members, H: laid::Indexed<S> + ?Sized, C: Camera + ?Sized, Q: Finds + ?Sized, F: Members>(
    node: &mut Node, hits: &H, view: &View, cam: &C, ls: &lights::Value, query: &Q, f: F,
) {
    let place = |i: usize| [i as u32 % view.w, i as u32 / view.w];
    let points: Vec<[f32; 3]> = hits
        .each()
        .enumerate()
        .filter(|(_, h)| h.material != 0)
        .map(|(i, h)| direct::point(direct::at(&cam.ray(place(i), [view.w, view.h]), h.t), h.part::<Orientation>()))
        .collect();
    let across = f.holds::<Extended>();
    let cast = |l: &Light| Map::cast::<Plain, _>(l, across, node.far, &points, query, &node.knobs);
    node.maps = Arc::new(ls.iter().map(cast).collect());
}
ray_query::holdings!(maps<C: Camera, Q: Finds>(node: &mut Node, hits: &[Hit<O>], view: &View, cam: &C, ls: &lights::Value, query: &Q); [extent: Extended]);

/// Its shares, asked at any point: read from the frame's maps, each light's by its index.
pub struct Mapped<Q> {
    maps: Arc<Vec<Map>>,
    knobs: Knobs,
    around: Around<Q, Nil>,
}

impl<Q: Finds> Shares for Mapped<Q> {
    #[inline]
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        let Some(light) = self.around.light(which) else { return [0.0; N] };
        if let Some(share) = self.maps.get(which).and_then(|m| m.share(p, &self.knobs)) {
            return [share; N];
        }
        panes::seen::<Plain, Q, Exiting, Q, _, N>(&self.around.query, None::<&Panes<Q>>, p, &light, self.around.far, 1, |_| lights::toward(&light, p))
    }
}

/// Its shares, for scalar code built together (the query compiled in where the build gives it as
/// its provider's own value) and its node's own `call` alike.
#[inline]
pub fn share<Q: Finds>(node: &Node, lights: &lights::Value, query: Q) -> Mapped<Q> {
    Mapped { maps: node.maps.clone(), knobs: node.knobs, around: Around::of(lights, query, Nil, Default::default(), None, (1, node.far)) }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let (hits, cam): (&laid::Value, &camera::Value) = (io.input(0), io.input(2));
            maps(self, &**hits, io.input(1), &**cam, io.input(3), &ray_query::input(io, 4), self.features);
        } else {
            light_shares::run(io, Nil, |ls, q, _, _| share(self, ls, q));
        }
    }
}

/// A knob of whole steps from `range.0` to `range.1`.
const fn knob(name: &'static str, default: f64, range: (f64, f64), spacing: Spacing, doc: &'static str) -> KnobDecl {
    KnobDecl { name, default: Some(default), doc, range: Some(range), step: 1.0, spacing, ..KnobDecl::NONE }
}

pub type Is<'s> = crate::nodes::light_shares::LightShares<'s>;

pub fn component() -> Component {
    let mut inputs = light_shares::ports(lights::across("lights"));
    inputs[0] = inputs[0].clone().reads(ray_query::ORIENTATION);
    let mut share = light_shares::function(vec!["scalar"]);
    share.reads.insert(0, Read::State);
    let reads = [(0, Access::AtAny), (1, Access::AtAny), (2, Access::Calls), (3, Access::AtAny), (4, Access::Calls)];
    let maps = FnDecl {
        reads: reads.map(|(input, how)| Read::Input { input, how }).to_vec(),
        writes: vec![Write::State],
        apis: vec!["scalar"],
        ..FnDecl::new("maps", Domain::Once)
    };
    crate::featured::by_view(Component {
        inputs,
        outputs: vec![light_share::port("share")],
        knobs: vec![
            knob("size", 256.0, (64.0, 512.0), Spacing::Logarithmic, "how many texels along each side of a shadow map (a point's or an area's has six)"),
            knob("filter", 1.0, (0.0, 3.0), Spacing::Linear, "how many texels to each side of the point's a light of no extent is tested at"),
            KnobDecl {
                step: 1.0 / 8.0,
                ..knob("bias", 2.0, (0.0, 4.0), Spacing::Linear, "how much farther than what a texel met a point may lie and be lit, in sides of a texel there per texel of the filter's reach (its radius + 1)")
            },
            knob("search", 8.0, (1.0, 16.0), Spacing::Logarithmic, "with extent: the most texels to each side of the point's searched for blockers and tested"),
        ],
        functions: vec![maps, share],
        code: vec![("scalar", ray_query::holdings_code!("maps", ["share"], "hits", "query"; [extent]))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "The share of the texels around a point's of the light's shadow map, cast once a frame, that show the point (with extent as many as the penumbra covers) (lossy: a texel's one depth for all it covers); of a point no map was cast for, one ray towards the light.",
            mr_core::node_maker(|k| {
                let whole = |name| k.get(name).max(0.0) as i32;
                let knobs = Knobs { size: whole("size").max(1), filter: whole("filter"), bias: k.get("bias") as f32, search: whole("search") };
                Box::new(Node { knobs, far: lights::far(k), features: mr_core::made_with::<holds::Features>(k), maps: Arc::default() })
            }),
        )
    })
}
