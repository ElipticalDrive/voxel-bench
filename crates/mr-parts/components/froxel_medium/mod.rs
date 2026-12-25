//! The view's colours seen through the world's media lit by its lights (node type `medium`,
//! subtype `medium` `seen_through`, light shafts), how much of a light is seen being found once per
//! box of the view's volume rather than once per part of each pixel's ray (Wronski, "Volumetric
//! fog: unified, compute shader based solution to atmospheric scattering", SIGGRAPH 2014). The
//! sum over the parts of a ray is the one its type shares ([`medium::through`]): each part's
//! share of light by the medium's own depth, a light's strength read at the middle of the span.
//!
//! The boxes: `tile` by `tile` pixels of the view (fewer at its right and bottom ends) by
//! `slices` slices in t along the rays, slice k from [`medium::FAR`] (k / slices)^2 to
//! [`medium::FAR`] ((k + 1) / slices)^2, so thinner near the eye. Per box and light one share,
//! asked of the node giving them for the point at the middle of the slice's t on the ray of the
//! tile's middle pixel (one number, or per colour with the feature `coloured_shadows`).
//! A part of a pixel's ray sees of a light the share the box holding the part's middle does. A part
//! beyond the last slice (a surface farther than [`medium::FAR`]) is in no box: the share is asked
//! for its own middle. Lossy by design: a box's one point stands for all of it, so a shaft's edge is
//! as coarse as the boxes, and a box whose point lies inside a surface is dark in front of it too.
//!
//! Two functions: `inject`, once a frame, asks the boxes' shares and keeps them as the node's state, nothing without the feature `media`; `shafts`, per pixel, reads it. Scalar, by
//! its node object and built together by its element functions.
#[cfg(test)]
mod tests;

use crate::edges::{
    camera::{self, Camera},
    camera_data::View,
    field,
    light_share::{self, Coloured, Shares},
    ray_query::{Plain, RayQuery},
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
    /// The share of a light a box sees: by row of tiles, tile, slice, light in the list's order,
    /// then colour where `coloured`, else one number for all.
    seen: Vec<f32>,
    coloured: bool,
}

impl Boxes {
    /// The boxes of a tile's side and a number of slices, holding nothing yet; a share of each
    /// colour where `coloured`.
    fn new(tile: u32, slices: u32, coloured: bool) -> Self {
        Boxes { tile, slices, across: 0, lights: 0, seen: vec![], coloured }
    }

    /// The middle of slice `k` in t.
    fn middle(&self, k: u32) -> f32 {
        FAR * (k * k + (k + 1) * (k + 1)) as f32 / (2 * self.slices * self.slices) as f32
    }

    /// Asks `share` of every box how much of each of `lights` lights it sees, for a view of `extent`
    /// pixels.
    fn ask<C: Camera + ?Sized, L: Shares + ?Sized>(&mut self, extent: [u32; 2], lights: usize, cam: &C, share: Option<&L>) {
        let tiles = extent.map(|n| n.div_ceil(self.tile));
        // The middle pixel of the tile `at` along an axis of `n` pixels.
        let pixel = |at: u32, n: u32| (at * self.tile + ((at + 1) * self.tile).min(n)) / 2;
        let mut seen = std::mem::take(&mut self.seen);
        seen.clear();
        for y in 0..tiles[1] {
            for x in 0..tiles[0] {
                let px = [pixel(x, extent[0]), pixel(y, extent[1])];
                let ray: &Ray = &cam.ray(px, extent);
                for k in 0..self.slices {
                    let p = sun::at(ray, self.middle(k));
                    for which in 0..lights {
                        let share = medium::share(share, self.coloured, px, which, p);
                        seen.extend(&share[..if self.coloured { 3 } else { 1 }]);
                    }
                }
            }
        }
        (self.across, self.lights, self.seen) = (tiles[0], lights, seen);
    }

    /// The share of light `i` of the list, per colour, the box holding `t` along the ray of pixel
    /// `px` sees; `None` beyond the last slice.
    #[inline]
    fn sees(&self, px: [u32; 2], t: f32, i: usize) -> Option<[f32; 3]> {
        let k = (self.slices as f32 * (t / FAR).sqrt()) as u32;
        let tile = px[1] / self.tile * self.across + px[0] / self.tile;
        (k < self.slices).then(|| {
            let at = (tile * self.slices + k) as usize * self.lights + i;
            if self.coloured { [0, 1, 2].map(|c| self.seen[3 * at + c]) } else { [self.seen[at]; 3] }
        })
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

/// Finds how much of each light the frame's boxes see, for scalar code built together and its node's
/// own `call` alike; nothing where the node is made without media.
#[inline]
pub fn inject<C: Camera + ?Sized, L: Shares + ?Sized>(
    node: &mut Node, view: &View, ls: &lights::Value, cam: &C, share: Option<&L>, ms: Option<&media::Value>,
) {
    if ms.is_some() {
        node.boxes.ask([view.w, view.h], ls.len(), cam, share);
    }
}

/// The colour `c` of pixel `px` seen along `ray` through every medium of `ms` in turn, of a light
/// the share the boxes say, beyond them `share`.
#[allow(clippy::too_many_arguments)]
fn seen<Q: RayQuery<Plain> + ?Sized, L: Shares + ?Sized>(
    node: &Node, px: [u32; 2], c: Rgb, ray: &Ray, ms: &[media::Medium], ls: &[lights::Light], query: &Q, share: Option<&L>,
) -> Rgb {
    let boxes = &node.boxes;
    medium::seen(c, ray, ms, node.steps, ls, node.faintest, query, |which, t, p| {
        boxes.sees(px, t, which).unwrap_or_else(|| medium::share(share, boxes.coloured, px, which, p))
    })
}

/// `shafts` per pixel, for scalar code built together: the colour given seen along the camera's
/// ray through the world's media where the node is made with them, else as it is; generic over
/// the camera, the query and the shares, each compiled in where the build gives it as its provider's
/// own value. The shares are given only with media.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shafts<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized, L: Shares + ?Sized, F: Members>(
    node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb, ls: &lights::Value, cam: &C, query: &Q, share: Option<&L>, _: F,
    ms: Option<&media::Value>,
) -> Rgb {
    ms.map_or(*c, |ms| seen(node, px, *c, &cam.ray(px, extent), ms, ls, query, share))
}
crate::featured::featured!(shafts<C: Camera, Q: RayQuery<Plain>, L: Shares>(node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    ls: &lights::Value, cam: &C, query: &Q, share: Option<&L>) -> Rgb; [media: medium::Mediated => ref ms: &media::Value, coloured_shadows: Coloured]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let cam: &camera::Value = io.input(4);
            let share = io.input_if::<light_share::Value>(medium::SHARE).map(light_share::open);
            inject(self, io.input(1), io.input(3), &**cam, share, io.input_if(medium::SHARE + 1));
        } else {
            medium::run_lit(io, self.features, |c, ray, i| seen(self, i.px, c, ray, i.media, i.lights, i.query, i.share));
        }
    }
}

/// A knob of whole numbers from `range.0` to `range.1`, by its logarithm.
const fn knob(name: &'static str, default: f64, range: (f64, f64), doc: &'static str) -> KnobDecl {
    KnobDecl { name, default: Some(default), doc, range: Some(range), step: 1.0, spacing: Spacing::Logarithmic, ..KnobDecl::NONE }
}

pub type Is<'s> = crate::nodes::medium::Medium<'s>;

pub fn component() -> Component {
    let mut shafts = medium::function("shafts", vec!["scalar"]);
    shafts.reads.insert(0, Read::State);
    let reads = [(1, Access::AtAny), (3, Access::AtAny), (4, Access::Calls), (medium::SHARE, Access::Calls), (medium::SHARE + 1, Access::AtAny)];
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
        inputs: medium::ports_lit(sky::seen_through::port("sky")),
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs,
        functions: vec![inject, shafts],
        code: vec![("scalar", crate::featured::featured_code!("shafts, inject"; [media, coloured_shadows]))],
        meta: &[("is", "technique"), ("medium", "seen_through")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The colour given seen through the world's media, each over the span of the camera's ray its box holds: times exp(-optical depth), plus each light's strength times the medium's scattering share times the shares of 1 - exp(-optical depth) of the span's parts, each times the share of the light seen by the box of the view's volume (a tile of pixels by a slice of depth) it lies in, asked once a frame per box of the node giving the shares (lossy: a box's one point for all it holds); up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| {
                let whole = |name| k.get(name).max(1.0) as u32;
                let features = mr_core::made_with::<holds::Features>(k);
                let boxes = Boxes::new(whole("tile"), whole("slices"), features.holds::<Coloured>());
                Box::new(Node { steps: medium::steps(k), faintest: lights::faintest(k), features, boxes })
            }),
        )
    })
}
