//! The reference of shading by the world's lights, the share of each seen from a point given by
//! another node, as plainly as it is stated. One surface is shaded as `sky::direct::lit` states it
//! ([`Node::surface`]), a light's share asked at the hit point, one number or with the feature
//! `coloured_shadows` one per colour. With the feature `bounces` its colour gains the material's
//! colour times the light arriving at the hit point from other surfaces, with the feature
//! `occlusion` the sky's light on it is dimmed by how open the sky is there, each given by another
//! node; as the second approximates the first, with both only the bounces are done. With the feature `transparency` the surfaces the camera's ray
//! meets through those letting light through are listed (`ray_query::panes::met`) and composited
//! back to front in f64, each shaded as one surface (`ray_query::panes::through`); without it,
//! the first surface alone. With the feature `media_between_surfaces` the light leaving a surface
//! behind the first passes the media between it and the one before, as the node giving them says
//! (`lit_shading::Behind::arrives`). With the feature `textures` (pictures fed on the port `pictures`) the
//! material's colour is the texel at the place on the side hit where its material has a picture
//! there. Without the feature `lighting` a surface is its material's colour, a miss black. Where the
//! pixel's ray meets an edge of cells exactly (the corner case [`EDGE`]) the hit point lies on it, and
//! what is asked there is asked on the side the ray is cast, or on any.
mod known;

use crate::edges::{
    arriving_light::{Arriving, Bounced},
    camera::{Camera, EDGE},
    light_share::{self, Coloured, Shares},
    medium_stretch::{Between, Stretches},
    ray_query::{self, Behind, Full, Hit, Orientation, RayQuery, Set, panes::{layers, layers_knob, through}},
    sky_openness::{Occluded, Openness},
    the_world::lighting::{lights, sky::{direct, Lighted, Lights}},
    the_world::materials::{self, transmission::{self, Transparent}},
};
use crate::image::Rgb;
use crate::nodes::lit_shading::{self, Asks, Inputs};
use crate::sides::{Plane, Turned, allowed, distinct, reached};
use crate::through::Through;
use mr_core::{Component, DynNode, Io, Members, Ray};

/// The node: the most surfaces met along one ray, how far the camera's is followed, how strong a
/// light counts (`lights::faintest`), how far media between surfaces are gathered (where its view
/// asks for them) and the features it is made with.
pub struct Node {
    layers: u32,
    far: f32,
    faintest: f32,
    media: Option<f32>,
    features: mr_core::Chosen<holds::Features>,
    /// Whether a ray meeting an edge exactly is answered on any side of it, else as it is cast.
    any_side: bool,
    rank: usize,
}

/// What every surface of a pixel is shaded from: the pixel, the world's materials, what lights it
/// (only with lighting) and the textures.
struct Around<'a, 'b, L: ?Sized, O: ?Sized, A: ?Sized> {
    px: [u32; 2],
    list: &'a [materials::Material],
    asks: Option<&'b Asks<'a, L, O, A>>,
    seen: materials::Seen<'a>,
    /// The side of the edge met exactly on which everything is asked, else as the ray is cast.
    side: Option<&'b Turned<'b>>,
}

/// The plane of the cell grid in which `ray` met `h`, a face of a cell; none where it met no such.
fn face_met(h: &Hit<Full>, ray: &Ray) -> Option<Plane> {
    let n = h.part::<Orientation>();
    let a = n.iter().position(|x| x.abs() == 1.0)?;
    let plane = (a, h.cell[a] + i32::from(n[a] > 0.0));
    (reached(ray, plane) == h.t).then_some(plane)
}

impl Node {
    /// What `see` makes of a pixel on a side of the edges its ray meets (none: as it is cast), its
    /// first hit `first` along it: as it is cast, or where that is left free on any side, `through`
    /// the ray without rounding.
    fn on_each_side(&self, first: f32, through: impl Fn() -> Option<Through>, see: impl Fn(Option<&Turned>) -> Rgb) -> Rgb {
        let cast = see(None);
        let free = if self.any_side && self.features.holds::<Lighted>() { through() } else { None };
        let Some(through) = free.filter(|t| t.meets_an_edge(first + 1.0)) else { return cast };
        let answers = allowed(vec![cast], Turned::each(&through).map(|side| vec![see(Some(&side))]), distinct);
        ray_query::ranked(&answers, self.rank).unwrap_or(cast)
    }

    /// The colour of one surface, hit `h` met along `ray`: a miss shows the sky; else the light of
    /// the sky's side, as far as the sky is open there, and of each light, its share seen from the
    /// hit point; and the light arriving there from other surfaces, the sky then taken as open.
    /// Without lighting, its material's colour, a miss black.
    fn surface<L: Shares + ?Sized, O: Openness + ?Sized, A: Arriving + ?Sized>(&self, h: &Hit<Full>, ray: &Ray, a: &Around<L, O, A>) -> Rgb {
        let Some(asks) = a.asks else {
            return Rgb(if h.material == 0 { [0.0; 3] } else { a.seen.surface(h, a.list) });
        };
        if h.material == 0 {
            return Rgb(asks.sky.sky);
        }
        let (n, c) = (h.part::<Orientation>(), a.seen.surface(h, a.list));
        let p = direct::point(direct::at(ray, h.t), n);
        let p = a.side.zip(face_met(h, ray)).map_or(p, |(side, plane)| side.beside(plane, p));
        let lit = |open| direct::lit(c, n, asks.sky, open, asks.lights, p, self.faintest, |which, _, _| light_share::per_colour(asks.share, asks.coloured, p, which, a.px));
        match (asks.arriving, asks.openness) {
            (Some(others), _) => {
                let (own, brought) = (lit(1.0), others.arriving(p, n, a.px));
                Rgb([0, 1, 2].map(|k| own[k] + c[k] * brought[k]))
            }
            (None, Some(sky)) => lit(sky.open(p, n, a.px)),
            (None, None) => lit(1.0),
        }
    }
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits and of
/// the query it calls, so the build names the types: [`holds`]). The sky's light, the lights and
/// their shares are given only with lighting, how open the sky is with occlusion too, the light
/// arriving with bounces too, the query and the light let through only
/// with transparency.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<
    O: Members, I: Set, C: Camera + ?Sized, L: Shares + ?Sized, N: Openness + ?Sized, A: Arriving + ?Sized, M: Stretches + ?Sized,
    Q: RayQuery<I> + ?Sized, F: Members,
>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: Option<&Lights>,
    ls: Option<&lights::Value>,
    cam: &C,
    share: Option<&L>,
    openness: Option<&N>,
    arriving: Option<&A>,
    stretch: Option<&M>,
    query: Option<&Q>,
    f: F,
    seen: materials::Seen,
    transmission: Option<&transmission::Value>,
) -> Rgb {
    let panes = query.and_then(|q| lit_shading::panes(q, transmission, seen.textures(), node.layers));
    let asks = Asks::of(l, ls, share, f.holds::<Coloured>(), openness, arriving);
    let first: &Ray = &cam.ray(px, extent);
    let media = lit_shading::between(stretch, node.media, first, px);
    node.on_each_side(h.t, || cam.exact(px, extent), |side| {
        let a = Around { px, list, asks: asks.as_ref(), seen, side };
        through(h, first, panes.as_ref(), |gone| node.far - gone, |met, i, c| media.as_ref().map_or(c, |m| m.arrives(met, i, c)), |h, ray| node.surface(h, ray, &a))
    })
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, L: Shares, N: Openness, A: Arriving, M: Stretches, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: Option<&Lights>, ls: Option<&lights::Value>, cam: &C, share: Option<&L>,
    openness: Option<&N>, arriving: Option<&A>, stretch: Option<&M>, query: Option<&Q>) -> Rgb;
    []; [lighting: Lighted, occlusion: Occluded, bounces: Bounced, coloured_shadows: Coloured, transparency: Transparent => ref transmission: &transmission::Value,
    media_between_surfaces: Between]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        lit_shading::run(io, self.features, |px, h, ray, i: &Inputs| {
            let media = i.media(self.media, ray, px);
            let arrives = |met: &[_], i, c| media.as_ref().map_or(c, |m| m.arrives(met, i, c));
            self.on_each_side(h.t, || i.camera.exact(px, i.extent), |side| {
                let a = Around { px, list: i.list, asks: i.asks.as_ref(), seen: i.seen, side };
                through::<_, Behind, _, _>(h, ray, i.panes(self.layers).as_ref(), |gone| self.far - gone, arrives, |h, ray| self.surface(h, ray, &a))
            })
        });
    }
}

pub type Is<'s> = crate::nodes::lit_shading::LitShading<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: lit_shading::ports(),
        outputs: vec![lit_shading::colour()],
        knobs: vec![layers_knob(), EDGE.knob(), ray_query::rank_knob()],
        functions: vec![lit_shading::function(vec!["scalar"])],
        code: vec![("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", "hits", "query"); []; [lighting, occlusion, bounces, coloured_shadows, transparency, media_between_surfaces]))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases { covers: vec![mr_core::Covers::of(EDGE)], rank: Some(ray_query::RANK), ..Default::default() },
        ..Component::new(
            "Reference: per surface the material's colour times the side's light, plus per light times its strength, n . toward and the share of it seen from the hit point, as the node giving the shares says, plus (with bounces) times the light arriving there from other surfaces, else (with occlusion) the side's light dimmed by how open the sky is there, as the nodes giving them say; sky on a miss; without lighting the material's colour, black on a miss; with transparency the surfaces met composited back to front in f64.",
            mr_core::node_maker(|k| {
                let features = mr_core::made_with::<holds::Features>(k);
                Box::new(Node { layers: layers(k), far: lit_shading::far(k, features), faintest: lights::faintest(k), media: lit_shading::media(k, features), features, any_side: k.get("edge") > 0.0, rank: k.get("rank") as usize })
            }),
        )
    })
}

/// Made without some of its features, the node gives the answers of the rest: each set's its own
/// (those with every feature are the ones it is trusted by).
#[cfg(test)]
#[test]
fn each_feature_left_out_gives_its_answers() {
    let without = [
        ("transparency", known::opaque()), ("coloured_shadows", known::grey()), ("lighting", known::unlit()),
        ("media_between_surfaces", known::clear()),
    ];
    for (without, answers) in without {
        let c = component();
        let new = c.new.clone();
        let c = Component { new: mr_core::node_maker(move |k| new(&mr_core::Knobs { without: vec![without], ..k.clone() })), ..c };
        for k in answers {
            mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("without {without}: {e}"));
        }
    }
}
