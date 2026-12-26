//! The light arriving from other surfaces, told by a plain function of the point, the orientation
//! and the pixel, for the checks of its readers: each of them moves the answer, so a reader handing
//! on another is told apart. Red, green and blue by the axes x, y and z: 1/2, plus 1/8 of the
//! orientation there, plus 1/16 of how far the point lies there from the middle of its cell; blue
//! plus the pixel's column's last two bits in 64ths; all plus 1/64 of how far the view's eye lies
//! past a whole x (so it moves with the frames). It moves slowly with the point, which a device
//! rounds otherwise.
use crate::edges::{
    arriving_light::{self, Arriving},
    camera_data::View,
    light_share, ray_query,
};
use crate::nodes::arriving_lights;
use mr_core::{Access, Component, DynNode, FnDecl, Io, Read};

const WGSL: &str = "
fn $self.arriving.arriving(p: vec3<f32>, n: vec3<f32>, px: vec2<u32>) -> vec3<f32> {
    let off = abs(p - floor(p) - vec3<f32>(0.5));
    let c = vec3<f32>(0.5) + n * 0.125 + off * 0.0625 + vec3<f32>(fract($any.view(0u).x) * 0.015625);
    return vec3<f32>(c.x, c.y, c.z + f32(px.x & 3u) * 0.015625);
}
";

/// The same natively: the eye's share.
pub struct Told(f32);

impl Arriving for Told {
    #[inline]
    fn arriving(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> [f32; 3] {
        let [r, g, b] = [0, 1, 2].map(|k| 0.5 + n[k] * 0.125 + (p[k] - p[k].floor() - 0.5).abs() * 0.0625 + self.0);
        [r, g, b + (px[0] & 3) as f32 * 0.015625]
    }
}

pub struct Node;

/// Its light, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn arriving(_: &Node, view: &View) -> Told {
    let x = view.eye[0];
    Told((x - x.floor()) * 0.015625)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let told = arriving(self, io.input(0));
        arriving_light::put(io, 0, told);
    }
}

pub type Is<'s> = crate::nodes::arriving_lights::ArrivingLights<'s>;

pub fn component() -> Component {
    let told = arriving_lights::functions(vec!["scalar", "wgsl"]).pop().expect("the open function");
    // It brings nothing with a feature: no pictures, no hit's place in the texture map, the shares one number.
    let mut inputs = arriving_lights::ports();
    inputs.truncate(arriving_lights::PICTURES);
    inputs[arriving_lights::QUERY] = ray_query::port("query");
    inputs[arriving_lights::SHARE] = light_share::port("share");
    Component {
        inputs,
        outputs: vec![arriving_lights::arriving()],
        functions: vec![FnDecl { reads: vec![Read::Input { input: 0, how: Access::AtAny }], ..told }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{arriving}"))],
        meta: &[("is", "generator")],
        ..Component::new(
            "Light arriving from other surfaces, told by a plain function of the point, the orientation and the pixel, for the checks of its readers.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
