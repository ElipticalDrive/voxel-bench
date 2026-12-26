//! Taking ports from a planted component and leaving it sound: a function's fact naming a port
//! that does not exist refuses the part where it is listed.
use mr_core::{Component, Domain, GridSize, Out, Port, Read, Write};

/// Where each of `ports` that `keep` holds to stands once the others are gone.
fn left(ports: &[Port], keep: &dyn Fn(&Port) -> bool) -> impl Fn(usize) -> Option<usize> + use<> {
    let kept: Vec<usize> = (0..ports.len()).filter(|&i| keep(&ports[i])).collect();
    move |i| kept.iter().position(|&k| k == i)
}

/// Takes from `c` the inputs `keep` refuses: its functions' reads of them go, and whatever
/// names an input left by its index (a read, a domain, a grid's size, the input probed) names it
/// where it now stands.
pub fn retain_inputs(c: &mut Component, keep: impl Fn(&Port) -> bool) {
    let now = left(&c.inputs, &keep);
    let moved = |i: &mut usize| *i = now(*i).expect("an input a domain, size or probe names stays");
    let sized = |e: &mut GridSize| {
        if let GridSize::Extent { input, .. } = e {
            moved(input)
        }
    };
    c.inputs.retain(|p| keep(p));
    c.probes.iter_mut().for_each(moved);
    for f in &mut c.functions {
        f.reads.retain_mut(|r| match r {
            Read::Input { input, .. } => now(*input).map(|i| *input = i).is_some(),
            Read::State => true,
        });
        match &mut f.domain {
            Domain::Items { input } => moved(input),
            Domain::Grid(e) => sized(e),
            Domain::Once | Domain::Open => {}
        }
        for w in &mut f.writes {
            if let Write::Output { how: Out::Scatter(_, e) | Out::Whole(e), .. } = w {
                sized(e)
            }
        }
    }
}

/// Takes from `c` the outputs `keep` refuses: its functions' writes of them go, and a write of
/// an output left names it where it now stands.
pub fn retain_outputs(c: &mut Component, keep: impl Fn(&Port) -> bool) {
    let now = left(&c.outputs, &keep);
    c.outputs.retain(|p| keep(p));
    for f in &mut c.functions {
        f.writes.retain_mut(|w| match w {
            Write::Output { port, .. } | Write::Unread { port, .. } => now(*port).map(|i| *port = i).is_some(),
            Write::State => true,
        });
    }
}
