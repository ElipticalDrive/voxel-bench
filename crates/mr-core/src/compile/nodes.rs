//! What a component must declare of itself to be made a node.

use crate::{Library, model::{Access, Domain, Out, Read, Write}};

/// What a component must say of itself for the system to drive it (in `lib`'s APIs).
pub(super) fn check_declaration(c: &crate::Component, lib: &Library) -> Result<(), String> {
    for (p, port) in c.outputs.iter().enumerate() {
        let writers = c.functions.iter().filter(|f| f.writes_output(p)).count();
        if writers != 1 {
            return Err(format!(
                "output `{}` is written by {writers} functions, not one",
                port.name
            ));
        }
    }
    for f in &c.functions {
        for r in &f.reads {
            if let Read::Input { input, .. } = r
                && *input >= c.inputs.len()
            {
                return Err(format!(
                    "`{}` reads input {input}, which does not exist",
                    f.name
                ));
            }
        }
        for w in &f.writes {
            if let Write::Output { port, .. } = w
                && *port >= c.outputs.len()
            {
                return Err(format!(
                    "`{}` writes output {port}, which does not exist",
                    f.name
                ));
            }
        }
        for e in f.extents() {
            match c.inputs.get(e.input) {
                None => return Err(format!("`{}` states a grid's extent from input {}, which does not exist", f.name, e.input)),
                Some(p) if p.stored.is_none() => {
                    return Err(format!("`{}` states a grid's extent from input `{}`, whose type has no stored form", f.name, p.name));
                }
                _ => {}
            }
        }
        if f.domain == Domain::Once
            && let Some(input) = f.reads.iter().find_map(|r| match *r {
                Read::Input { input, how: Access::AtOwn } => Some(input),
                _ => None,
            })
        {
            return Err(format!(
                "mismatch of facts: `{}` runs once a frame and has no index, but states it reads input `{}` at its own index (it reads the whole of an input: at any index)",
                f.name, c.inputs[input].name
            ));
        }
        // A scatter of a combine its API runs the function several times per call for: the
        // function writes nothing but scatters.
        for api in &f.apis {
            let Some((_, decl)) = lib.apis.iter().find(|(n, _)| n == api) else { continue };
            let repeated = f.writes.iter().find_map(|w| match *w {
                Write::Output { port, how: Out::Scatter(k, _) } if decl.facts.repeats.contains(&k) => Some((port, k)),
                _ => None,
            });
            let other = f.writes.iter().find(|w| !matches!(w, Write::Output { how: Out::Scatter(..), .. }));
            if let (Some((port, k)), Some(other)) = (repeated, other) {
                let other = match *other {
                    Write::Output { port, .. } => format!("output `{}`", c.outputs[port].name),
                    _ => "its state".to_string(),
                };
                return Err(format!(
                    "`{}` scatters into `{}` with {k:?} in `{api}`, which runs such a function several times per call, so it writes nothing but scatters; it writes {other} too",
                    f.name, c.outputs[port].name
                ));
            }
        }
        if let Domain::Items { input } = f.domain
            && !f.reads_input(input)
        {
            return Err(format!(
                "`{}` runs over the items of input {input} without reading it",
                f.name
            ));
        }
    }
    Ok(())
}
