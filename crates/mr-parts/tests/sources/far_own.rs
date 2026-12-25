//! A renderer built through its host in the tests with a component of its own on a far machine:
//! `far_view`, a source of one camera view, on a unit of the machine [`MACHINE`], its view read
//! here by `view_kept` (its other component, giving the view it reads), whose view is the output.
use mr_core::{
    Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write,
    structure::{Build, Structure},
};
use mr_parts::edges::camera_data::{self, View};

/// The far machine the component's unit is on.
pub const MACHINE: &str = "far-hosted";

/// The view the component gives.
pub const GIVEN: View = View { eye: [1.0, 2.0, 3.0], target: [4.0, 5.0, 6.0], w: 8, h: 4, fov: 60.0, shift: 0.0, height: 32.0, frame: 0 };

/// A node of `far_view`.
struct Given;

impl DynNode for Given {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, GIVEN);
    }
}

/// A node of `view_kept`.
struct Kept;

impl DynNode for Kept {
    fn call(&mut self, _: usize, io: &mut Io) {
        let view = *io.input::<View>(0);
        io.put(0, view);
    }
}

/// The function of a component of this program, reading what `reads` names.
fn function(reads: Vec<Read>) -> FnDecl {
    let writes = vec![Write::Output { port: 0, how: Out::One }];
    FnDecl { reads, writes, apis: vec!["scalar"], ..FnDecl::new("view", Domain::Once) }
}

/// A component this program defines: a source of the view [`GIVEN`].
pub fn given() -> Component {
    Component {
        outputs: vec![camera_data::port("view")],
        functions: vec![function(vec![])],
        ..Component::new("A source of one camera view.", mr_core::node_maker(|_| Box::new(Given)))
    }
}

/// A component this program defines: the view it reads.
pub fn kept() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera_data::port("view")],
        functions: vec![function(vec![Read::Input { input: 0, how: Access::AtAny }])],
        ..Component::new("The view it reads.", mr_core::node_maker(|_| Box::new(Kept)))
    }
}

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let there = s.unit(&["cpu"]).named("there").on_machine(MACHINE);
        let given = s.own_node("far_view", given).named("given").within(there);
        let kept = s.own_node("view_kept", kept).named("kept");
        kept.read("view", given.out("view"));
        s.output(kept.out("view")).named("view");
    }
}
