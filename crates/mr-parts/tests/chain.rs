//! The program's chain of post effects. In its divided form ([`mr_testing::divided`]), run after a
//! structure on its outputs: a tone curve run by
//! the chain is the curve worked on the host, before and after its knob changes; each post effect
//! fed by the spine runs by a chain after it, and each so is its reference run so; a type
//! nothing given is of is refused by name; a history begins with the frame's own colours, and a
//! restart drops the one an effect holds; and of
//! two outputs of one type, each fed by its own view, the chain refines the one it names, given
//! the view feeding it, and says which it could refine where it names none; and an effect gives
//! its colours in the form the view feeding the output refined asks, the headroom among it.
//!
//! The effects as nodes behind the structure ([`appended`]): each as its divided form; a picture on
//! the GPU stays there; a part of the view only an effect reads is given; an effect is on a unit it
//! has code for, or refused by name; the nodes keep their names as others come and go.
//!
//! The step closing every chain: a picture made for a second view of another size comes out at the
//! size of the view handed in, each pixel the mean over what it covers; at the view's size no
//! node is added; the effects before it work on the picture as made, and are given nothing of
//! another size; which component stands there is chosen among those declaring it.
use mr_core::compile::Output;
use mr_core::input::InputElement;
use mr_core::{Component, BuiltStructure, Options};
use mr_parts::chain::{Effect, appended, bare, closing, names, places};
use mr_testing::divided::Chain;
use mr_testing::scaled::{SCALED, scaled};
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

/// `effects` as nodes of `g` ([`appended`]), refining its only output of their type.
fn behind(g: &BuiltStructure, lib: &mr_core::Library, effects: &[Effect]) -> BuiltStructure {
    appended(g, lib, effects, None, None).unwrap_or_else(|e| panic!("{}: {e}", effects[0].component))
}

/// Options fusing and building nothing: many programs are compiled for a frame or two.
fn unbuilt() -> Options {
    Options { fuse: false, swap_checks: 0, ..Options::default() }
}

/// `frames` frames of `g` at [`SIZE`] given the whole view of the frame numbered `frame`, each
/// the words of its output `name`; `None` where its devices cannot be opened here.
fn run_whole(g: &BuiltStructure, lib: &mr_core::Library, name: &str, frame: u32, frames: usize) -> Option<Vec<Vec<u32>>> {
    let mut p = compiled(g, lib, unbuilt())?.unwrap_or_else(|e| panic!("{}", mr_core::compile::said(&e)));
    let (input, element, words) = view_at(g, frame);
    p.set_input(&input, &element, words).unwrap();
    let words = |all: Vec<Output>| all.into_iter().find(|o| o.name == name).unwrap().words.to_vec();
    Some((0..frames).map(|_| words(mr_testing::Framed::outputs(&mut p).unwrap_or_else(|e| panic!("{e}")))).collect())
}

/// The picture and the effect behind it on the GPU, only the picture refined asked for: nothing
/// more is read back, or sent there, than by the structure alone asked for its picture, so
/// neither the bare picture nor the effect's inputs cross to the host. The effect stands on the
/// unit of what writes the picture, none said.
#[test]
fn an_effect_behind_a_picture_on_the_gpu_leaves_it_there() {
    use mr_parts::planted::bare as planted;
    let lib = planted::library();
    let g = structure("heights walk.place=gpu prim.place=gpu shade.place=gpu");
    let shown = g.outputs[0].0.clone();
    let refined = behind(&g, &lib, &[Effect::new(planted::HALVED, &[]), Effect::new(planted::HALVED, &[])]);
    let gpu = g.nodes.iter().find(|n| n.id == g.outputs[0].1.node).unwrap().unit.clone();
    assert!(gpu.is_some());
    assert!(refined.nodes[g.nodes.len()..].iter().all(|n| n.unit == gpu), "{refined}");
    let run = |g: &BuiltStructure| {
        let options = unbuilt();
        let mut p = mr_testing::fed(compiled(g, &lib, options)?.unwrap_or_else(|e| panic!("{}", mr_core::compile::said(&e))));
        p.program.want_outputs(Some(&[shown.as_str()])).unwrap();
        outputs_at(&mut p, SIZE).unwrap();
        // The view differs, so the picture is made again.
        p.program.set_input_field("view", "shift", 0.5).unwrap();
        let out = outputs_at(&mut p, SIZE).unwrap();
        assert_eq!(out.iter().map(|o| &o.name).collect::<Vec<_>>(), [&shown]);
        Some((out[0].clone(), [p.program.outputs_read(), p.program.downloaded(), p.program.uploaded()]))
    };
    let (Some((plain, alone)), Some((made, behind))) = (run(&g), run(&refined)) else {
        return eprintln!("SKIPPED: no device opens");
    };
    assert_eq!(floats(&made), floats(&plain).iter().map(|c| c * 0.25).collect::<Vec<_>>());
    assert_eq!(behind, alone, "values read back, bytes read back, bytes sent");
}

/// Every post effect refining what the spine gives, as a node behind it, gives in two frames what
/// its divided form does, a program of its own run on the spine's outputs, within the rounding
/// bound its chain states.
#[test]
fn each_post_effect_appended_is_its_divided_form() {
    let lib = mr_parts::library();
    let g = giving_more(&structure("spine"));
    let Some(given) = outputs(&g) else { return };
    let mut differ = vec![];
    for (name, c) in fed_effects(&g) {
        let (divided, bound) = chained(&g, &given, name, &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
        let made = behind(&g, &lib, &[Effect::new(name, &[])]);
        let shown = &g.outputs[0].0;
        assert_eq!(made.outputs.last().unwrap(), &(bare(shown), g.outputs[0].1.clone()));
        let appended = run_whole(&made, &lib, shown, 1, 2).unwrap();
        let mut compared = mr_core::check::Compared::new(name, &c.outputs[0].stored_form().unwrap());
        for (a, b) in appended.iter().zip(&divided) {
            assert_eq!(a.len(), b.len(), "{name}");
            compared.add(a, b);
        }
        if compared.beyond(bound).next().is_some() {
            differ.push(format!("{name}: {:?}, bound {bound}", compared.kinds));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// The first effect refining the spine's picture that reads the frame's number, which no node of
/// the spine reads.
fn numbered_effect(g: &BuiltStructure) -> &'static str {
    let numbers = mr_parts::frame_numbers();
    let numbered = |p: &mr_core::Port| numbers.iter().any(|f| f.ty == p.ty && p.reads.iter().any(|r| r.0 == f.part));
    fed_effects(g).into_iter().find(|(_, c)| c.inputs.iter().any(numbered)).expect("an effect reading the frame's number").0
}

/// An effect reading a part of the view no node of the structure reads is given it: the view of
/// the program with it holds the frame's number, that of the one without does not, and another
/// number is another picture.
#[test]
fn an_effect_reads_a_part_of_the_view_no_node_reads() {
    let lib = mr_parts::library();
    let g = structure("spine");
    let effect = numbered_effect(&g);
    let made = behind(&g, &lib, &[Effect::new(effect, &[])]);
    let numbers = mr_parts::frame_numbers();
    let holds = |g: &BuiltStructure| {
        let p = compiled(g, &lib, unbuilt()).unwrap().unwrap();
        let element = p.input_element("view").unwrap();
        element.parts.iter().any(|p| numbers.iter().any(|f| f.part == p))
    };
    assert!(!holds(&g) && holds(&made), "{effect}");
    let at = |frame: u32| run_whole(&made, &lib, &g.outputs[0].0, frame, 1).unwrap();
    assert_ne!(at(1), at(3), "{effect}: the frame's number changes nothing");
}

/// An effect given a unit it has no code for, or one the structure has not, is refused naming
/// it; one whose component has no code where the picture is written runs on the default unit, and
/// where it has none there either is refused naming that; given one it has code for, it is there.
#[test]
fn an_effect_is_on_a_unit_it_has_code_for_or_refused_by_name() {
    use mr_parts::planted::bare as planted;
    let mut lib = planted::library();
    let native = planted::found().apis.0;
    lib.components_mut().push(("hosted", mr_core::component_maker(move || {
        let mut c = planted::half();
        c.code.retain(|(api, _)| *api == native);
        c.functions.iter_mut().for_each(|f| f.apis.retain(|api| *api == native));
        c
    })));
    let mut g = structure("heights shade.place=gpu");
    let gpu = g.topology.units[0].name.clone();
    let on = |g: &BuiltStructure, effect: &str, place: Option<&str>| {
        appended(g, &lib, &[Effect { place: place.map(Into::into), ..Effect::new(effect, &[]) }], None, None)
    };
    let unit = |g: Result<BuiltStructure, String>| g.unwrap().nodes.pop().unwrap().unit;
    assert_eq!(unit(on(&g, planted::HALVED, None)), Some(gpu.clone()));
    assert_eq!(unit(on(&g, "hosted", None)), None);
    let refused = on(&g, "hosted", Some(&gpu)).unwrap_err();
    assert!(refused.contains("`hosted`") && refused.contains(&format!("unit `{gpu}`")), "{refused}");
    let lacking = on(&g, planted::HALVED, Some("nowhere")).unwrap_err();
    assert!(lacking.contains("unit `nowhere`"), "{lacking}");
    let host = lib.apis().iter().flat_map(|(_, a)| (a.reaches)()).find(|r| r.host).unwrap().device;
    g.topology.units.push(mr_core::UnitSpec::on("cores", &[host]));
    assert_eq!(unit(on(&g, planted::HALVED, Some("cores"))), Some("cores".into()));
    let of = |c: &str| places(&g, &lib, &lib.component(c).unwrap()).into_iter().map(String::from).collect::<Vec<_>>();
    assert_eq!((of(planted::HALVED), of("hosted")), (vec![gpu.clone(), "cores".into()], vec!["cores".to_string()]));
    g.topology.default = Some(gpu.clone());
    let refused = on(&g, "hosted", None).unwrap_err();
    assert!(refused.contains(&format!("unit `{gpu}`")), "{refused}");
}

/// The nodes of a chain are named by their component and which of it they are, whatever stands
/// around them, and take no name of the structure; a structure giving an output of the name the
/// bare picture takes is refused.
#[test]
fn the_nodes_of_a_chain_keep_their_names() {
    use mr_parts::planted::bare as planted;
    let lib = planted::library();
    let mut g = structure("spine");
    let half = || Effect::new(planted::HALVED, &[]);
    let other = || Effect::new(numbered_effect(&structure("spine")), &[]);
    let first = names(&g, &[half(), other(), half()]);
    assert_eq!([&first[0], &first[2]], ["half_1", "half_2"]);
    assert_eq!(names(&g, &[other(), half()]), [first[1].clone(), first[0].clone()]);
    mr_testing::node_mut(&mut g, "cam").id = "half_1".into();
    let cam = |e: &mut mr_core::structure::End| if e.node == "cam" { e.node = "half_1".into() };
    g.edges.iter_mut().for_each(|e| (cam(&mut e.from), cam(&mut e.to)).1);
    let made = behind(&g, &lib, &[half()]);
    assert_eq!(made.nodes.iter().filter(|n| n.id == "half_1").count(), 1);
    compiled(&made, &lib, unbuilt()).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    let end = g.outputs[0].1.to_string();
    let kept = bare(&g.outputs[0].0);
    mr_testing::show(&mut g, &kept, &end);
    let refused = appended(&g, &lib, &[half()], None, Some("image")).unwrap_err();
    assert!(refused.contains(&format!("`{kept}`")), "{refused}");
}

/// Effects put behind a running structure read more of its view than was read: the view given
/// whole before, somewhere else than the structure says, is the one of the first frame with them,
/// not the structure's own.
#[test]
fn a_view_given_whole_stays_given_as_an_effect_reads_more_of_it() {
    let lib = mr_parts::library();
    let g = structure("spine");
    let made = behind(&g, &lib, &[Effect::new(numbered_effect(&g), &[])]);
    let shown = &g.outputs[0].0;
    let options = Options { builds: mr_core::Builds::Wait, ..unbuilt() };
    let mut p = compiled(&g, &lib, options).unwrap().unwrap();
    let mut moved = g.clone();
    mr_testing::set_field(&mut moved, "view", "shift", Some(0.5));
    let (input, element, words) = view(&moved);
    assert_ne!(words, view(&g).2, "the view is where the structure says");
    p.set_input(&input, &element, words.clone()).unwrap();
    let frame = |p: &mut mr_core::Program| mr_testing::Framed::outputs(p).unwrap_or_else(|e| panic!("{e}"));
    let before = frame(&mut p);
    p.take_structure(&made);
    p.took_structure().unwrap().unwrap();
    let out = p.next_values().unwrap();
    let of = |name: &str| out.iter().find(|o| o.name == name).unwrap().words.clone();
    assert_eq!(of(&bare(shown)), before[0].words, "the picture from elsewhere");
    let mut fresh = compiled(&made, &lib, options).unwrap().unwrap();
    fresh.set_input(&input, &element, words).unwrap();
    let want = frame(&mut fresh);
    assert_eq!(of(shown), want.iter().find(|o| o.name == *shown).unwrap().words);
}

/// The colours `picture`, `from` large, brought to [`SIZE`] by hand where each side of the one is a
/// whole number of times the other: the mean of the pixels a new one covers, or the one it lies in.
fn brought(picture: &[f32], from: [u32; 2]) -> Vec<f32> {
    let spans = [0, 1].map(|a| move |x: u32| {
        assert!(from[a].is_multiple_of(SIZE[a]) || SIZE[a].is_multiple_of(from[a]));
        let first = x * from[a] / SIZE[a];
        first..first + (from[a] / SIZE[a]).max(1)
    });
    let mut made = vec![];
    for y in 0..SIZE[1] {
        for x in 0..SIZE[0] {
            for k in 0..3 {
                let met: Vec<f64> = spans[1](y).flat_map(|j| spans[0](x).map(move |i| (j * from[0] + i) * 3 + k)).map(|at| f64::from(picture[at as usize])).collect();
                made.push((met.iter().sum::<f64>() / met.len() as f64) as f32);
            }
        }
    }
    made
}

/// Two pictures of one size, alike within a millionth.
fn alike(made: &[f32], want: &[f32], what: &str) {
    assert_eq!(made.len(), want.len(), "{what}: the size");
    let off = made.iter().zip(want).position(|(a, b)| (a - b).abs() > 1e-6 * b.abs().max(1.0));
    assert_eq!(off.map(|k| (k, made[k], want[k])), None, "{what}");
}

/// A structure making its picture for a view half as wide and high as the one it is handed, or
/// twice, gives it at the size of the one handed in: each pixel the one it lies in, or the mean of
/// its four samples; the picture as made stays beside it, and is the one the structure gives for
/// a view of that size. So it is with no effect in the chain, the step being always there.
#[test]
fn a_picture_of_another_size_comes_out_at_the_views() {
    let plain = structure("spine");
    let shown = &plain.outputs[0].0;
    for (by, from) in [(0.5, SIZE.map(|n| n / 2)), (2.0, SIZE.map(|n| n * 2))] {
        let (lib, g) = scaled(&plain, by);
        let made = appended(&g, &lib, &[], None, None).unwrap();
        assert_eq!(made.nodes.len(), g.nodes.len() + 1, "one step");
        let Some(picture) = run_whole(&made, &lib, shown, 1, 1) else { return };
        let samples = run_whole(&made, &lib, &bare(shown), 1, 1).unwrap();
        let mut p = compiled(&plain, &lib, unbuilt()).unwrap().unwrap();
        assert_eq!(samples[0], outputs_at(&mut p, from).unwrap()[0].words.to_vec(), "{by}: not the picture of that size");
        let [picture, samples] = [&picture[0], &samples[0]].map(|w| w.iter().map(|w| f32::from_bits(*w)).collect::<Vec<_>>());
        assert!(samples.iter().any(|c| *c != samples[0]), "a picture of one colour shows nothing");
        alike(&picture, &brought(&samples, from), &format!("{by} times the view's size"));
    }
}

/// A picture over the view handed in has its size: no node is added for it, so its words are those
/// of the structure alone, and behind effects those of the effects alone.
#[test]
fn at_the_views_size_no_step_is_added() {
    use mr_parts::planted::bare as planted;
    let lib = planted::library();
    let g = structure("spine");
    assert_eq!(appended(&g, &lib, &[], None, None).unwrap(), g);
    let made = behind(&g, &lib, &[Effect::new(planted::HALVED, &[])]);
    assert_eq!(made.nodes.len(), g.nodes.len() + 1);
}

/// The effects before the step work on the picture as made: each reads the view it was made for,
/// the step alone the one handed in; and an output over the grid of another view is given to none
/// of them, the type refused by name.
#[test]
fn effects_work_on_the_picture_as_made() {
    use mr_parts::planted::bare as planted;
    let plain = structure("spine");
    let shown = &plain.outputs[0].0;
    let (mut lib, g) = scaled(&plain, 0.5);
    lib.components_mut().push((planted::HALVED, mr_core::component_maker(planted::half)));
    let made = behind(&g, &lib, &[Effect::new(planted::HALVED, &[])]);
    let step = made.nodes.last().unwrap();
    let read = |node: &str| made.edges.iter().filter(|e| e.to.node == node).map(|e| e.from.node.clone()).collect::<Vec<_>>();
    let ids = &names(&g, &[Effect::new(planted::HALVED, &[])])[0];
    assert!(read(ids).contains(&SCALED.to_string()) && !read(ids).contains(&"view".to_string()), "{made}");
    assert!(["view", SCALED, ids].iter().all(|n| read(&step.id).contains(&n.to_string())), "{made}");
    let Some(picture) = run_whole(&made, &lib, shown, 1, 1) else { return };
    let samples = run_whole(&made, &lib, &bare(shown), 1, 1).unwrap();
    let [picture, samples] = [&picture[0], &samples[0]].map(|w| w.iter().map(|w| f32::from_bits(*w)).collect::<Vec<_>>());
    let half: Vec<f32> = samples.iter().map(|c| c * 0.5).collect();
    alike(&picture, &brought(&half, SIZE.map(|n| n / 2)), "halved, then brought to the view's size");

    // The hits of a second query, over the view handed in, are given besides.
    let rays = mr_testing::rays(&plain).clone();
    let mut more = g.clone();
    more.nodes.push(mr_core::structure::NodeSpec { id: "whole".into(), ..rays.clone() });
    more.edges.extend(plain.edges.iter().filter(|e| e.to.node == rays.id).map(|e| {
        let mut e = e.clone();
        e.to.node = "whole".into();
        e
    }));
    let hits = lib.component(&rays.component).unwrap().outputs[0].clone();
    let (name, _) = fed_effects(&giving_more(&plain)).into_iter().find(|(_, c)| c.inputs.iter().any(|i| i.typed() == hits.typed())).expect("an effect reading hits");
    let giving = |node: &str| {
        let mut g = more.clone();
        mr_testing::show(&mut g, "more", &format!("{node}.{}", hits.name));
        appended(&g, &lib, &[Effect::new(name, &[])], None, None)
    };
    giving(&rays.id).unwrap_or_else(|e| panic!("{name}, given hits of the picture's size: {e}"));
    let refused = giving("whole").unwrap_err();
    assert!(refused.contains(&format!("needs a `{}`, which nothing given is", hits.category_name())), "{refused}");
}

/// Any component declaring that it brings a picture from one view's size to another's closes the
/// chain where chosen; one that does not is refused by name. Of two pictures of another size and no
/// effect, the one named is brought to the view's, and none named they are both named.
#[test]
fn the_step_is_chosen_among_those_declaring_it() {
    let plain = structure("spine");
    let (mut lib, mut g) = scaled(&plain, 0.5);
    let first = closing(&lib)[0];
    let make = lib.listed(first).unwrap().1.clone();
    lib.components_mut().push(("another", make));
    assert_eq!(closing(&lib).last(), Some(&"another"));
    let component = |g: &BuiltStructure| g.nodes.last().unwrap().component.clone();
    assert_eq!(component(&appended(&g, &lib, &[], None, None).unwrap()), first);
    assert_eq!(component(&appended(&g, &lib, &[], Some(&Effect::new("another", &[])), None).unwrap()), "another");
    let wrong = effect_where(curve);
    let refused = appended(&g, &lib, &[], Some(&Effect::new(&wrong, &[])), None).unwrap_err();
    assert!(refused.contains(&format!("`{wrong}`")), "{refused}");

    let end = g.outputs[0].1.to_string();
    mr_testing::show(&mut g, "again", &end);
    let several = appended(&g, &lib, &[], None, None).unwrap_err();
    assert!(several.contains(&format!("`{}`", g.outputs[0].0)) && several.contains("`again`"), "{several}");
    let made = appended(&g, &lib, &[], None, Some("again")).unwrap();
    assert_eq!(made.outputs[0], g.outputs[0]);
    assert_eq!(made.outputs.last().unwrap().0, bare("again"));
}
