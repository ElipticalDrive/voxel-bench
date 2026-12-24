//! A renderer's source that does not compile: nodes placed as Rust values, and on a line each an
//! input, a value and an output their node types have not.
use mr_core::structure::{Build, Structure};
use mr_parts::{edges::camera_data::View, parts::{FaceShade, Primary}};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").holding::<View>();
        let prim = s.add(Primary).view(view);
        let shade = s.add(FaceShade).view(view);
        prim.camra(view);
        shade.lights(view);
        shade.hits(prim.hit);
    }
}
