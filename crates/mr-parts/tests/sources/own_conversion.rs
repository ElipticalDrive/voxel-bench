//! A renderer built through its host in the tests with a conversion of its own, placed twice: the
//! world's exposed faces scattered, nearest wins, shaded, then brightened by one number and by
//! another.
use std::sync::Arc;

use mr_core::structure::{Build, Conversion, Structure};
use mr_parts::{
    edges::{camera_data::View, field::{Field, Value}, the_world::World},
    image::Rgb,
    parts::FaceShade,
};

mr_core::conversion! {
    Brightened: "Brightens a view's colours.";
    takes { colour: Value<Rgb>, view: View }
    gives { colour: Value<Rgb> }
}

/// Brightens by a factor, the more the higher in the view: by none at its lowest row.
#[derive(Clone)]
pub struct Brighten {
    pub by: f32,
}

impl Conversion for Brighten {
    const NAME: &'static str = "brighten";
    const DOC: &'static str = "Each colour times a factor, growing from 1 at the lowest row to `by` at the top.";
    type Is<'s> = Brightened<'s>;
    fn run(&mut self, takes: Takes) -> Gives {
        let (w, h) = (takes.view.w as usize, takes.view.h as f32);
        let factor = |i: usize| self.by + (1.0 - self.by) * ((i / w) as f32 / h);
        let values = takes.colour.values.iter().enumerate().map(|(i, c)| Rgb(c.0.map(|c| c * factor(i))));
        Gives { colour: Arc::new(Field { values: values.collect() }) }
    }
}

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200).field("lighting", 1).holding::<View>();
        let world = s.input("world").named("world").holding::<World>();
        let cam = s.node("pinhole_camera").named("cam");
        let exposed = s.node("exposed_faces").named("exposed");
        let raster = s.node("face_raster").named("raster");
        cam.read("view", view);
        exposed.read("changes", world);
        raster.read("camera", cam.out("camera"));
        raster.read("faces", exposed.out("faces"));
        raster.read("view", view);
        let shade = s.add(FaceShade).named("shade").view(view).materials(world).sky(world);
        shade.read("hits", raster.out("hits"));
        let dim = s.add(Brighten { by: 0.5 }).colour(shade.colour).view(view);
        let bright = s.add(Brighten { by: 2.0 }).colour(shade.colour).view(view);
        s.output(shade.colour).named("image");
        s.output(dim.colour).named("dim");
        s.output(bright.colour).named("bright");
    }
}
