//! A renderer source that does not compile: line 12 gives a number a text.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        s.input("world").named("world");
        let wrong: u32 = "a text";
        let _ = wrong;
    }
}
