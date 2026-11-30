//! The reference of camera sources: a camera has nothing to be compared with, so this only
//! probes that every pixel's ray keeps the camera's contract (`camera::breach`, the test living
//! with the edge type), one breach code per pixel.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, BREACH_WGSL, Breaches},
    contract::Breach,
    field::{self, Field},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let screen = io.screen;
        let out = Field::from_fn(screen, io.rows, |px| Breach::<Breaches>::of(camera::breach(&**cam, px, screen)));
        io.put::<field::Value<Breach<Breaches>>>(0, Arc::new(out));
    }
}

const WGSL: &str = "
fn $self.breaches(px: vec2<u32>, screen: vec2<u32>) -> u32 {
    return $self.breach(px, screen);
}
";

pub fn component() -> Component {
    Component {
        doc: "Reference of camera sources: the camera's contract probed at every pixel.",
        inputs: vec![camera::port("camera")],
        outputs: vec![field::port::<Breach<Breaches>>("breaches")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "breaches",
            domain: Domain::Screen,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |_| Box::new(Node),
        code: vec![("wgsl", wgsl())],
        role: mr_core::Role::Contract,
        known: known::answers,
    }
}

/// The WGSL code: the edge type's test and the function calling it.
fn wgsl() -> &'static str {
    static CODE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CODE.get_or_init(|| format!("{BREACH_WGSL}{WGSL}"))
}
