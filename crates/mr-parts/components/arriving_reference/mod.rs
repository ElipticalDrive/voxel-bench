//! The reference of the light arriving from other surfaces, as plainly as it is stated ([`Brought`]'s
//! `arriving`): from the point along the direction [`drawn`] for the pixel and frame, negated where
//! it points behind the surface (n . d < 0), up to the knob `reach` times it: the sky where it
//! meets nothing, else what it meets, oriented as the hit states, lit as `sky::sun::lit` states it
//! at p + d t moved off the face, each light by its share asked there, one number or
//! with the feature `coloured_shadows` one per colour,
//! bouncing no further. It is stopped by every surface. With the feature `textures` the colour of
//! what it meets is the texel at the place on the side met where its material has a picture there, with the
//! feature `mesh_textures` of a triangle the texel at the place the hit states.
//! Beside it the truth that one ray estimates: the mean of the same light over every direction of
//! the surface's side ([`directions::about`], as dense as the cosine to its orientation; over the
//! whole sphere where it has none), as far as the view's lights reach (`lights::far`), whatever the pixel, frame and seed.
mod known;

use crate::edges::{
    arriving_light::Arriving,
    light_share::{self, Coloured, Shares},
    ray_query::{self, Finds, MeshTextured, Orientation},
    the_world::{lighting::{lights, sky::{knobs, sun, Lights}}, materials::{self, Kept}},
};
use crate::directions;
use crate::nodes::arriving_lights::{self, Around};
use crate::random::hash;
use mr_core::{Component, DynNode, FnDecl, Io, Members, Out, Port, Ray, Read, Write};

/// The direction drawn for pixel `px` in frame `frame`: s = hash(seed ^ hash(x ^ hash(y ^
/// hash(frame)))), then per component s = hash(s) and the component (s >> 8) / 2^23 - 1.
fn drawn(seed: u32, px: [u32; 2], frame: u32) -> [f32; 3] {
    let mut s = hash(seed ^ hash(px[0] ^ hash(px[1] ^ hash(frame))));
    let mut d = [0.0; 3];
    for c in &mut d {
        s = hash(s);
        *c = (s >> 8) as f32 / 8_388_608.0 - 1.0;
    }
    d
}

/// The node: its seed, how far its rays go, the frame's number (how many frames `advance` began),
/// how strong a light counts (`lights::faintest`) and the features it is made with.
pub struct Node {
    seed: u32,
    reach: f32,
    frame: u32,
    faintest: f32,
    /// How far the truth's rays go: as far as the lights of the view reach.
    far: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// A new frame begins: its bounces drawn anew.
#[inline]
pub fn advance(node: &mut Node) {
    node.frame = node.frame.wrapping_add(1);
}

/// Which directions the light is found along: the one drawn for the pixel by the seed in the
/// frame, as far as the reach says; or every one, the truth, as `far` as the view's lights reach.
enum Along {
    Drawn { seed: u32, reach: f32, frame: u32 },
    All { far: f32 },
}

/// The light arriving, asked at any point.
pub struct Brought<Q, L, F> {
    around: Around<Q, L, F>,
    faintest: f32,
    along: Along,
}

impl<Q: Finds, L: Shares, F: Members> Arriving for Brought<Q, L, F> {
    /// The mean over every direction is summed in f64. The share of a light where direction i of
    /// them meets something is asked for pixel (i, 0), not the asker's: a technique drawing places
    /// across a light by the pixel then draws others for each direction, the same for every asker.
    fn arriving(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> [f32; 3] {
        let back = |dir, reach, px| back(&self.around, &Ray { origin: p, dir }, reach, self.faintest, px);
        match self.along {
            Along::Drawn { seed, reach, frame } => {
                let d = drawn(seed, px, frame);
                back(if n[0] * d[0] + n[1] * d[1] + n[2] * d[2] < 0.0 { d.map(|v| -v) } else { d }, reach, px)
            }
            Along::All { far } => {
                let ways = directions::about(n);
                let all = ways.len() as f64;
                let sum = (0..).zip(ways).fold([0.0; 3], |sum, (i, dir)| {
                    let light = back(dir, far, [i, 0]);
                    [0, 1, 2].map(|k| sum[k] + f64::from(light[k]))
                });
                sum.map(|s| (s / all) as f32)
            }
        }
    }
}

/// The light coming back along `ray`: of what it meets up to `reach`, the shares of the lights
/// there asked for pixel `px`; the sky where it meets nothing.
fn back<Q: Finds, L: Shares, F: Members>(a: &Around<Q, L, F>, ray: &Ray, reach: f32, faintest: f32, px: [u32; 2]) -> [f32; 3] {
    let Some(met) = a.met(ray, reach) else { return a.sky.sky };
    let q = sun::at(ray, met.t);
    let m = met.part::<Orientation>();
    let spot = ray_query::spot_on(&met, ray, m);
    let (c, off) = (a.pictures.seen().surface(spot, &a.list), sun::point(q, m));
    let share = |which| light_share::per_colour(&a.share, a.features.holds::<Coloured>(), off, which, px);
    sun::lit(c, m, &a.sky, 1.0, &a.lights, off, faintest, |which, _, _| share(which)).0
}

/// Its light, for scalar code built together (the query and the shares compiled in where the build
/// gives them as their providers' own values) and its node's own `call` alike.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn arriving<Q: Finds, L: Shares, F: Members>(
    node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L, features: F, pictures: Kept,
) -> Brought<Q, L, F> {
    let around = Around { list: list.clone(), sky: *sky, lights: lights.clone(), query, share, features, pictures };
    Brought { around, faintest: node.faintest, along: Along::Drawn { seed: node.seed, reach: node.reach, frame: node.frame } }
}

/// Its truth, as [`arriving`] its light.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn truth<Q: Finds, L: Shares, F: Members>(
    node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L, features: F, pictures: Kept,
) -> Brought<Q, L, F> {
    let around = Around { list: list.clone(), sky: *sky, lights: lights.clone(), query, share, features, pictures };
    Brought { around, faintest: node.faintest, along: Along::All { far: node.far } }
}
materials::kept_featured!(arriving, truth<Q: Finds, L: Shares>(node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L) -> Brought<Q, L, F>;
    []; [coloured_shadows: Coloured, mesh_textures: MeshTextured]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => advance(self),
            1 => arriving_lights::run(io, 0, self.features, |list, sky, ls, query, share, pics| arriving(self, list, sky, ls, query, share, self.features, pics)),
            _ => arriving_lights::run(io, 1, self.features, |list, sky, ls, query, share, pics| truth(self, list, sky, ls, query, share, self.features, pics)),
        }
    }
}

pub type Is<'s> = crate::nodes::arriving_lights::ArrivingLights<'s>;

pub fn component() -> Component {
    let mut functions = arriving_lights::functions(vec!["scalar"]);
    let own = &functions[1];
    // It reads no state: the same whatever the frame.
    let reads = own.reads.iter().filter(|r| !matches!(r, Read::State)).cloned().collect();
    functions.push(FnDecl { name: "truth", reads, writes: vec![Write::Output { port: 1, how: Out::Callable }], ..own.clone() });
    crate::featured::by_view(Component {
        inputs: arriving_lights::ports(),
        outputs: vec![arriving_lights::arriving(), Port { name: "truth", ..arriving_lights::arriving() }.truth_of("arriving")],
        knobs: knobs::BOUNCES.to_vec(),
        functions,
        code: vec![("scalar", materials::kept_code!("arriving" and "truth, advance"; []; [coloured_shadows, mesh_textures]))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: along a direction drawn per pixel and frame, turned to the surface's side, what the surface met gives back, each light by its share seen from there; the sky where nothing is met; its truth the mean over every direction.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    seed: k.get("seed") as u32,
                    reach: k.get("reach") as f32,
                    frame: 0,
                    faintest: lights::faintest(k),
                    far: lights::far(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}

/// The truth goes as far as the view's lights reach: a lid 100 away is met at 1000, not at 50.
#[cfg(test)]
#[test]
fn the_truth_reaches_as_far_as_the_view_s_lights() {
    let c = component();
    let new = c.new.clone();
    let nearer = move |k: &mr_core::Knobs| {
        let recompiling = k.recompiling.iter().map(|&(n, v)| (n, if n == "light_reach" { 50.0 } else { v })).collect();
        new(&mr_core::Knobs { recompiling, ..k.clone() })
    };
    let near = Component { new: mr_core::node_maker(nearer), ..c.clone() };
    let [met, past] = [true, false].map(known::lid);
    assert!(mr_core::known::run(&c, &met).is_ok() && mr_core::known::run(&c, &past).is_err());
    assert!(mr_core::known::run(&near, &past).is_ok() && mr_core::known::run(&near, &met).is_err());
}

/// Made without some of its features, the node gives the answers of the rest: a share one number
/// without coloured shadows.
#[cfg(test)]
#[test]
fn without_coloured_shadows_a_share_is_one_number() {
    let c = component();
    let new = c.new.clone();
    let c = Component { new: mr_core::node_maker(move |k| new(&mr_core::Knobs { without: vec!["coloured_shadows"], ..k.clone() })), ..c };
    for k in known::grey() {
        mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Before a wall over the half of the hemisphere towards +x the mean of the one direction's light
/// over 4096 pixels is the truth within four deviations of so many draws; of directions drawn
/// towards +x alone it is far off: what a contract drawing the same cannot show.
#[cfg(test)]
#[test]
fn directions_drawn_wrongly_are_far_from_the_truth() {
    let wall = |d: [f32; 3]| f64::from(u8::from(d[0] > 0.0));
    let up = [0.0, 1.0, 0.0];
    let truth = directions::about(up).map(wall).sum::<f64>() / directions::about(up).len() as f64;
    let pixels = 4096;
    let mean = |of: &dyn Fn([f32; 3]) -> [f32; 3]| (0..pixels).map(|i| wall(of(drawn(1, [i % 64, i / 64], 0)))).sum::<f64>() / f64::from(pixels);
    let limit = 4.0 * 0.5 / f64::from(pixels).sqrt();
    let (right, wrong) = (mean(&|d| d), mean(&|d| [d[0].abs(), d[1], d[2]]));
    assert!((right - truth).abs() <= limit, "drawn {right}, truly {truth}");
    assert!((wrong - truth).abs() > 10.0 * limit, "drawn to one side {wrong}, truly {truth}");
}
