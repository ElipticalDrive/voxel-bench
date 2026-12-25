//! The view's colours seen through the world's media lit by its lights (node type `medium`,
//! subtype `medium` `seen_through`, light shafts), whether a light is seen being found once per
//! box of the view's volume rather than once per part of each pixel's ray (Wronski, "Volumetric
//! fog: unified, compute shader based solution to atmospheric scattering", SIGGRAPH 2014). The
//! sum over the parts of a ray is the one its type shares ([`medium::through`]): each part's
//! share of light by the medium's own depth, a light's strength read at the middle of the span.
//!
//! The boxes: `tile` by `tile` pixels of the view (fewer at its right and bottom ends) by
//! `slices` slices in t along the rays, slice k from [`medium::FAR`] (k / slices)^2 to
//! [`medium::FAR`] ((k + 1) / slices)^2, so thinner near the eye. Per box and light one shadow
//! ray, from the point at the middle of the slice's t on the ray of the tile's middle pixel.
//! A part of a pixel's ray sees a light where the box holding the part's middle does. A part
//! beyond the last slice (a surface farther than [`medium::FAR`]) is in no box: it casts its own
//! shadow ray. Lossy by design: a box's one point stands for all of it, so a shaft's edge is
//! as coarse as the boxes, and a box whose point lies inside a surface is dark in front of it too.
//!
//! Two functions: `inject`, once a frame, casts the boxes' rays and keeps what they saw as the
//! node's state, nothing without the feature `media`; `shafts`, per pixel, reads it. Scalar, by
//! its node object and built together by its element functions.
#[cfg(test)]
mod tests;

use crate::edges::{
    camera::{self, Camera},
    camera_data::View,
    field,
    ray_query::{self, Plain, RayQuery},
    the_world::lighting::{lights, media, sky::{self, sun}},
};
use crate::image::Rgb;
use crate::nodes::medium::{self, FAR};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Members, Ray, Read, Spacing, Write};

/// The boxes of the view's volume and which lights each sees.
struct Boxes {
    /// The pixels along each side of a tile.
    tile: u32,
    /// The slices of a tile.
    slices: u32,
    /// The tiles in a row of the view.
    across: u32,
    /// The lights of the list.
    lights: usize,
    /// Whether a box sees a light: by row of tiles, tile, slice, then light in the list's order.
    seen: Vec<bool>,
}

impl Boxes {
    /// The boxes of a tile's side and a number of slices, holding nothing yet.
    fn new(tile: u32, slices: u32) -> Self {
        Boxes { tile, slices, across: 0, lights: 0, seen: vec![] }
    }

    /// The middle of slice `k` in t.
    fn middle(&self, k: u32) -> f32 {
        FAR * (k * k + (k + 1) * (k + 1)) as f32 / (2 * self.slices * self.slices) as f32
    }

    /// Casts every box's rays towards the lights `ls`, for a view of `extent` pixels.
    fn cast<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized>(&mut self, extent: [u32; 2], ls: &[lights::Light], cam: &C, query: &Q) {
        let tiles = extent.map(|n| n.div_ceil(self.tile));
        // The middle pixel of the tile `at` along an axis of `n` pixels.
        let pixel = |at: u32, n: u32| (at * self.tile + ((at + 1) * self.tile).min(n)) / 2;
        let mut seen = std::mem::take(&mut self.seen);
        seen.clear();
        for y in 0..tiles[1] {
            for x in 0..tiles[0] {
                let ray: &Ray = &cam.ray([pixel(x, extent[0]), pixel(y, extent[1])], extent);
                for k in 0..self.slices {
                    let p = sun::at(ray, self.middle(k));
                    seen.extend(ls.iter().map(|light| medium::sees(query, light, p)));
                }
            }
        }
        (self.across, self.lights, self.seen) = (tiles[0], ls.len(), seen);
    }

    /// Whether the box holding `t` along the ray of pixel `px` sees light `i` of the list; `None`
    /// beyond the last slice.
    #[inline]
    fn sees(&self, px: [u32; 2], t: f32, i: usize) -> Option<bool> {
        let k = (self.slices as f32 * (t / FAR).sqrt()) as u32;
        let tile = px[1] / self.tile * self.across + px[0] / self.tile;
        (k < self.slices).then(|| self.seen[(tile * self.slices + k) as usize * self.lights + i])
    }
}

/// The node: the parts of a ray, how strong a light counts (`lights::faintest`), the features it
/// is made with and its state, the frame's boxes.
pub struct Node {
    steps: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
    boxes: Boxes,
}

/// Finds which lights the frame's boxes see, for scalar code built together and its node's own
/// `call` alike; nothing where the node is made without media.
#[inline]
pub fn inject<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized>(
    node: &mut Node, view: &View, ls: &lights::Value, cam: &C, query: &Q, ms: Option<&media::Value>,
) {
    if ms.is_some() {
        node.boxes.cast([view.w, view.h], ls, cam, query);
    }
}

/// The colour `c` of pixel `px` seen along `ray` through every medium of `ms` in turn, a light
/// seen as the boxes say.
fn seen<Q: RayQuery<Plain> + ?Sized>(node: &Node, px: [u32; 2], c: Rgb, ray: &Ray, ms: &[media::Medium], ls: &[lights::Light], query: &Q) -> Rgb {
    medium::seen(c, ray, ms, node.steps, ls, node.faintest, query, |i, light, t, p| {
        node.boxes.sees(px, t, i).unwrap_or_else(|| medium::sees(query, light, p))
    })
}

/// `shafts` per pixel, for scalar code built together: the colour given seen along the camera's
/// ray through the world's media where the node is made with them, else as it is; generic over
/// the camera and the query, either compiled in where the build gives it as its provider's own
/// value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shafts<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized, F: Members>(
    node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb, ls: &lights::Value, cam: &C, query: &Q, _: F,
    ms: Option<&media::Value>,
) -> Rgb {
    ms.map_or(*c, |ms| seen(node, px, *c, &cam.ray(px, extent), ms, ls, query))
}
crate::featured::featured!(shafts<C: Camera, Q: RayQuery<Plain>>(node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    ls: &lights::Value, cam: &C, query: &Q) -> Rgb; [media: medium::Mediated => ref ms: &media::Value]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let cam: &camera::Value = io.input(4);
            inject(self, io.input(1), io.input(3), &**cam, &ray_query::input(io, 5), io.input_if(6));
        } else {
            medium::run(io, self.features, |c, ray, i| seen(self, i.px, c, ray, i.media, i.lights, i.query));
        }
    }
}

/// A knob of whole numbers from `range.0` to `range.1`, by its logarithm.
const fn knob(name: &'static str, default: f64, range: (f64, f64), doc: &'static str) -> KnobDecl {
    KnobDecl { name, default, doc, range: Some(range), step: 1.0, spacing: Spacing::Logarithmic, ..KnobDecl::NONE }
}

pub type Is<'s> = crate::nodes::medium::Medium<'s>;

pub fn component() -> Component {
    let mut shafts = medium::function("shafts", vec!["scalar"]);
    shafts.reads.insert(0, Read::State);
    let reads = [(1, Access::AtAny), (3, Access::AtAny), (4, Access::Calls), (5, Access::Calls), (6, Access::AtAny)];
    let inject = FnDecl {
        reads: reads.map(|(input, how)| Read::Input { input, how }).to_vec(),
        writes: vec![Write::State],
        apis: vec!["scalar"],
        ..FnDecl::new("inject", Domain::Once)
    };
    let mut knobs = sky::knobs::SUNLIT_MEDIUM.to_vec();
    knobs.extend([
        knob("tile", 8.0, (4.0, 32.0), "how many pixels along each side of a box of the view's volume, whose lights are found once"),
        knob("slices", 32.0, (8.0, 64.0), "how many boxes one behind another, thinner near the eye"),
    ]);
    crate::featured::by_view(Component {
        inputs: medium::ports(sky::seen_through::port("sky")),
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs,
        functions: vec![inject, shafts],
        code: vec![("scalar", crate::featured::featured_code!("shafts, inject"; [media]))],
        meta: &[("is", "technique"), ("medium", "seen_through")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The colour given seen through the world's media, each over the span of the camera's ray its box holds: times exp(-optical depth), plus each light's strength times the medium's scattering share times the shares of 1 - exp(-optical depth) of the span's parts lying in a box of the view's volume (a tile of pixels by a slice of depth) that sees the light, found once a frame per box (lossy: a box's one point for all it holds); up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| {
                let whole = |name| k.get(name).max(1.0) as u32;
                Box::new(Node {
                    steps: medium::steps(k),
                    faintest: lights::faintest(k),
                    features: mr_core::made_with::<holds::Features>(k),
                    boxes: Boxes::new(whole("tile"), whole("slices")),
                })
            }),
        )
    })
}
