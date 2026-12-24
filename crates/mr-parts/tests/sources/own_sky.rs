//! A renderer built through its host in the tests with a source of its own: the faces of
//! `own.rs`'s renderer lit by `own_sky`, a source this program defines (a still evening sky,
//! reading nothing), not by the world's lights, and posterized by a component of its own,
//! `own_levels` unless built with another ([`built`]).
use mr_core::{
    Component, Domain, DynNode, FnDecl, Io, Out, Write,
    structure::{Build, Structure},
};
use mr_parts::edges::the_world::{self, lighting::sky::Lights};

#[allow(dead_code)]
#[path = "own.rs"]
pub mod own;

/// The sky `own_sky` gives: an evening's, its light on faces stronger from above.
pub fn lights() -> Lights {
    Lights { sky: [0.8, 0.55, 0.35], sides: [0.2, 0.2, 0.35, 0.05, 0.25, 0.15] }
}

/// A node of `own_sky`.
struct Sky;

impl DynNode for Sky {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<Lights>(0, lights());
    }
}

/// The source this program defines: the sky, the same every frame.
pub fn sky() -> Component {
    Component {
        outputs: vec![the_world::port("lights").gives("lighting.sky")],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("lights", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new("A still evening sky, its light on faces stronger from above.", mr_core::node_maker(|_| Box::new(Sky)))
    }
}

/// The renderer in `s`, posterized by `levels` (as `own_levels`).
pub fn built(s: &Structure, levels: fn() -> Component) {
    let view = s.input("camera data").named("view").field("w", 320).field("h", 200).field("lighting", 1);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_camera").named("cam");
    let exposed = s.node("exposed_faces").named("exposed");
    let raster = s.node("face_raster").named("raster");
    let shade = s.node("face_shade").named("shade");
    let sky = s.own_node("own_sky", sky).named("sky");
    let posterize = s.own_node("own_levels", levels).named("levels").knob("levels", own::LEVELS as f64);
    cam.read("view", view);
    exposed.read("changes", world);
    raster.read("camera", cam.out("camera"));
    raster.read("faces", exposed.out("faces"));
    shade.read("hits", raster.out("hits"));
    shade.read("materials", world);
    shade.read("lights", sky.out("lights"));
    raster.read("view", view);
    shade.read("view", view);
    posterize.read("colour", shade.out("colour"));
    posterize.read("view", view);
    s.output(shade.out("colour")).named("image");
    s.output(posterize.out("posterized")).named("posterized");
}

/// The renderer: posterized by `own_levels`.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        built(s, own::component);
    }
}
