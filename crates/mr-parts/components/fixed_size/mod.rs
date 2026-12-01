//! A generator of sizes for the checks of components: every frame the same size, `w` by `h`
//! (the frame the checks sample; a probe's sample count is its pixels).
use crate::edges::frame_size::{self, Size};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Write};

struct Node(Size);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<Size>(0, self.0);
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "The same size every frame.",
        inputs: vec![],
        outputs: vec![frame_size::port("size")],
        knobs: vec![knob("w", 32.0, "width"), knob("h", 32.0, "height")],
        functions: vec![FnDecl {
            name: "size",
            domain: Domain::Once,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node(Size { w: k.get("w") as u32, h: k.get("h") as u32 })),
        code: vec![],
        role: mr_core::Role::Generator,
        known: mr_core::known::none,
    }
}
