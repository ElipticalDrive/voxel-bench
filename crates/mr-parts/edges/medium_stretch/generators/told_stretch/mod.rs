//! What media do over a stretch, told by a plain function of the ray, the stretch, the medium and
//! the pixel, for the checks of its readers: each of them moves the answer, so a reader handing on
//! another is told apart. Of the media 0 to 7 of its list; of any other, or over no length, all
//! light kept and none added. With l the length in 128ths and s the start in 128ths (each at most
//! 1), and w the length itself, at most 1, it keeps 1 less l times (1/2, 1/4, 3/4) less w times 1/64
//! of the medium's index, and adds l/8 plus w times what follows: by the axes x, y and z 1/16 of the
//! direction's size there and 1/32 of how far the origin lies there from the middle of its cell,
//! s/16, and the pixel's column's last two bits in 64ths. So a stretch does the less the shorter it
//! is, as every medium's: where a ray meets a cell at an edge its stretch there may be too short for
//! an `f32` sum of distances to hold, and a reader losing it loses next to nothing. It moves slowly
//! with the ray, which a device rounds otherwise. It tells the same lit and unlit.
use crate::edges::{
    light_share,
    medium_stretch::{self, Seen, Stretches},
    the_world,
};
use crate::featured::LIGHTING;
use crate::nodes::medium_stretches;
use mr_core::{Component, DynNode, FnDecl, Io, Ray};

const WGSL: &str = "
$with lighting
$end
fn $self.stretch.seen(ray: Ray, start: f32, length: f32, which: u32, px: vec2<u32>) -> MediumSeen {
    if (which >= 8u || !(length > 0.0)) { return MediumSeen(vec3<f32>(1.0), vec3<f32>(0.0)); }
    let l = min(length, 128.0) * 0.0078125;
    let s = min(start, 128.0) * 0.0078125;
    let w = min(length, 1.0);
    let off = abs(ray.origin - floor(ray.origin) - vec3<f32>(0.5));
    let kept = vec3<f32>(1.0) - l * vec3<f32>(0.5, 0.25, 0.75) - w * (f32(which) * 0.015625);
    let added = l * 0.125 + w * (abs(ray.dir) * 0.0625 + off * 0.03125 + s * 0.0625 + f32(px.x & 3u) * 0.015625);
    return MediumSeen(kept, added);
}
";

/// The same natively.
pub struct Told;

impl Stretches for Told {
    #[inline]
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, px: [u32; 2]) -> Seen {
        if which >= 8 || length.is_nan() || length <= 0.0 {
            return Seen::CLEAR;
        }
        let (l, s) = (length.min(128.0) * 0.0078125, from.min(128.0) * 0.0078125);
        let w = length.min(1.0);
        let off = ray.origin.map(|o| (o - o.floor() - 0.5).abs());
        Seen {
            kept: [0.5, 0.25, 0.75].map(|a| 1.0 - l * a - w * (which as f32 * 0.015625)),
            added: [0, 1, 2].map(|k| l * 0.125 + w * (ray.dir[k].abs() * 0.0625 + off[k] * 0.03125 + s * 0.0625 + (px[0] & 3) as f32 * 0.015625)),
        }
    }
}

pub struct Node;

/// Its media, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn stretch(_: &Node) -> Told {
    Told
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        medium_stretch::put(io, 0, stretch(self));
    }
}

pub type Is<'s> = crate::nodes::medium_stretches::MediumStretches<'s>;

pub fn component() -> Component {
    let told = medium_stretches::function(vec!["scalar", "wgsl"], &[]);
    let mut inputs = medium_stretches::ports(the_world::port("sky").reads("lighting.sky"));
    inputs.push(light_share::port("share").only_with(LIGHTING));
    crate::featured::by_view(Component {
        inputs,
        outputs: vec![medium_stretches::stretch().carries("share")],
        functions: vec![FnDecl { reads: vec![], ..told }],
        code: vec![("wgsl", WGSL), ("scalar", concat!("$with lighting\n$end\n", module_path!(), "::{stretch}"))],
        meta: &[("is", "generator"), ("scattering", "told")],
        ..Component::new(
            "What media do to the light over a stretch of a ray, told by a plain function of the ray, the stretch, the medium and the pixel, for the checks of its readers.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stretch does the less the shorter it is, as every medium's: no more than a quarter of its
    /// length, to the light kept and added alike, so one too short for an `f32` sum of distances
    /// to hold changes a colour by no more than the rounding of that sum.
    #[test]
    fn a_stretch_does_no_more_than_its_length_allows() {
        let ray = Ray { origin: [0.1, 5.9, -3.0], dir: [0.6, -0.64, 0.48] };
        for length in [1.0, 0.25, 1.0 / 1024.0, 2.0f32.powi(-20), 2.0f32.powi(-40)] {
            for which in 0..8 {
                for from in [0.0, 11.910_309, 300.0] {
                    let Seen { kept, added } = Told.seen(&ray, from, length, which, [3, 0]);
                    let most = kept.iter().map(|k| 1.0 - k).chain(added).fold(0.0, f32::max);
                    // What 1 - k is rounded by.
                    assert!(most <= length / 4.0 + f32::EPSILON, "medium {which} over {length} from {from}: {most}");
                }
            }
        }
    }
}
