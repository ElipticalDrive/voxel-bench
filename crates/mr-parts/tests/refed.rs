//! A knob changed live remakes its node, its state starting over as at the first frame: a
//! storage made anew is filled again from the world, as at the first frame. For every storage
//! fitting the spine (spine, its storage's component swapped) and every knob it declares,
//! set to another value (each mode other than its default; a magnitude: twice its default, or
//! 1), the image of the frame after `Program::set_knob` equals the image of a program compiled
//! with that knob value from the start: the same world, the same camera. A value a fresh program
//! refuses is skipped, saying so.
use mr_testing::{frame, graph, unopened};

use mr_core::{Graph, Program};
use mr_parts::image::Image;

const SCREEN: [u32; 2] = [160, 100];

/// The images a fed program of `g` shows at its second frame, after `change` between the frames.
fn images(g: &Graph, change: impl FnOnce(&mut Program) -> Result<(), String>) -> Result<Vec<(String, Image)>, String> {
    let lib = mr_parts::library();
    let mut p = Program::compile(g, &lib).map(mr_testing::fed).map_err(|e| format!("{e:?}"))?;
    frame(&mut p, SCREEN).map_err(|e| e.to_string())?;
    change(&mut p)?;
    frame(&mut p, SCREEN).map_err(|e| e.to_string())
}

/// [`images`]' output `image`.
fn image(g: &Graph, change: impl FnOnce(&mut Program) -> Result<(), String>) -> Result<Image, String> {
    Ok(images(g, change)?.into_iter().find(|(n, _)| n == "image").expect("an image").1)
}

#[test]
fn a_storage_remade_by_a_knob_is_filled_again_from_the_world() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let spine = graph("spine");
    let store = mr_testing::storage(&spine).id.clone();
    if let Err(e) = Program::compile(&spine, &lib) {
        assert!(unopened(&e), "{e:?}");
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let (mut storages, mut knobs) = (0, 0);
    for (c, make) in lib.components() {
        let mut g = spine.clone();
        g.nodes.iter_mut().find(|n| n.id == store).unwrap().component = c.to_string();
        if Program::compile(&g, &lib).is_err() {
            continue;
        }
        storages += 1;
        for k in &make().knobs {
            for value in mr_testing::other_values(k) {
                let what = format!("{c}, knob `{}` at {value}", k.name);
                let mut fresh = g.clone();
                fresh.nodes.iter_mut().find(|n| n.id == store).unwrap().knobs.push((k.name.into(), value));
                let expected = match image(&fresh, |_| Ok(())) {
                    Ok(i) => i,
                    Err(e) => {
                        eprintln!("SKIPPED {what}: a fresh program refuses it: {e}");
                        continue;
                    }
                };
                let got = image(&g, |p| p.set_knob(&store, k.name, value)).unwrap_or_else(|e| panic!("{what}: {e}"));
                assert_eq!(got.matching(&expected), 1.0, "{what}: the image after the change");
                knobs += 1;
            }
        }
    }
    eprintln!("{storages} storages, {knobs} knob values");
    assert!(storages >= 2 && knobs >= 1, "{storages} storages, {knobs} knob values");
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

/// A knob changed live on any node of a shipped graph remakes it as a program compiled with the
/// value makes it: for every shipped graph, every node, every knob its component declares, set
/// to another value, the images of the frame after `Program::set_knob` equal those of a program
/// compiled with that knob value from the start (both changed after the first frame). A value
/// a fresh program refuses is skipped, saying so.
#[test]
fn a_knob_set_live_on_any_node_of_a_shipped_graph_shows_as_compiled() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let (mut graphs, mut knobs, mut differ) = (0, 0, vec![]);
    // Beside the shipped programs, the components a setting chooses in them, and on the GPU the
    // nodes no shipped program places there.
    let set = &[
        "spine walk=brute_walk",
        "spine-sunlit shade=soft_shadows view.extent=1",
        "faces raster=hardware_face_raster raster.place=gpu shade.place=gpu",
        "blocks bvh=hardware_box_query prim.place=gpu shade.place=gpu",
        "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu",
        "columns march.place=gpu shade.place=gpu",
        "heights walk.place=gpu prim.place=gpu shade.place=gpu",
        "discover store.place=gpu walk.place=gpu disc.place=gpu shade.place=gpu",
        "textured walk.place=gpu prim.place=gpu shade.place=gpu",
    ];
    for (name, g) in mr_testing::shipped_and(set) {
        if let Err(e) = Program::compile(&g, &lib) {
            assert!(unopened(&e), "{name}: {e:?}");
            eprintln!("SKIPPED {name}: {e:?}");
            continue;
        }
        graphs += 1;
        for node in &g.nodes {
            let Some(c) = lib.component(&node.component) else { continue };
            for k in &c.knobs {
                for value in mr_testing::other_values(k) {
                    let what = format!("{name}: {}, knob `{}` at {value}", node.id, k.name);
                    let mut fresh = g.clone();
                    let n = fresh.nodes.iter_mut().find(|n| n.id == node.id).unwrap();
                    n.knobs.retain(|(name, _)| name != k.name);
                    n.knobs.push((k.name.into(), value));
                    let expected = match images(&fresh, |_| Ok(())) {
                        Ok(i) => i,
                        Err(e) => {
                            eprintln!("SKIPPED {what}: a fresh program refuses it: {e}");
                            continue;
                        }
                    };
                    let got = images(&g, |p| p.set_knob(&node.id, k.name, value)).unwrap_or_else(|e| panic!("{what}: {e}"));
                    for ((o, got), (_, expected)) in got.iter().zip(&expected) {
                        let m = got.matching(expected);
                        if m != 1.0 {
                            differ.push(format!("{what}: output `{o}` matches {m}"));
                        }
                    }
                    knobs += 1;
                }
            }
        }
    }
    eprintln!("{graphs} graphs, {knobs} knob values");
    assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ.join("\n"));
    assert!(graphs >= 2 && knobs >= 1, "{graphs} graphs, {knobs} knob values");
}
