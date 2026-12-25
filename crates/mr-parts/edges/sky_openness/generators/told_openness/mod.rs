//! How open the sky is, told by a plain function of the point, the orientation and the pixel, for
//! the checks of its readers: each of them moves the answer, so a reader handing on another is
//! told apart. 1/2, plus 1/8 of the orientation's y, plus of the point how far each coordinate lies
//! from the middle of its cell (1/16, 1/32 and 1/64 of it, x first), plus the pixel's column's last
//! two bits in 64ths, plus 1/64 of how far the view's eye lies past a whole x (so it moves with the
//! frames). It moves slowly with the point, which a device rounds otherwise.
use crate::edges::{camera_data::{self, View}, ray_query, sky_openness::{self, Openness}};
use crate::nodes::sky_opennesses;
use mr_core::{Access, Component, DynNode, Io, Read};

const WGSL: &str = "
fn $self.openness.open(p: vec3<f32>, n: vec3<f32>, px: vec2<u32>) -> f32 {
    let off = abs(p - floor(p) - vec3<f32>(0.5));
    return 0.5 + n.y * 0.125 + off.x * 0.0625 + off.y * 0.03125 + off.z * 0.015625 + f32(px.x & 3u) * 0.015625
        + fract($any.view(0u).x) * 0.015625;
}
";

/// The same natively: the eye's share.
pub struct Told(f32);

impl Openness for Told {
    #[inline]
    fn open(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> f32 {
        let off = p.map(|c| (c - c.floor() - 0.5).abs());
        0.5 + n[1] * 0.125 + off[0] * 0.0625 + off[1] * 0.03125 + off[2] * 0.015625 + (px[0] & 3) as f32 * 0.015625
            + self.0
    }
}

pub struct Node;

/// Its openness, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn openness(_: &Node, view: &View) -> Told {
    let x = view.eye[0];
    Told((x - x.floor()) * 0.015625)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let told = openness(self, io.input(0));
        sky_openness::put(io, 0, told);
    }
}

pub type Is<'s> = crate::nodes::sky_opennesses::SkyOpennesses<'s>;

pub fn component() -> Component {
    let mut openness = sky_opennesses::function(vec!["scalar", "wgsl"]);
    openness.reads = vec![Read::Input { input: 0, how: Access::AtAny }];
    Component {
        inputs: vec![camera_data::port("view"), ray_query::port("query")],
        outputs: vec![sky_openness::port("openness")],
        functions: vec![openness],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{openness}"))],
        meta: &[("is", "generator")],
        ..Component::new(
            "How open the sky is, told by a plain function of the point, the orientation and the pixel, for the checks of its readers.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
