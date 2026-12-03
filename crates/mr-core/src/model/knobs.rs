//! Knobs: a component's declared numbers and the values a node was made with.
#[cfg(doc)]
use super::*;

/// A knob of a component: a number set in the graph, with its default. Its `Default` is
/// [`KnobDecl::NONE`]: a declaration states its name and what differs (`..Default::default()`,
/// in a constant `..KnobDecl::NONE`).
#[derive(Clone, Debug)]
pub struct KnobDecl {
    /// The knob's name in the graph.
    pub name: &'static str,
    /// The value it has when the graph does not set it.
    pub default: f64,
    /// What it does and what its values mean.
    pub doc: &'static str,
    /// Its distinct modes, if it has any (each a value that picks a different way of working,
    /// as opposed to a magnitude): the checks of components try every one. Empty: tried at
    /// its default only.
    pub modes: &'static [Mode],
}

impl KnobDecl {
    /// A knob stating nothing: no name, 0, no doc, no modes.
    pub const NONE: KnobDecl = KnobDecl { name: "", default: 0.0, doc: "", modes: &[] };
}

impl Default for KnobDecl {
    fn default() -> KnobDecl {
        KnobDecl::NONE
    }
}

/// The value `word` gives knob `knob` of `decls`: a number, or the name of one of the modes it
/// declares. A knob `decls` does not declare is given numbers only.
pub fn knob_value(decls: &[KnobDecl], knob: &str, word: &str) -> Result<f64, String> {
    if let Ok(v) = word.parse() {
        return Ok(v);
    }
    let modes = decls.iter().find(|k| k.name == knob).map_or(&[][..], |k| k.modes);
    match modes.iter().find(|m| m.name == word) {
        Some(m) => Ok(m.value),
        None if modes.is_empty() => Err(format!("knob `{knob}`: `{word}` is not a number")),
        None => {
            let all: Vec<String> = modes.iter().map(|m| format!("{} = {}", m.name, m.value)).collect();
            Err(format!("knob `{knob}`: `{word}` is neither a number nor one of its modes ({})", all.join(", ")))
        }
    }
}

/// One distinct mode of a knob: the value that picks it and its name, for reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    /// The value that picks the mode.
    pub value: f64,
    /// The mode's name, which graph files may write in place of the value.
    pub name: &'static str,
}

/// The knob values a node was made with, in the component's declared order.
#[derive(Clone, Debug, Default)]
pub struct Knobs {
    /// Each knob's name and value, in the component's declared order.
    pub values: Vec<(&'static str, f64)>,
    /// What else it is made with: per input (index), the optional functions of its type the
    /// node bound to it offers ([`Port::offers`]), known once the graph is bound.
    pub offered: Vec<(usize, &'static str)>,
    /// The features (by name) it is made without, as traced from the graph's outputs
    /// ([`crate::features`]); every other is with it. A node object chooses its code by them
    /// when it is made, never while running.
    pub without: Vec<&'static str>,
    /// The parts of their types ([`Parts`]) its inputs' values hold (per input index) and its
    /// outputs' values hold (per output index), as traced from the graph ([`crate::parts`]).
    /// A node object chooses its code by them when it is made, never while running.
    pub held_in: Vec<(usize, &'static str)>,
    /// The parts held by the value on each output (output index, part's name).
    pub held_out: Vec<(usize, &'static str)>,
}

impl Knobs {
    /// Whether the value on input `input` holds the part `part` of its type.
    pub fn input_holds(&self, input: usize, part: &str) -> bool {
        self.held_in.contains(&(input, part))
    }
    /// Whether the value written on output `output` holds the part `part` of its type.
    pub fn output_holds(&self, output: usize, part: &str) -> bool {
        self.held_out.contains(&(output, part))
    }
    /// Whether the node is made with the feature named `feature`.
    pub fn with(&self, feature: &str) -> bool {
        !self.without.contains(&feature)
    }
    /// Whether the node bound to input `input` offers the optional function `name`: a node
    /// object chooses its code by it when it is made, never while running.
    pub fn offered(&self, input: usize, name: &str) -> bool {
        self.offered.iter().any(|&(i, n)| i == input && n == name)
    }
    /// The value of knob `name`; panics if the component declares none so.
    pub fn get(&self, name: &str) -> f64 {
        self.values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| *v)
            .unwrap_or_else(|| panic!("knob `{name}` not declared"))
    }
}
