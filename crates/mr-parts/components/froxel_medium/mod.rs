//! What the world's media do to the light over a stretch of a ray, lit by the world's lights (node
//! type `medium_stretches`, subtype `scattering` `seen_through`, light shafts), how much of a light is
//! seen being found once per box of the view's volume rather than once per part of each stretch
//! (Wronski, "Volumetric fog: unified, compute shader based solution to atmospheric scattering",
//! SIGGRAPH 2014). The sum over the parts of a stretch is the one its type shares
//! ([`medium_stretches::through`]): each part's share of light by the medium's own depth, a light's
//! strength read at the middle of the stretch.
//!
//! The boxes: `tile` by `tile` pixels of the view (fewer at its right and bottom ends) by
//! `slices` slices in t along the rays, slice k from f (k / slices)^2 to
//! f ((k + 1) / slices)^2, f how far media are gathered (`bodies::far`), so thinner near the eye.
//! Per box and light one share, asked of the node
//! giving them for the point at the middle of the slice's t on the ray of the tile's middle pixel
//! (one number, or per colour with the feature `coloured_shadows`). A part of a stretch of a
//! pixel's ray sees of a light the share the box holding the part's middle does. A part beyond the
//! last slice (a stretch asked for beyond f) is in no box: the share is asked for its own middle.
//! Lossy by design: a box's one point stands for all of it, so a shaft's edge is as coarse as the
//! boxes, and a box whose point lies inside a surface is dark in front of it too.
//!
//! Two functions: `inject`, once a frame, asks the boxes' shares and keeps them as the node's
//! state; `stretch`, asked over any stretch, reads it. Without the feature `lighting` nothing is
//! scattered in: the lights and their shares are then no inputs, `inject` asks and keeps nothing.
//! Scalar.
#[cfg(test)]
mod tests;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::View,
    light_share::{self, Coloured, Shares},
    medium_stretch::{self, Seen, Stretches},
    ray_query::bodies,
    the_world::lighting::{lights, media, sky::{self, direct, Lighted}},
};
use crate::nodes::medium_stretches::{self, CAMERA, LIGHTS, LIT, MEDIA, SHARE, VIEW};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Members, Ray, Read, Spacing, Write};

/// The boxes of the view's volume and which lights each sees.
struct Boxes {
    /// The pixels along each side of a tile.
    tile: u32,
    /// The slices of a tile.
    slices: u32,
    /// How far from the eye they reach.
    far: f32,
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
    /// The boxes of a tile's side and a number of slices up to `far`, holding nothing yet; a share
    /// of each colour where `coloured`.
    fn new(tile: u32, slices: u32, far: f32, coloured: bool) -> Self {
        Boxes { tile, slices, far, across: 0, lights: 0, seen: vec![], coloured }
    }

    /// The middle of slice `k` in t.
    fn middle(&self, k: u32) -> f32 {
        self.far * (k * k + (k + 1) * (k + 1)) as f32 / (2 * self.slices * self.slices) as f32
    }

    /// Asks `share` of every box how much of each of `lights` lights it sees, for a view of `extent`
    /// pixels.
    fn ask<C: Camera + ?Sized, L: Shares + ?Sized>(&mut self, extent: [u32; 2], lights: usize, cam: &C, share: &L) {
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
                    let p = direct::at(ray, self.middle(k));
                    for which in 0..lights {
                        let share = light_share::per_colour(share, self.coloured, p, which, px);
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
        let k = (self.slices as f32 * (t / self.far).sqrt()) as u32;
        let tile = px[1] / self.tile * self.across + px[0] / self.tile;
        (k < self.slices).then(|| {
            let at = (tile * self.slices + k) as usize * self.lights + i;
            if self.coloured { [0, 1, 2].map(|c| self.seen[3 * at + c]) } else { [self.seen[at]; 3] }
        })
    }
}

/// The node: the parts of a stretch, how strong a light counts (`lights::faintest`), the features
/// it is made with, the side of a tile and the slices, and its state, the frame's boxes.
pub struct Node {
    steps: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
    tile: u32,
    slices: u32,
    boxes: Arc<Boxes>,
}

/// Finds how much of each light the frame's boxes see (nothing without lighting), for scalar code built together and its node's
/// own `call` alike.
#[inline]
pub fn inject<C: Camera + ?Sized, L: Shares + ?Sized, F: Members>(node: &mut Node, view: &View, cam: &C, ls: Option<&lights::Value>, share: Option<&L>, f: F) {
    let Some((ls, share)) = ls.zip(share) else { return };
    let mut boxes = Boxes::new(node.tile, node.slices, node.boxes.far, f.holds::<Coloured>());
    boxes.ask([view.w, view.h], ls.len(), cam, share);
    node.boxes = Arc::new(boxes);
}

/// Its media lit by the world's lights (only with lighting), of a light the share the frame's boxes
/// say, beyond them the share given beside the lights, asked over any stretch.
pub struct Boxed<L> {
    media: media::Value,
    lit: Option<(lights::Value, L)>,
    steps: u32,
    faintest: f32,
    boxes: Arc<Boxes>,
}

impl<L: Shares> Stretches for Boxed<L> {
    #[inline]
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, px: [u32; 2]) -> Seen {
        let Some(m) = medium_stretches::found(&self.media, which, length) else { return Seen::CLEAR };
        let Some((ls, share)) = &self.lit else { return medium_stretches::unlit(m, ray, from, length) };
        let own = |light, p| light_share::per_colour(share, self.boxes.coloured, p, light, px);
        medium_stretches::through(m, ray, from, length, self.steps, ls, self.faintest, |light, t, p| {
            self.boxes.sees(px, t, light).unwrap_or_else(|| own(light, p))
        })
    }
}

/// Its media, for scalar code built together (the shares compiled in where the build gives them as
/// their provider's own value) and its node's own `call` alike.
#[inline]
pub fn stretch<L: Shares>(node: &Node, media: &media::Value, ls: Option<&lights::Value>, share: Option<L>) -> Boxed<L> {
    Boxed { media: Arc::clone(media), lit: ls.cloned().zip(share), steps: node.steps, faintest: node.faintest, boxes: Arc::clone(&node.boxes) }
}
crate::featured::featured!(inject<C: Camera, L: Shares>(node: &mut Node, view: &View, cam: &C, ls: Option<&lights::Value>, share: Option<&L>);
    [coloured_shadows: Coloured, lighting: Lighted]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let cam: &camera::Value = io.input(CAMERA);
            let share = io.input_if::<light_share::Value>(SHARE).map(light_share::open);
            inject(self, io.input(VIEW), &**cam, io.input_if(LIGHTS), share, self.features);
        } else {
            let share = io.input_if::<light_share::Value>(SHARE).cloned();
            let boxed = stretch(self, io.input(MEDIA), io.input_if(LIGHTS), share);
            medium_stretch::put(io, 0, boxed);
        }
    }
}

/// A knob of whole numbers from `range.0` to `range.1`, by its logarithm.
const fn knob(name: &'static str, default: f64, range: (f64, f64), doc: &'static str) -> KnobDecl {
    KnobDecl { name, default: Some(default), doc, range: Some(range), step: 1.0, spacing: Spacing::Logarithmic, ..KnobDecl::NONE }
}

pub type Is<'s> = crate::nodes::medium_stretches::MediumStretches<'s>;

pub fn component() -> Component {
    let mut stretch = medium_stretches::function(vec!["scalar"], LIT);
    stretch.reads.insert(0, Read::State);
    let reads = [(VIEW, Access::AtAny), (CAMERA, Access::Calls), (LIGHTS, Access::AtAny), (SHARE, Access::Calls)];
    let inject = FnDecl {
        reads: reads.map(|(input, how)| Read::Input { input, how }).to_vec(),
        writes: vec![Write::State],
        apis: vec!["scalar"],
        ..FnDecl::new("inject", Domain::Once)
    };
    let mut knobs = sky::knobs::LIT_MEDIUM.to_vec();
    knobs.extend([
        knob("tile", 8.0, (4.0, 32.0), "how many pixels along each side of a box of the view's volume, whose lights are found once"),
        knob("slices", 32.0, (8.0, 64.0), "how many boxes one behind another, thinner near the eye"),
    ]);
    crate::featured::by_view(Component {
        inputs: medium_stretches::ports_lit(),
        outputs: vec![medium_stretches::stretch().carries("share")],
        knobs,
        functions: vec![inject, stretch],
        code: vec![("scalar", crate::featured::featured_code!("inject, stretch"; [coloured_shadows, lighting]))],
        meta: &[("is", "technique"), ("scattering", "seen_through")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The world's media lit by its lights over a stretch of a pixel's ray: exp(-optical depth) of the light kept, and each light's strength times the medium's scattering share times the shares of 1 - exp(-optical depth) of the stretch's parts scattered in, each times the share of the light seen by the box of the view's volume (a tile of pixels by a slice of depth) it lies in, asked once a frame per box of the node giving the shares (lossy: a box's one point for all it holds); without lighting nothing is scattered in.",
            mr_core::node_maker(|k| {
                let whole = |name| k.get(name).max(1.0) as u32;
                let features = mr_core::made_with::<holds::Features>(k);
                let (tile, slices) = (whole("tile"), whole("slices"));
                Box::new(Node { steps: medium_stretches::steps(k), faintest: lights::faintest(k), features, tile, slices, boxes: Arc::new(Boxes::new(tile, slices, bodies::far(k), false)) })
            }),
        )
    })
}
