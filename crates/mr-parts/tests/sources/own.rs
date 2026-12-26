//! A renderer built through its host in the tests with a component of its own: the world's
//! exposed faces met by each pixel's ray through a grid, the nearest wins, shaded, then posterized
//! by `own_levels`, a component this program defines (the nearest level found among two, as the
//! library's techniques do not).
use std::any::TypeId;

use mr_core::{
    Component, DynNode, FnDecl, Io, KnobDecl,
    structure::{Build, Structure},
};
use mr_parts::{
    edges::{camera_data, field},
    image::Rgb,
    nodes::tone::Tone,
};

/// The levels the renderer posterizes to.
pub const LEVELS: u32 = 4;

/// Channel `c` taken to the nearest of `count` levels k / (count - 1) (each the f32 nearest
/// that quotient), the upper of two equally near; `count` 256 or more gives it back. Of the
/// levels below and above c (count - 1) the nearer, measured in f64 (c (count - 1) is exact
/// there); a NaN channel is outside the accepted inputs.
pub fn level(c: f32, count: u32) -> f32 {
    if count >= 256 {
        return c;
    }
    let n = (count - 1) as f64;
    let at = |k: f64| (k / n) as f32;
    let k = (c as f64 * n).floor().clamp(0.0, n - 1.0);
    let (lo, hi) = (at(k), at(k + 1.0));
    if (c as f64 - lo as f64).abs() < (c as f64 - hi as f64).abs() { lo } else { hi }
}

/// A node of `own_levels`: the levels its knob gives.
struct Node {
    count: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(self, io, |node, _, _, c: &Rgb| Rgb(c.map(|c| level(c, node.count))));
    }
}

/// A node of `own_levels` keeping `count` levels.
pub fn node(count: u32) -> Box<dyn DynNode> {
    Box::new(Node { count })
}

/// The component this program defines: posterizing, a technique the library's reference of it
/// judges.
pub fn component() -> Component {
    let levels = KnobDecl {
        name: "levels",
        default: Some(5.0),
        doc: "how many levels each channel keeps, 2 to 256 (its whole part, clamped)",
        range: Some((2.0, 256.0)),
        ..KnobDecl::NONE
    };
    Component {
        is: Some(TypeId::of::<Tone>()),
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: vec![levels],
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("posterized", &camera_data::PIXELS) }],
        meta: &[("is", "technique"), ("effect", "posterizing")],
        ..Component::new(
            "Posterizing, each channel the nearer of the two levels around it.",
            mr_core::node_maker(|k| node((k.get("levels") as f32).floor().clamp(2.0, 256.0) as u32)),
        )
    }
}

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("lighting", 1)
            .field("media", 0);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let exposed = s.node("exposed_faces").named("exposed");
        let raster = s.node("face_grid").named("raster");
        let shade = s.node("face_shade").named("shade");
        let levels = s.own_node("own_levels", component).named("levels").knob("levels", LEVELS as f64);
        cam.read("view", view);
        exposed.read("changes", world);
        raster.read("camera", cam.out("camera"));
        raster.read("faces", exposed.out("faces"));
        shade.read("hits", raster.out("hits"));
        shade.read("materials", world);
        shade.read("sky", world);
        raster.read("view", view);
        shade.read("view", view);
        levels.read("colour", shade.out("colour"));
        levels.read("view", view);
        s.output(shade.out("colour")).named("image");
        s.output(levels.out("colour")).named("posterized");
    }
}
