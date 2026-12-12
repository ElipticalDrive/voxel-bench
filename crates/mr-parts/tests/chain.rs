//! The program's chain of post effects, run after a graph on its outputs: a tone curve run by the
//! chain is the curve worked on the host, before and after its knob changes; each post effect fed
//! by the spine runs by a chain after it, and each so is its reference run so; a type
//! nothing given is of is refused by name; and a restart drops the history an effect holds.
use mr_core::compile::Output;
use mr_core::input::InputElement;
use mr_core::{Component, Graph, Options};
use mr_parts::chain::{Chain, Effect};
use mr_testing::{compiled, graph, outputs_at};

const SIZE: [u32; 2] = [64, 40];

/// The view `g` is given at [`SIZE`].
/// The view `g` is given at [`SIZE`], as the program holds it: holding every part its type gives
/// on demand (the frame's number, 1, among them), which the chain drops where no effect reads
/// it.
fn view(g: &Graph) -> (String, InputElement, Vec<u32>) {
    let mut sized = mr_parts::sized(g, SIZE).unwrap();
    assert_eq!(sized.len(), 1, "one view");
    let (name, element, _) = sized.remove(0);
    let port = mr_core::input::stored_type(&mr_parts::library(), &element.ty).unwrap();
    let all = port.parts.as_ref().map_or(0, |p| (1 << p.parts.len()) - 1);
    let whole = port.holding(all);
    let spec = g.inputs.iter().find(|i| i.name == name).unwrap();
    let mut fields = spec.fields.clone();
    fields.extend([("w".into(), SIZE[0] as f64), ("h".into(), SIZE[1] as f64), ("frame".into(), 1.0)]);
    let fields: Vec<_> = fields.into_iter().filter(|(f, _)| whole.stored.unwrap().fields.iter().any(|x| x.name == f)).collect();
    let words = mr_core::input::with_fields(&whole, None, &fields).unwrap().unwrap();
    (name, InputElement::given(&element.ty, &port, all), words)
}

/// `g` giving besides its outputs the first node output of each type it gives none of (named
/// `NODE_PORT`), as an output named for what it gives is added for a post effect needing it.
fn giving_more(g: &Graph) -> Graph {
    let lib = mr_parts::library();
    let ty = |node: &str, port: &str| {
        let n = g.nodes.iter().find(|n| n.id == node).unwrap();
        lib.component(&n.component).unwrap().outputs.iter().find(|o| o.name == port).unwrap().category_name()
    };
    let mut text = g.to_string();
    let mut given: Vec<String> = g.outputs.iter().map(|(_, e)| ty(&e.node, &e.port)).collect();
    for n in &g.nodes {
        for o in &lib.component(&n.component).unwrap().outputs {
            let t = o.category_name();
            if o.stored.is_some() && !given.contains(&t) {
                text += &format!("output {}_{} = {}.{}\n", n.id, o.name, n.id, o.name);
                given.push(t);
            }
        }
    }
    Graph::parse_in(&text, &lib).unwrap_or_else(|e| panic!("{e}"))
}

/// One frame of `g`'s outputs at [`SIZE`]; `None` where its devices cannot be opened here.
fn outputs(g: &Graph) -> Option<Vec<Output>> {
    let mut p = compiled(g, &mr_parts::library(), Options::default())?.unwrap_or_else(|e| panic!("{e:?}"));
    Some(outputs_at(&mut p, SIZE).unwrap_or_else(|e| panic!("{e}")))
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
        let toned = floats(&chain.frame(&given, &[view(&g)]).unwrap());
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

/// The type of `g`'s first output.
fn given_type(g: &Graph) -> String {
    let lib = mr_parts::library();
    let e = &g.outputs[0].1;
    let n = g.nodes.iter().find(|n| n.id == e.node).unwrap();
    lib.component(&n.component).unwrap().outputs.iter().find(|o| o.name == e.port).unwrap().category_name()
}

/// The post effects refining what `g` gives at its first output (one output carrying an input
/// of that output's type) and reading nothing but what its outputs give and the view, with a
/// reference.
fn fed_effects(g: &Graph) -> Vec<(&'static str, Component)> {
    let lib = mr_parts::library();
    let (shown, viewed) = (given_type(g), view(g).1.ty);
    let types: Vec<String> = (0..g.outputs.len()).map(|k| {
        let e = &g.outputs[k].1;
        let n = g.nodes.iter().find(|n| n.id == e.node).unwrap();
        lib.component(&n.component).unwrap().outputs.iter().find(|o| o.name == e.port).unwrap().category_name()
    }).chain([viewed]).collect();
    let reference = |c: &Component| mr_core::meta::meaning(&lib, c) == Some(mr_core::Meaning::Reference);
    let refining = |c: &Component| c.outputs.len() == 1 && !c.outputs[0].carries.is_empty() && c.outputs[0].category_name() == shown;
    let fed = |c: &Component| c.inputs.iter().all(|i| types.contains(&i.category_name()));
    lib.components().iter().map(|(n, _)| *n).filter_map(|n| Some((n, lib.component(n)?)))
        .filter(|(_, c)| refining(c) && fed(c) && !reference(c) && mr_core::check::has_reference(&lib, c)).collect()
}

/// `effect` at `knobs` run by a chain on `given`, the outputs of `g`, for two frames, with the
/// view as the program holds it ([`view`]); and the rounding bound its chain's
/// components state.
fn chained(g: &Graph, given: &[Output], effect: &str, knobs: &[(&str, f64)]) -> Result<(Vec<Vec<u32>>, u64), String> {
    let lib = mr_parts::library();
    let mut chain = Chain::new(mr_parts::library(), vec![Effect::new(effect, knobs)]);
    let seen = view(g);
    let mut all: Vec<InputElement> = given.iter().map(|o| InputElement { ty: o.ty.clone(), parts: o.parts.clone() }).collect();
    all.push(seen.1.clone());
    let bound = mr_testing::rounding_bound(&lib, &chain.graph(&all)?);
    let frames = (0..2).map(|_| chain.frame(given, std::slice::from_ref(&seen)).map(|o| o.words.to_vec())).collect::<Result<_, _>>()?;
    Ok((frames, bound))
}

/// Every post effect refining what the spine gives and reading nothing but that and the view
/// runs by a chain on the spine's outputs, two frames, each as large as what it refines.
#[test]
fn each_post_effect_runs_after_the_spine() {
    let g = giving_more(&graph("spine.graph"));
    let Some(given) = outputs(&g) else { return };
    let effects = fed_effects(&g);
    assert!(!effects.is_empty(), "no post effect fed by the spine");
    for (name, _) in &effects {
        let (frames, _) = chained(&g, &given, name, &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(frames.iter().all(|f| f.len() == given[0].words.len()), "{name}: not as large as the spine's");
    }
}

/// Every post effect refining what the spine gives (it giving besides an output of each type
/// its nodes give, its hits among them), run by a chain on the spine's outputs, gives
/// what each reference judging it gives run so at its policy's setting (shared knobs at their
/// defaults on both, as the component checks have them), within the rounding bound its chain
/// states; one lossy by design ([`mr_core::Loss::Design`]) is held to no bound by its checks,
/// nor here. The effects differing are named together.
#[test]
fn each_post_effect_by_the_chain_is_its_reference() {
    let lib = mr_parts::library();
    let g = giving_more(&graph("spine.graph"));
    let Some(given) = outputs(&g) else { return };
    let effects = fed_effects(&g);
    let bounded: Vec<_> = effects.iter().filter(|(_, c)| !matches!(c.loss, mr_core::Loss::Design)).collect();
    assert!(!bounded.is_empty(), "no post effect held to a bound");
    // The spine giving more than its colour, effects reading what besides are compared too.
    let besides = |c: &Component| c.inputs.iter().filter(|i| i.ty != c.outputs[0].ty && i.category_name() != view(&g).1.ty).count();
    assert!(bounded.iter().any(|(_, c)| besides(c) > 0), "no effect reading more than its colour and the view");
    let mut differ = vec![];
    for (name, c) in bounded {
        let (mine, bound) = chained(&g, &given, name, &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
        let policies = mr_core::check::policies(&lib, c, None);
        assert!(!policies.is_empty(), "{name}: no reference judges it");
        for policy in policies {
            let r = policy.reference;
            let (theirs, _) = chained(&g, &given, r, &policy.setting).unwrap_or_else(|e| panic!("{r}: {e}"));
            let mut compared = mr_core::check::Compared::new(name, &c.outputs[0].stored_form().unwrap());
            for (a, b) in mine.iter().zip(&theirs) {
                assert_eq!(a.len(), b.len(), "{name} against {r}");
                compared.add(a, b);
            }
            if !compared.kinds.iter().all(|k| k.largest.is_some_and(|l| l <= bound)) {
                differ.push(format!("{name} against {r}: {:?}, bound {bound}", compared.kinds));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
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
    let first = chain.frame(&given, &[view(&g)]).unwrap().words;
    let second = chain.frame(&given, &[view(&g)]).unwrap().words;
    assert_ne!(first, second, "the history kept");
    chain.restart();
    assert_eq!(chain.frame(&given, &[view(&g)]).unwrap().words, first, "the history dropped");
}

/// After a restart the chain's frame is a fresh chain's first on the same input; without one it
/// is not (the history is used).
#[test]
fn a_restarted_chain_gives_a_fresh_chains_first_frame() {
    let g = graph("spine.graph");
    let Some(given) = outputs(&g) else { return };
    let effects = || vec![Effect::new(&effect_where(holding_history), &[("weight", 0.25)])];
    let fresh = Chain::new(mr_parts::library(), effects()).frame(&given, &[view(&g)]).unwrap().words;
    let mut chain = Chain::new(mr_parts::library(), effects());
    for _ in 0..3 {
        chain.frame(&given, &[view(&g)]).unwrap();
    }
    assert_ne!(chain.frame(&given, &[view(&g)]).unwrap().words, fresh, "no jump: the history is used");
    chain.restart();
    assert_eq!(chain.frame(&given, &[view(&g)]).unwrap().words, fresh, "after a jump: as fresh");
}
