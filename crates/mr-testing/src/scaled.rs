//! A program making its picture for a second view of its own, of another size than the one it is
//! handed: what the step closing a chain of post effects brings back to the view's size.
use mr_core::structure::{EdgeSpec, End};
use mr_core::{BuiltStructure, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Library, Out, Port, Read, Write};

/// The planted component, and the id of its node in [`scaled`].
pub const SCALED: &str = "scaled_view";

/// How many times as large along each side its output is.
struct Node(f64, Port, [usize; 2]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.1.stored.expect("stored");
        let value = io.value(0).expect("its view");
        let mut words = (stored.upload)(value);
        self.2.iter().for_each(|&k| words[k] = (f64::from(words[k]) * self.0) as u32);
        io.put_value(0, (stored.download)(&words, None, stored.held));
    }
}

/// `structure`, its one view of a size read by a planted node ([`SCALED`]) alone, which gives all
/// that read it one `by` times as large, else the same; and the library holding that node.
pub fn scaled(structure: &BuiltStructure, by: f64) -> (Library, BuiltStructure) {
    let mut lib = mr_parts::library();
    let sizes = mr_parts::dimensions();
    let view = structure.inputs.iter().find_map(|i| {
        let port = mr_core::input::stored_type(&lib, &i.ty).ok()?;
        let fields = sizes.iter().find(|d| d.ty == port.ty)?.fields;
        Some((i.name.clone(), port, fields))
    });
    let (view, port, fields) = view.expect("a view of a size");
    let port = Port { name: "view", ..port };
    let words = fields.map(|f| port.stored.expect("stored").fields.iter().find(|x| x.name == f).expect("a field").word);
    let node = move || {
        let made = port.clone();
        Component {
            inputs: vec![port.clone()],
            outputs: vec![port.clone().carries("view")],
            knobs: vec![KnobDecl { name: "by", default: Some(1.0), doc: "planted", ..KnobDecl::NONE }],
            functions: vec![FnDecl {
                reads: vec![Read::Input { input: 0, how: mr_core::Access::AtAny }],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                apis: vec!["scalar"],
                ..FnDecl::new("scaled", Domain::Once)
            }],
            ..Component::new("Planted: the view it reads, its size multiplied.", mr_core::node_maker(move |k| Box::new(Node(k.get("by"), made.clone(), words))))
        }
    };
    lib.components_mut().push((SCALED, mr_core::component_maker(node)));
    let mut g = structure.clone();
    g.edges.iter_mut().filter(|e| e.from.node == view).for_each(|e| e.from = End { node: SCALED.into(), port: "view".into() });
    let mut node = crate::node_of(SCALED, SCALED);
    node.knobs.push(("by".into(), by));
    g.nodes.push(node);
    g.edges.push(EdgeSpec { from: End { node: view, port: mr_core::structure::INPUT_PORT.into() }, ..crate::link("a.a", &format!("{SCALED}.view")) });
    (lib, g)
}
