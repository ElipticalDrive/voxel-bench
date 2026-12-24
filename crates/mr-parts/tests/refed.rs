//! A knob changed live remakes its node, its state starting over as at the first frame (a
//! storage made anew is filled again from the world): asked of every component's knobs, once
//! each, and of a renderer started anew.
use mr_testing::holders::{Holder, holders, placed, standing, swapped};
use mr_testing::{frame_stored, graph, unopened};

use mr_core::compile::StoredOutput;
use mr_core::{Graph, Invalid, Program};

const SCREEN: [u32; 2] = [160, 100];

/// The words of every output a fed program of `g` shows at its first two frames, `change` made
/// between them; where it does not compile, why.
fn frames(g: &Graph, change: impl FnOnce(&mut Program)) -> Result<[Vec<StoredOutput>; 2], Vec<Invalid>> {
    let mut p = mr_testing::fed(Program::compile(g, &mr_parts::library())?);
    let frame = |p: &mut _| frame_stored(p, SCREEN).unwrap_or_else(|e| panic!("{e}"));
    let first = frame(&mut p);
    change(&mut p);
    Ok([first, frame(&mut p)])
}

/// A renderer started anew ([`Isolated::restart`]) while its world is fed edits shows the whole
/// world again, as at its first frame, when its feeder starts anew the inputs the restart's
/// reply names (as `fly`'s window does): the restart replays the last value set, a list of
/// edits, and the frame after gives the whole world in its place. The reply names the inputs
/// filling a state that started over: among them those a knob remaking the storage names
/// ([`Program::restarted`]: the world), each an input of the graph, each once.
#[test]
fn a_renderer_started_anew_is_given_the_whole_world() {
    use mr_core::{Isolated, Renderer};
    let _keep = mr_core::Keep::new();
    let g = graph("spine");
    if let Err(e) = Program::compile(&g, &mr_parts::library()) {
        assert!(unopened(&e), "{e:?}");
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let inputs: Vec<(String, String)> = mr_parts::inputs_of(&g);
    let mut feeder = mr_testing::feeder(&inputs);
    feeder.set(mr_testing::world(&g), "edits", 20.0).unwrap();
    let made = g.clone();
    let mut r = Renderer::start("restarted", move || Program::compile(&made, &mr_parts::library()));
    let driven = mr_parts::sized(&g, SCREEN).unwrap();
    let shoot = |r: &Renderer, feeder: &mut mr_parts::Feeder| {
        let values = driven.iter().cloned().chain(feeder.values()).collect();
        let shot = r.shoot_with(vec![], values, true).wait().unwrap();
        mr_parts::images(&shot.outputs.unwrap(), Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1
    };
    let first = shoot(&r, &mut feeder);
    let edited = (0..3).map(|_| shoot(&r, &mut feeder)).last().unwrap();
    assert_ne!(edited.matching(&first), 1.0, "the edits change the image");
    let restarted = r.restart().wait().unwrap();
    assert_eq!(restarted.refused, Vec::<String>::new());
    let named = &restarted.restarted;
    // Each an input of the graph or a member of one (an input of a type of members stands as
    // its members held).
    assert!(named.iter().all(|n| g.inputs.iter().any(|i| mr_parts::feed::is(n, &i.name))), "{named:?}");
    assert!(named.iter().enumerate().all(|(k, n)| !named[..k].contains(n)), "{named:?}");
    let lib = mr_parts::library();
    let store = mr_testing::storage(&g);
    let component = lib.component(&store.component).expect("the storage's component");
    let knob = component.knobs.first().expect("a storage's knob");
    let value = mr_testing::other_values(knob)[0];
    let mut p = Program::compile(&g, &lib).unwrap();
    p.set_knob(&store.id, knob.name, value).unwrap();
    let by_knob = p.restarted();
    assert!(by_knob.iter().any(|i| mr_parts::feed::is(i, mr_testing::world(&g))), "{by_knob:?}");
    assert!(by_knob.iter().all(|i| named.contains(i)), "{by_knob:?} not all in {named:?}");
    feeder.restart_inputs(&restarted.restarted);
    assert_eq!(shoot(&r, &mut feeder).matching(&first), 1.0, "the image after the restart");
}

/// A knob changed live after the first frame gives what a program compiled with the value gives
/// at its second, or at its first (a node counting its frames counts anew, the world still): every knob of every component standing in graphs, set to each other value
/// ([`mr_testing::other_values`]), at every placement its code offers, in the smallest shipped
/// graph holding its type that runs it there ([`mr_testing::holders`]). Once per component,
/// however many graphs hold it. A value a fresh program refuses is skipped, saying so.
#[test]
fn a_knob_set_live_shows_as_compiled() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let made = lib.made();
    let graphs = mr_testing::shipped();
    let (mut knobs, mut differ) = (0, vec![]);
    for (ty, held) in holders(&made, &graphs) {
        for q in standing(&made, ty).filter(|q| !q.component.knobs.is_empty()) {
            for place in mr_core::check::placements(&lib, &q.component) {
                let there = |(file, g, at): Holder| {
                    let was = &made.part(&g.nodes[at].component).expect("listed").component;
                    let g = swapped(&placed(g, at, &place), at, was, (q.name, &q.component), None);
                    match Program::compile(&g, &lib) {
                        Ok(_) => Some((file.to_string(), g, at)),
                        Err(e) => {
                            assert!(e.iter().all(|e| e.unfit || e.unreachable), "{file}: {}: {e:?}", q.name);
                            None
                        }
                    }
                };
                let Some((file, g, at)) = held.iter().copied().find_map(there) else {
                    eprintln!("SKIPPED {} on {}: no shipped graph runs it there", q.name, place.shown);
                    continue;
                };
                for (k, value) in q.component.knobs.iter().flat_map(|k| mr_testing::other_values(k).into_iter().map(move |v| (k, v))) {
                    let what = format!("{} on {} in {file}, knob `{}` at {value}", q.name, place.shown, k.name);
                    let mut fresh = g.clone();
                    let n = &mut fresh.nodes[at];
                    n.knobs.retain(|(name, _)| name != k.name);
                    n.knobs.push((k.name.into(), value));
                    let expected = match frames(&fresh, |_| ()) {
                        Ok(e) => e,
                        Err(e) => {
                            eprintln!("SKIPPED {what}: a fresh program refuses it: {e:?}");
                            continue;
                        }
                    };
                    let set = |p: &mut Program| p.set_knob(&g.nodes[at].id, k.name, value).unwrap_or_else(|e| panic!("{what}: {e}"));
                    let [_, got] = frames(&g, set).unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    assert!(!got.is_empty(), "{what}: nothing shown");
                    let same = |e: &Vec<StoredOutput>| e.iter().map(|o| &o.1).eq(got.iter().map(|o| &o.1));
                    if !expected.iter().any(same) {
                        differ.push(what);
                    }
                    knobs += 1;
                }
            }
        }
    }
    eprintln!("{knobs} knob values");
    assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ.join("\n"));
    assert!(knobs >= 1);
}
