//! The program's chain of post effects, run after a structure on its outputs: a tone curve run by
//! the chain is the curve worked on the host, before and after its knob changes; each post effect
//! fed by the spine runs by a chain after it, and each so is its reference run so; a type
//! nothing given is of is refused by name; a history begins with the frame's own colours, and a
//! restart drops the one an effect holds; and of
//! two outputs of one type, each fed by its own view, the chain refines the one it names, given
//! the view feeding it, and says which it could refine where it names none; and an effect gives
//! its colours in the form the view feeding the output refined asks, the headroom among it.
use mr_core::compile::Output;
use mr_core::input::InputElement;
use mr_core::{Component, BuiltStructure, Options};
use mr_parts::chain::{Chain, Effect};
use mr_testing::{compiled, structure, outputs_at};

const SIZE: [u32; 2] = [64, 40];

/// The view `g` is given at [`SIZE`], as the program holds it: holding every part its type gives
/// on demand (the frame's number, 1, among them), which the chain drops where no effect reads
/// it.
fn view(g: &BuiltStructure) -> (String, InputElement, Vec<u32>) {
    view_at(g, 1)
}

/// The view of [`view`] at the frame numbered `frame`.
fn view_at(g: &BuiltStructure, frame: u32) -> (String, InputElement, Vec<u32>) {
    let mut sized = mr_parts::sized(g, SIZE).unwrap();
    assert_eq!(sized.len(), 1, "one view");
    let (name, element, _) = sized.remove(0);
    let port = mr_core::input::stored_type(&mr_parts::library(), &element.ty).unwrap();
    let all = port.parts.as_ref().map_or(0, |p| (1 << p.parts.len()) - 1);
    let whole = port.holding(all);
    let spec = g.inputs.iter().find(|i| i.name == name).unwrap();
    let mut fields = spec.fields.clone();
    fields.extend([("w".into(), SIZE[0] as f64), ("h".into(), SIZE[1] as f64), ("frame".into(), frame as f64)]);
    let fields: Vec<_> = fields.into_iter().filter(|(f, _)| whole.stored.unwrap().fields.iter().any(|x| x.name == f)).collect();
    let words = mr_core::input::with_fields(&whole, None, &fields).unwrap().unwrap();
    (name, InputElement::given(&element.ty, &port, all), words)
}

/// `g` giving besides its outputs the first node output of each type it gives none of (named
/// `NODE_PORT`), as an output named for what it gives is added for a post effect needing it.
fn giving_more(g: &BuiltStructure) -> BuiltStructure {
    let lib = mr_parts::library();
    let ty = |node: &str, port: &str| {
        let n = g.nodes.iter().find(|n| n.id == node).unwrap();
        lib.component(&n.component).unwrap().outputs.iter().find(|o| o.name == port).unwrap().category_name()
    };
    let mut made = g.clone();
    let mut given: Vec<String> = g.outputs.iter().map(|(_, e)| ty(&e.node, &e.port)).collect();
    for n in &g.nodes {
        for o in &lib.component(&n.component).unwrap().outputs {
            let t = o.category_name();
            if o.stored.is_some() && !given.contains(&t) {
                mr_testing::show(&mut made, &format!("{}_{}", n.id, o.name), &format!("{}.{}", n.id, o.name));
                given.push(t);
            }
        }
    }
    made
}

/// One frame of `g`'s outputs at [`SIZE`]; `None` where its devices cannot be opened here.
fn outputs(g: &BuiltStructure) -> Option<Vec<Output>> {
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
    let g = structure("spine");
    let Some(given) = outputs(&g) else { return };
    let colours = floats(&given[0]);
    let mut chain = Chain::new(mr_parts::library(), vec![Effect::new(&effect_where(curve), &[("white", 4.0)])]);
    for white in [4.0f32, 1.5] {
        chain.set_knob(0, "white", white as f64).unwrap();
        let toned = floats(&chain.frame(&g, &given, &[view(&g)]).unwrap());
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
fn given_type(g: &BuiltStructure) -> String {
    let lib = mr_parts::library();
    let e = &g.outputs[0].1;
    let n = g.nodes.iter().find(|n| n.id == e.node).unwrap();
    lib.component(&n.component).unwrap().outputs.iter().find(|o| o.name == e.port).unwrap().category_name()
}

/// The post effects refining what `g` gives at its first output (one output carrying an input
/// of that output's type) and reading nothing but what its outputs give and the view, with a
/// reference.
fn fed_effects(g: &BuiltStructure) -> Vec<(&'static str, Component)> {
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
fn chained(g: &BuiltStructure, given: &[Output], effect: &str, knobs: &[(&str, f64)]) -> Result<(Vec<Vec<u32>>, u64), String> {
    let lib = mr_parts::library();
    let mut chain = Chain::new(mr_parts::library(), vec![Effect::new(effect, knobs)]);
    let seen = view(g);
    let mut all: Vec<_> = given.iter().map(|o| (InputElement { ty: o.ty.clone(), parts: o.parts.clone() }, vec![])).collect();
    all.push((seen.1.clone(), vec![]));
    let bound = mr_testing::rounding_bound(&lib, &chain.built(&all, chain.refines(given)?)?);
    let frames = (0..2).map(|_| chain.frame(g, given, std::slice::from_ref(&seen)).map(|o| o.words.to_vec())).collect::<Result<_, _>>()?;
    Ok((frames, bound))
}

/// Every post effect refining what the spine gives (it giving besides an output of each type
/// its nodes give, its hits among them) and reading nothing but that and the view runs by a
/// chain on the spine's outputs, two frames, each as large as what it refines; and gives
/// what each reference judging it gives run so at its policy's setting (shared knobs at their
/// defaults on both, as the component checks have them), within the rounding bound its chain
/// states; one lossy by design ([`mr_core::Loss::Design`]) is held to no bound by its checks,
/// nor here. The effects differing are named together.
#[test]
fn each_post_effect_by_the_chain_is_its_reference() {
    let lib = mr_parts::library();
    let g = giving_more(&structure("spine"));
    let Some(given) = outputs(&g) else { return };
    let effects = fed_effects(&g);
    assert!(!effects.is_empty(), "no post effect fed by the spine");
    let mut ran = std::collections::HashMap::new();
    for (name, _) in &effects {
        let (frames, bound) = chained(&g, &given, name, &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(frames.iter().all(|f| f.len() == given[0].words.len()), "{name}: not as large as the spine's");
        ran.insert(*name, (frames, bound));
    }
    let bounded: Vec<_> = effects.iter().filter(|(_, c)| !matches!(c.loss, mr_core::Loss::Design)).collect();
    assert!(!bounded.is_empty(), "no post effect held to a bound");
    // The spine giving more than its colour, effects reading what besides are compared too.
    let besides = |c: &Component| c.inputs.iter().filter(|i| i.ty != c.outputs[0].ty && i.category_name() != view(&g).1.ty).count();
    assert!(bounded.iter().any(|(_, c)| besides(c) > 0), "no effect reading more than its colour and the view");
    let mut differ = vec![];
    for (name, c) in bounded {
        let (mine, bound) = &ran[name];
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
            if compared.beyond(*bound).next().is_some() {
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
    let view = view(&structure("spine")).1;
    let refined = |c: &Component| c.inputs.iter().find(|i| i.name == c.outputs[0].carries[0]).unwrap().category_name();
    let others = |c: &Component| -> Vec<String> {
        let own = [refined(c), view.ty.clone()];
        c.inputs.iter().map(|i| i.category_name()).filter(|t| !own.contains(t)).collect()
    };
    let name = effect_where(|c| !holding_history(c) && !others(c).is_empty());
    let c = lib.component(&name).unwrap();
    let chain = Chain::new(lib, vec![Effect::new(&name, &[])]);
    let given = [(InputElement::of(&refined(&c), &[]), vec![]), (view.clone(), vec![])];
    let refused = chain.built(&given, 0).unwrap_err();
    assert!(refused.contains(&format!("`{}`", others(&c)[0])), "{refused}");
}

/// The view asking headroom 2, a colour of 3 leaves the chain above full white, by a planted
/// effect halving it and by a glow alike: what is mapped to a display. Asking none, each effect
/// clips at full white, in the same chain, and again as before once it asks 2 again.
#[test]
fn an_effect_keeps_the_headroom_the_view_asks() {
    use mr_parts::planted::bare;
    let g = structure("spine");
    let Some(given) = outputs(&g) else { return };
    let bright = vec![0; given[0].words.len()].into_iter().map(|_: u32| 3.0f32.to_bits()).collect::<Vec<_>>();
    let given = [Output { words: bright.into(), ..given[0].clone() }];
    let seen = view(&g);
    let asking = |headroom: f64| {
        let mut g = g.clone();
        g.inputs.iter_mut().filter(|i| i.name == seen.0).for_each(|i| i.fields.push(("headroom".into(), headroom)));
        g
    };
    let glow = effect_where(|c| c.meta.contains(&("effect", "glow")));
    for (effect, least) in [(bare::HALVED, 1.5), (glow.as_str(), 3.0)] {
        let mut chain = Chain::new(bare::library(), vec![Effect::new(effect, &[])]);
        for (headroom, least, most) in [(2.0, least, 4.0), (0.0, 1.0, 1.0), (2.0, least, 4.0)] {
            let made = floats(&chain.frame(&asking(headroom), &given, std::slice::from_ref(&seen)).unwrap());
            let off = made.iter().find(|c| !(least..=most).contains(*c));
            assert_eq!(off, None, "{effect} at headroom {headroom}: not {least} to {most}");
        }
    }
}

/// `o`, colours, each half as bright.
fn halved(o: &Output) -> Output {
    let words: Vec<u32> = floats(o).iter().map(|f| (f * 0.5).to_bits()).collect();
    Output { words: words.into(), ..o.clone() }
}

/// The first effect holding a history that `fits` and reads nothing but the type it refines and
/// the view's: all these tests give.
fn accumulating(g: &BuiltStructure, fits: impl Fn(&Component) -> bool) -> Vec<Effect> {
    let types = [given_type(g), view(g).1.ty];
    let fed = |c: &Component| c.inputs.iter().all(|i| types.contains(&i.category_name()));
    vec![Effect::new(&effect_where(|c| holding_history(c) && fed(c) && fits(c)), &[("weight", 0.25)])]
}

/// An effect blending with its history as it is shows a fresh chain's first frame as given, bit
/// for bit: the history begins with the frame's own colours, not with black.
#[test]
fn a_history_begins_with_the_frames_own_colours() {
    let g = structure("spine");
    let Some(given) = outputs(&g) else { return };
    let effects = accumulating(&g, |c| c.meta.contains(&("rejection", "none")));
    let first = Chain::new(mr_parts::library(), effects).frame(&g, &given, &[view(&g)]).unwrap();
    assert!(first.words == given[0].words, "the first frame is not the colours given");
}

/// An effect's history is kept between frames (a frame is not a fresh chain's first on the same
/// input where another picture came before), and a restart drops it: the chain's frame after one
/// is a fresh chain's first.
#[test]
fn a_restart_drops_the_history_giving_a_fresh_chains_first_frame() {
    let g = structure("spine");
    let Some(given) = outputs(&g) else { return };
    let effects = || accumulating(&g, |_| true);
    let later = vec![halved(&given[0])];
    let fresh = Chain::new(mr_parts::library(), effects()).frame(&g, &later, &[view(&g)]).unwrap().words;
    let mut chain = Chain::new(mr_parts::library(), effects());
    let frames: Vec<_> = [&given[..1], &later, &later, &later].map(|o| chain.frame(&g, o, &[view(&g)]).unwrap().words).into();
    assert_ne!(frames[1], fresh, "the history kept");
    assert_ne!(frames[3], fresh, "no jump: the history is used");
    chain.restart();
    assert_eq!(chain.frame(&g, &later, &[view(&g)]).unwrap().words, fresh, "after a jump: as fresh");
}

/// `name` of `g`'s second copy in [`twice`].
fn second(name: &str) -> String {
    format!("{name}_2")
}

/// `g` beside a copy of itself, every name of the copy (nodes, input nodes, groups, outputs)
/// [`second`]: two outputs of each type, each fed by its own view.
fn twice(g: &BuiltStructure) -> BuiltStructure {
    let mut copy = g.clone();
    copy.nodes.iter_mut().for_each(|n| n.id = second(&n.id));
    copy.inputs.iter_mut().for_each(|i| i.name = second(&i.name));
    copy.groups.iter_mut().for_each(|gr| {
        gr.name = second(&gr.name);
        gr.members.iter_mut().for_each(|(_, e)| e.node = second(&e.node));
    });
    copy.edges.iter_mut().for_each(|e| (e.from.node, e.to.node) = (second(&e.from.node), second(&e.to.node)));
    copy.outputs.iter_mut().for_each(|(n, e)| (*n, e.node) = (second(n), second(&e.node)));
    let mut both = g.clone();
    both.nodes.extend(copy.nodes);
    both.inputs.extend(copy.inputs);
    both.groups.extend(copy.groups);
    both.edges.extend(copy.edges);
    both.outputs.extend(copy.outputs);
    both
}

/// Of two outputs of one type, each fed by its own view, the chain refines the one it names,
/// given the view feeding it alone: an effect refining the spine's colours and reading the
/// view's frame number (and nothing else but its history), run on [`twice`] the spine, the
/// second copy's colours halved and its view at another frame, gives on each output named what
/// the chain gives on that output and its view alone, and the two differ. Named none, it says
/// the outputs it could refine; named one the structure lacks or of another type, it says so.
#[test]
fn of_two_outputs_of_one_type_the_named_one_is_refined_with_its_own_view() {
    let g = structure("spine");
    let Some(given) = outputs(&g) else { return };
    let viewed = view(&g).1.ty;
    let numbers = mr_parts::frame_numbers();
    let numbered = |p: &mr_core::Port| numbers.iter().any(|f| f.ty == p.ty && p.reads.iter().any(|r| r.0 == f.part));
    let refined = given_type(&g);
    let reads_only_these = |c: &Component| c.inputs.iter().all(|i| [&refined, &viewed].contains(&&i.category_name()) || i.ty == c.outputs[0].ty);
    let name = effect_where(|c| c.outputs[0].category_name() == refined && c.inputs.iter().any(numbered) && reads_only_these(c));
    // The second copy's outputs: of the type refined, halved.
    let others: Vec<Output> = given.iter().map(|o| if o.ty == refined { halved(o) } else { o.clone() }).collect();
    let (first_view, other_view) = (view_at(&g, 1), view_at(&g, 3));
    let both = twice(&g);
    let mut all = given.clone();
    all.extend(others.iter().map(|o| Output { name: second(&o.name), ..o.clone() }));
    let second_view = (second(&other_view.0), other_view.1.clone(), other_view.2.clone());
    let views = [first_view.clone(), second_view];
    let alone = |outputs: &[Output], seen: &(String, InputElement, Vec<u32>)| {
        Chain::new(mr_parts::library(), vec![Effect::new(&name, &[])]).frame(&g, outputs, std::slice::from_ref(seen)).unwrap().words
    };
    let shown = &given.iter().find(|o| o.ty == refined).unwrap().name;
    let mut ran = vec![];
    for (output, want) in [(shown.clone(), alone(&given, &first_view)), (second(shown), alone(&others, &other_view))] {
        let mut chain = Chain::new(mr_parts::library(), vec![Effect::new(&name, &[])]).refining(Some(output.as_str()));
        let made = chain.frame(&both, &all, &views).unwrap_or_else(|e| panic!("{name} on `{output}`: {e}"));
        assert_eq!(made.words, want, "{name} on `{output}`: not as on it and its view alone");
        ran.push(made.words);
    }
    assert_ne!(ran[0], ran[1], "{name}: the output named changes nothing");
    let chain = |output: Option<&str>| Chain::new(mr_parts::library(), vec![Effect::new(&name, &[])]).refining(output);
    let several = chain(None).frame(&both, &all, &views).unwrap_err();
    assert!(several.contains("several") && several.contains(&format!("`{shown}`")) && several.contains(&format!("`{}`", second(shown))), "{several}");
    let lacking = chain(Some("no_such_output")).frame(&both, &all, &views).unwrap_err();
    assert!(lacking.contains("no output `no_such_output`"), "{lacking}");
    let other = all.iter().find(|o| o.ty != refined).map(|o| o.name.clone());
    if let Some(other) = other {
        let wrong = chain(Some(other.as_str())).frame(&both, &all, &views).unwrap_err();
        assert!(wrong.contains(&format!("`{other}` is a")), "{wrong}");
    }
    let none: Vec<Output> = all.iter().filter(|o| o.ty != refined).cloned().collect();
    let missing = chain(None).frame(&both, &none, &views).unwrap_err();
    assert!(missing.contains("no output") && !missing.contains("several"), "{missing}");
}
