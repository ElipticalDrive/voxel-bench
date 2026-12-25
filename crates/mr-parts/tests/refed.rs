//! A knob changed live remakes its node, its state starting over as at the first frame (a
//! storage made anew is filled again from the world): asked of every component's knobs, once
//! each, and of a renderer started anew.
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use mr_testing::holders::{Holder, holders, placed, standing, swapped};
use mr_testing::{frame_stored, structure, unopened};

use mr_core::compile::StoredOutput;
use mr_core::{BuiltStructure, Invalid, Program};

const SCREEN: [u32; 2] = [160, 100];

/// The words of every output a fed program of `g` shows at its first two frames, `change` made
/// between them; where it does not compile, why.
fn frames(g: &BuiltStructure, change: impl FnOnce(&mut Program)) -> Result<[Vec<StoredOutput>; 2], Vec<Invalid>> {
    let mut p = mr_testing::fed(Program::compile(g, &mr_parts::library())?);
    let frame = |p: &mut _| frame_stored(p, SCREEN).unwrap_or_else(|e| panic!("{e}"));
    let first = frame(&mut p);
    change(&mut p);
    Ok([first, frame(&mut p)])
}

/// A renderer started anew ([`Isolated::restart`]) while its world is fed edits shows the world
/// as it is held now, its edits included, when its feeder starts anew the inputs the restart's
/// reply names (as `fly`'s window does): what one never restarted shows at the same frame. The
/// restart replays the last value set, a list of edits, and the frame after gives what is held in
/// its place. The reply names the inputs filling a state that started over: among them those a
/// knob remaking the storage names ([`Program::restarted`]: the world), each an input of the
/// structure, each once.
#[test]
fn a_renderer_started_anew_is_given_the_world_held_now() {
    use mr_core::{Isolated, Renderer};
    let _keep = mr_core::Keep::new();
    let g = structure("spine");
    if let Err(e) = Program::compile(&g, &mr_parts::library()) {
        assert!(unopened(&e), "{e:?}");
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let inputs: Vec<(String, String)> = mr_parts::inputs_of(&g);
    let mut feeder = mr_testing::feeder(&inputs);
    feeder.set(mr_testing::world(&g), "edits", 20.0).unwrap();
    let start = |name: &str| {
        let made = g.clone();
        Renderer::start(name, move || Program::compile(&made, &mr_parts::library()))
    };
    let mut r = start("restarted");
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
    // Each an input of the structure or a member of one (an input of a type of members stands as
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
    let shown = shoot(&r, &mut feeder);
    let (kept, mut beside) = (start("kept"), mr_testing::feeder(&inputs));
    beside.set(mr_testing::world(&g), "edits", 20.0).unwrap();
    let now = (0..5).map(|_| shoot(&kept, &mut beside)).last().unwrap();
    assert_ne!(now.matching(&first), 1.0, "the edits change the image");
    assert_eq!(shown.matching(&now), 1.0, "the image after the restart");
}

/// The tests' world, its changes planted: its first value, then one clearing a strip of its floor
/// and setting a block above it, then none.
fn edited_once() -> (&'static str, mr_parts::World) {
    fn tests_world() -> mr_parts::World {
        mr_parts::worlds().into_iter().find(|w| w.0 == mr_testing::tests_world()).unwrap().1
    }
    fn changes(values: &[f64]) -> mr_parts::Feed {
        let whole = tests_world().members().into_iter().find(|m| m.1.changes.is_some()).unwrap().2;
        let (mut whole, mut value) = (whole(values), 0);
        Box::new(move || {
            value += 1;
            let strip = (0..32).flat_map(|x| (4..14).map(move |z| [x, 0, z, 0]));
            let block = (12..20).flat_map(|x| (20..24).map(move |y| [x, y, 10, 5]));
            match value {
                1 => whole(),
                2 => strip.chain(block).flatten().collect(),
                _ => vec![],
            }
        })
    }
    fn feed(path: &str) -> Option<mr_parts::NewFeed> {
        let of_changes = |m: &(String, mr_core::Port, _)| m.0 == path && m.1.changes.is_some();
        match tests_world().members().iter().any(of_changes) {
            true => Some(changes),
            false => (tests_world().feed)(path),
        }
    }
    ("edited_once", mr_parts::World { feed, ..tests_world() })
}

/// `g` with every node standing twice, its twin named `ID_twin`, reading the same inputs; each
/// output is shown of the twin too, as `NAME_twin`.
fn twinned(g: &BuiltStructure) -> BuiltStructure {
    let mut out = g.clone();
    let twin = |id: &str| if g.nodes.iter().any(|n| n.id == id) { format!("{id}_twin") } else { id.to_string() };
    out.nodes.extend(g.nodes.iter().cloned().map(|mut n| {
        n.id = twin(&n.id);
        n
    }));
    out.edges.extend(g.edges.iter().cloned().map(|mut e| {
        (e.from.node, e.to.node) = (twin(&e.from.node), twin(&e.to.node));
        e
    }));
    out.outputs.extend(g.outputs.iter().cloned().map(|(name, mut end)| {
        end.node = twin(&end.node);
        (format!("{name}_twin"), end)
    }));
    out
}

/// Two storages of one world, a cell cleared and others set after its first value: a knob
/// remaking one of them alone has it given the world held now, so it answers as the other does,
/// and as before.
#[test]
fn a_storage_remade_answers_as_the_one_beside_it() {
    let _keep = mr_core::Keep::new();
    let (g, mut lib) = (structure("spine"), mr_parts::library());
    let store = mr_testing::storage(&g);
    let component = lib.component(&store.component).expect("the storage's component");
    let knob = component.knobs.first().expect("a storage's knob");
    let mut both = twinned(&g);
    mr_testing::together(&mut both, &mut lib);
    let p = Program::compile(&both, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let feeder = mr_parts::Feeder::among(&[edited_once()], &p.inputs(), &[]).unwrap();
    let mut p = mr_parts::Fed::of(p, feeder);
    let mut shown = |change: &dyn Fn(&mut Program)| {
        change(&mut p.program);
        let images = mr_testing::frame(&mut p, SCREEN).unwrap_or_else(|e| panic!("{e}"));
        let of = |name: &str| images.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}")).1.rgb.clone();
        [of("o.image"), of("o.image_twin")]
    };
    let [first, _] = shown(&|_| ());
    let [edited, beside] = shown(&|_| ());
    assert!(edited == beside && edited != first, "the edits change both images alike");
    let [remade, beside] = shown(&|p| p.set_knob(&store.id, knob.name, mr_testing::other_values(knob)[0]).unwrap());
    assert!(beside == edited, "the storage beside it");
    assert!(remade == edited, "the storage remade");
}

/// The tests' world held in part: the cells of a window along x, moved by a number the program
/// sets, the floor alone standing for what lies outside, all of one material.
struct Window {
    whole: Vec<[u32; 4]>,
    at: Arc<AtomicI32>,
    /// The cells its values so far come to.
    held: BTreeMap<[u32; 3], u32>,
}

impl mr_parts::Supplier for Window {
    fn next(&mut self) -> Vec<u32> {
        let at = self.at.load(Ordering::Relaxed);
        let stands = |&[x, y, z, material]: &[u32; 4]| match (at..at + 16).contains(&(x as i32)) {
            true => Some(([x, y, z], material)),
            false => (y == 0).then_some(([x, y, z], 1)),
        };
        let now: BTreeMap<_, _> = self.whole.iter().filter_map(stands).collect();
        let gone = self.held.keys().filter(|c| !now.contains_key(*c)).map(|&c| (c, 0));
        let come = now.iter().filter(|(c, m)| self.held.get(*c) != Some(m)).map(|(&c, &m)| (c, m));
        let changes = gone.chain(come).flat_map(|([x, y, z], m)| [x, y, z, m]).collect();
        self.held = now;
        changes
    }
    fn held(&mut self) -> Vec<u32> {
        self.held.iter().flat_map(|(&[x, y, z], &m)| [x, y, z, m]).collect()
    }
}

/// A program's own supplier of the world's changes, a window moved while it runs, the rest of the
/// world the tests': of two storages, the one a knob remakes is given what the supplier holds now,
/// so it answers as the one beside it, the window standing or moving in that frame.
#[test]
fn a_storage_remade_is_given_what_the_programs_own_supplier_holds() {
    let _keep = mr_core::Keep::new();
    let (g, mut lib) = (structure("spine"), mr_parts::library());
    let store = mr_testing::storage(&g);
    let component = lib.component(&store.component).expect("the storage's component");
    let knob = component.knobs.first().expect("a storage's knob");
    let mut both = twinned(&g);
    mr_testing::together(&mut both, &mut lib);
    let p = Program::compile(&both, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let mut feeder = mr_testing::feeder(&p.inputs());
    let changes = |i: &&(String, String)| mr_core::input::stored_type(&lib, &i.1).unwrap().changes.is_some();
    let inputs = p.inputs();
    let input = inputs.iter().find(changes).expect("the world's changes");
    let first = feeder.values().into_iter().find(|v| v.0 == input.0).unwrap().2;
    let at = Arc::new(AtomicI32::new(0));
    let window = || Window { whole: first.as_chunks::<4>().0.to_vec(), at: at.clone(), held: BTreeMap::new() };
    let begun = feeder.supplying(input, Box::new(window())).unwrap_err();
    assert!(begun.contains(&input.0), "{begun}");
    let mut feeder = mr_testing::feeder(&inputs);
    feeder.supplying(input, Box::new(window())).unwrap();
    let mut p = mr_parts::Fed::of(p, feeder);
    let (name, other) = (knob.name, mr_testing::other_values(knob)[0]);
    let mut shown = |to: i32, set: Option<f64>| {
        at.store(to, Ordering::Relaxed);
        if let Some(value) = set {
            p.program.set_knob(&store.id, name, value).unwrap();
        }
        let images = mr_testing::frame(&mut p, SCREEN).unwrap_or_else(|e| panic!("{e}"));
        let of = |name: &str| images.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}")).1.rgb.clone();
        let [image, beside] = [of("o.image"), of("o.image_twin")];
        assert!(image == beside, "the two storages, the window at {to}");
        image
    };
    let first = shown(0, None);
    let moved = shown(8, None);
    assert!(moved != first, "the window moved");
    assert!(shown(8, Some(other)) == moved, "the storage remade, the window standing");
    assert!(shown(16, Some(knob.default_value())) != moved, "the storage remade as the window moves");
}

/// A world's setting changed while its program runs shows the world of the new value alone, as a
/// program given it from the first frame does: no cell of the world before is left.
#[test]
fn a_world_set_anew_leaves_none_of_the_one_before() {
    let _keep = mr_core::Keep::new();
    let g = structure("spine");
    let made = || mr_testing::fed(Program::compile(&g, &mr_parts::library()).unwrap_or_else(|e| panic!("{e:?}")));
    let smaller = |p: &mut mr_parts::Fed| p.feeder.set(mr_testing::world(&g), "size", 12.0).unwrap();
    let image = |p: &mut mr_parts::Fed| mr_testing::frame(p, SCREEN).unwrap().into_iter().find(|(n, _)| n == "image").unwrap().1.rgb;
    let (mut set, mut fresh) = (made(), made());
    let before = image(&mut set);
    smaller(&mut set);
    smaller(&mut fresh);
    let expected = image(&mut fresh);
    assert!(before != expected, "the setting changes the image");
    assert!(image(&mut set) == expected, "cells of the world before are left");
}

/// A knob changed live after the first frame gives what a program compiled with the value gives
/// at its second, or at its first (a node counting its frames counts anew, the world still): every knob of every component standing in structures, set to each other value
/// ([`mr_testing::other_values`]), at every placement its code offers, in the smallest shipped
/// structure holding its type that runs it there ([`mr_testing::holders`]). Once per component,
/// however many structures hold it. A value a fresh program refuses is skipped, saying so.
#[test]
fn a_knob_set_live_shows_as_compiled() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let made = lib.made();
    let structures = mr_testing::shipped();
    let (mut knobs, mut differ) = (0, vec![]);
    for (ty, held) in holders(&made, &structures) {
        for q in standing(&made, ty).filter(|q| !q.component.knobs.is_empty()) {
            for place in mr_core::check::placements(&lib, &q.component) {
                let there = |(file, g, at): Holder| {
                    let g = swapped(&placed(g, at, &place), at, (q.name, &q.component));
                    match Program::compile(&g, &lib) {
                        Ok(_) => Some((file.to_string(), g, at)),
                        Err(e) => {
                            assert!(e.iter().all(|e| e.unfit || e.unreachable), "{file}: {}: {e:?}", q.name);
                            None
                        }
                    }
                };
                let Some((file, g, at)) = held.iter().copied().find_map(there) else {
                    eprintln!("SKIPPED {} on {}: no shipped structure runs it there", q.name, place.shown);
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
