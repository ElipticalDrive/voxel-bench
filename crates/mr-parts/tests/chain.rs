//! The program's chain of post effects, run after a graph on its outputs: a tone curve run by the
//! chain is the curve worked on the host, before and after its knob changes; a graph holding a
//! post node shows what the graph without it shows through a chain holding that node's component
//! at its knobs (and so its reference graph); a type nothing given is of is refused by name; and
//! a restart drops the history an effect holds.
use mr_core::compile::Output;
use mr_core::graph::End;
use mr_core::input::InputElement;
use mr_core::{Component, Graph, Options};
use mr_parts::chain::{Chain, Effect};
use mr_testing::{compiled, graph, outputs_at};

const SIZE: [u32; 2] = [64, 40];

/// The view `g` is given at [`SIZE`].
fn view(g: &Graph) -> (String, InputElement, Vec<u32>) {
    let mut sized = mr_parts::sized(g, SIZE).unwrap();
    assert_eq!(sized.len(), 1, "one view");
    sized.remove(0)
}

/// One frame of `g`'s outputs at [`SIZE`]; `None` where its devices cannot be opened here.
fn outputs(g: &Graph) -> Option<Vec<Output>> {
    let mut p = compiled(g, &mr_parts::library(), Options::default())?.unwrap_or_else(|e| panic!("{e:?}"));
    Some(outputs_at(&mut p, SIZE).unwrap_or_else(|e| panic!("{e}")))
}

/// `g` with the node giving its one output removed, its output taken from what fed that node's
/// input of the output's type, and that node as an effect.
fn post_removed(g: &Graph) -> (Graph, Effect) {
    let lib = mr_parts::library();
    let [(name, end)] = &g.outputs[..] else { panic!("one output") };
    let post = g.nodes.iter().find(|n| n.id == end.node).unwrap();
    let c = lib.component(&post.component).unwrap();
    let out = c.outputs.iter().find(|o| o.name == end.port).unwrap();
    let fed = g.edges.iter().find(|e| e.to.node == post.id && e.to.port == out.carries[0]).unwrap();
    let mut without = g.clone();
    without.nodes.retain(|n| n.id != post.id);
    without.edges.retain(|e| e.to.node != post.id && e.from.node != post.id);
    without.outputs = vec![(name.clone(), End { node: fed.from.node.clone(), port: fed.from.port.clone() })];
    let knobs = post.knobs.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>();
    (without, Effect::new(&post.component, &knobs))
}

/// The name of the first post effect of the library (an output carrying an input, no reference)
/// that `fits`.
fn effect_where(fits: impl Fn(&Component) -> bool) -> String {
    let lib = mr_parts::library();
    let effects = lib.components().iter().map(|(n, _)| *n).filter(|n| !n.ends_with("_reference"));
    let carrying = |c: &Component| c.outputs.len() == 1 && !c.outputs[0].carries.is_empty();
    effects.filter_map(|n| Some((n, lib.component(n)?))).find(|(_, c)| carrying(c) && fits(c)).unwrap().0.into()
}

/// The tone curve whose words state the curve this file works on the host, computed (its one
/// knob `white`; a table of it has more).
fn curve(c: &Component) -> bool {
    let computed = c.knobs.len() == 1;
    c.meta.contains(&("effect", "curve")) && c.doc.contains("c (1 + c / white²) / (1 + c)") && computed
}

/// An effect with an input of the type it gives other than the one it carries: its history.
fn holding_history(c: &Component) -> bool {
    let out = &c.outputs[0];
    c.inputs.iter().any(|i| i.ty == out.ty && i.name != out.carries[0])
}

fn floats(o: &Output) -> Vec<f32> {
    o.words.iter().map(|w| f32::from_bits(*w)).collect()
}

/// A tone curve run by the chain is the curve worked on the host, before and after `white`
/// changes.
#[test]
fn a_tone_curve_is_the_curve_on_the_host() {
    let g = graph("spine.graph");
    let Some(given) = outputs(&g) else { return };
    let colours = floats(&given[0]);
    let mut chain = Chain::new(mr_parts::library(), vec![Effect::new(&effect_where(curve), &[("white", 4.0)])]);
    for white in [4.0f32, 1.5] {
        chain.set_knob(0, "white", white as f64).unwrap();
        let toned = floats(&chain.frame(&given, &view(&g)).unwrap());
        let w2 = white * white;
        let want: Vec<f32> = colours.iter().map(|&c| {
            let c = if c > 0.0 { c } else { 0.0 };
            c * (1.0 + c / w2) / (1.0 + c)
        }).collect();
        assert_eq!(toned.len(), want.len());
        let off: Vec<_> = toned.iter().zip(&want).filter(|(a, b)| a.to_bits() != b.to_bits()).collect();
        assert!(off.is_empty(), "{} at white {white}: {} off, as {:?}", effect_where(curve), off.len(), &off[..off.len().min(3)]);
    }
}

/// The sharpened spine and its reference show what they show without their post node through a
/// chain holding it.
#[test]
fn a_post_node_is_the_chain_after_the_graph() {
    for name in ["spine-sharpen.graph", "reference-sharpen.graph"] {
        let g = graph(name);
        let (without, effect) = post_removed(&g);
        let (Some(with), Some(given)) = (outputs(&g), outputs(&without)) else { continue };
        let mut chain = Chain::new(mr_parts::library(), vec![effect]);
        let chained = chain.frame(&given, &view(&g)).unwrap();
        assert_eq!(chained.words, with[0].words, "{name}");
    }
}

/// An effect needing a type nothing given is of is refused, naming the type: one reading a type
/// other than the one it refines and the view's, given only those two.
#[test]
fn a_missing_type_is_refused_by_name() {
    let lib = mr_parts::library();
    let view = view(&graph("spine.graph")).1;
    let refined = |c: &Component| c.inputs.iter().find(|i| i.name == c.outputs[0].carries[0]).unwrap().category_name();
    let others = |c: &Component| -> Vec<String> {
        let own = [refined(c), view.ty.clone()];
        c.inputs.iter().map(|i| i.category_name()).filter(|t| !own.contains(t)).collect()
    };
    let name = effect_where(|c| !holding_history(c) && !others(c).is_empty());
    let c = lib.component(&name).unwrap();
    let chain = Chain::new(lib, vec![Effect::new(&name, &[])]);
    let given = [InputElement::of(&refined(&c), &[]), view.clone()];
    let refused = chain.graph(&given).unwrap_err();
    assert!(refused.contains(&format!("`{}`", others(&c)[0])), "{refused}");
}

/// An effect's history is kept between frames, and a restart drops it.
#[test]
fn a_restart_drops_the_history() {
    let g = graph("spine.graph");
    let Some(given) = outputs(&g) else { return };
    let mut chain = Chain::new(mr_parts::library(), vec![Effect::new(&effect_where(holding_history), &[("weight", 0.25)])]);
    let first = chain.frame(&given, &view(&g)).unwrap().words;
    let second = chain.frame(&given, &view(&g)).unwrap().words;
    assert_ne!(first, second, "the history kept");
    chain.restart();
    assert_eq!(chain.frame(&given, &view(&g)).unwrap().words, first, "the history dropped");
}
