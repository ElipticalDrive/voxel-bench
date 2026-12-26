//! What media do over a stretch, told by a plain function of the ray, the stretch, the medium and
//! the pixel, for the checks of its readers: each of them moves the answer, so a reader handing on
//! another is told apart. Of the media 0 to 7 of its list; of any other, or over no length, all
//! light kept and none added. With l the length in 128ths and s the start in 128ths (each at most
//! 1), it keeps 1 less l times (1/2, 1/4, 3/4) less 1/64 of the medium's index, and adds l/8, plus
//! by the axes x, y and z 1/16 of the direction's size there, 1/32 of how far the origin lies there
//! from the middle of its cell, plus s/16, plus the pixel's column's last two bits in 64ths. It
//! moves slowly with the ray, which a device rounds otherwise. It tells the same lit and unlit.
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
    let off = abs(ray.origin - floor(ray.origin) - vec3<f32>(0.5));
    let kept = vec3<f32>(1.0) - l * vec3<f32>(0.5, 0.25, 0.75) - f32(which) * 0.015625;
    let added = l * 0.125 + abs(ray.dir) * 0.0625 + off * 0.03125 + s * 0.0625 + f32(px.x & 3u) * 0.015625;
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
        let off = ray.origin.map(|o| (o - o.floor() - 0.5).abs());
        Seen {
            kept: [0.5, 0.25, 0.75].map(|a| 1.0 - l * a - which as f32 * 0.015625),
            added: [0, 1, 2].map(|k| l * 0.125 + ray.dir[k].abs() * 0.0625 + off[k] * 0.03125 + s * 0.0625 + (px[0] & 3) as f32 * 0.015625),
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
