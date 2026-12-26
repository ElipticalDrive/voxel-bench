//! Structures derived from the world are kept while nothing they are made from changes, and
//! patched by what changed: the spine on the CPU (spine), with a storage taking all its changes
//! in one call (brick_map), with its walk on the GPU
//! reading the storage kept on the CPU and all on the GPU (settings placing its nodes). The world reaches the storage as a list of changes, which the
//! storage applies cell by cell. Counted by `Program::ran` (the functions a frame ran) and
//! `Program::uploaded` (bytes written from the host in a frame): a frame in which no input
//! changed runs neither the inputs nor the storage, uploads nothing, and its image is the one
//! before (the camera, writing its state, runs in every frame, and what reads it); a frame
//! changing a few cells runs the storage's update over those changes and what reads the
//! storage, and uploads no more than the changes or the words they changed; its image is the
//! one a program made anew from the patched world gives. Before, every function of the
//! schedule ran in every frame (`Program::calls`), the storage's update over an empty list of
//! changes included. With the feature `skip_unchanged` not requested by the view the steady
//! frame runs the inputs and the storage again; with writing whole (`Options::write_changed` off) the edit's
//! frame uploads more; the images are the same either way. What is kept is of the cells now held:
//! a storage lets go of those that left.
use mr_testing::unopened;
use std::{collections::BTreeMap, hash::{DefaultHasher, Hash, Hasher}, sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}}};

use mr_core::{Builds, Component, Domain, DynNode, FnDecl, BuiltStructure, InputElement, Io, Library, Need, Options, Port, Program, Read, Write, check};
use mr_parts::image::Image;

const SCREEN: [u32; 2] = [160, 100];

/// A world as cells and their materials (no entry: empty).
type World = BTreeMap<[i32; 3], u32>;

/// A program of a structure, its inputs given their first values but `world`, set per frame.
struct Run {
    p: Program,
    element: InputElement,
}

impl Run {
    /// `None` where a device of the structure cannot be opened.
    fn new(structure: &str) -> Option<Run> {
        Run::with(structure, Options::default(), true)
    }

    /// [`Run::new`] compiled with `options`, skipping what did not change requested or not.
    fn with(structure: &str, options: Options, skips: bool) -> Option<Run> {
        let g = asking(&mr_testing::structure(structure), &mr_parts::library(), skips);
        // Built code in place from the first frame: no build swapped in between frames.
        let wait = Options { builds: Builds::Wait, ..options };
        let mut p = match Program::compile_with(&g, &mr_parts::library(), wait) {
            Ok(p) => p,
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED {structure}: {e:?}");
                return None;
            }
            Err(e) => panic!("{structure}: {e:?}"),
        };
        let mut element = None;
        for (name, el, w) in mr_testing::feeder(&p.inputs()).values() {
            if name == "world.geometry" {
                element = Some(el);
            } else {
                p.set_input(&name, &el, w).unwrap();
            }
        }
        mr_parts::set_size(&mut p, SCREEN).unwrap();
        Some(Run { p, element: element.expect("a world input") })
    }

    /// One frame with `changes`: its image, the functions it ran, the bytes it uploaded.
    fn frame(&mut self, changes: &World) -> (Image, Vec<String>, usize) {
        let words = changes.iter().flat_map(|(c, &m)| [c[0] as u32, c[1] as u32, c[2] as u32, m]).collect();
        self.p.set_input("world.geometry", &self.element, words).unwrap();
        let out = self.p.next_values().unwrap();
        let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
        (image, self.p.ran(), self.p.uploaded())
    }
}

/// `g`, its views requesting that what did not change is skipped, or not.
fn asking(g: &BuiltStructure, lib: &Library, skips: bool) -> BuiltStructure {
    if skips { g.clone() } else { mr_testing::without(g, lib, SKIP) }
}

/// The feature's name.
const SKIP: &str = mr_core::compile::SKIP_UNCHANGED.name;

/// The first world's geometry the structure's world source gives (all of it, as changes).
fn first_world(structure: &str) -> World {
    let g = mr_testing::structure(structure);
    let inputs = mr_parts::inputs_of(&g);
    let (_, _, w) = mr_testing::feeder(&inputs).values().into_iter().find(|v| v.0 == "world.geometry").unwrap();
    w.as_chunks::<4>().0.iter().map(|c| ([c[0] as i32, c[1] as i32, c[2] as i32], c[3])).collect()
}

/// Three solid cells of `world` given another material.
fn few(world: &World) -> World {
    let solid: Vec<[i32; 3]> = world.iter().filter(|(_, m)| **m != 0).map(|(c, _)| *c).collect();
    let other = |c: &[i32; 3]| if world[c] == 1 { 2 } else { 1 };
    [solid[0], solid[solid.len() / 2], solid[solid.len() - 1]].iter().map(|c| (*c, other(c))).collect()
}

/// Whether no input and nothing of the storage ran.
fn kept(ran: &[String]) -> bool {
    !ran.iter().any(|c| c.ends_with(".give") || c.starts_with("store."))
}

#[test]
fn a_structure_is_kept_while_nothing_changes_and_patched_by_what_changed() {
    let _keep = mr_core::Keep::new();
    let mut shown = 0;
    for structure in ["spine", "spine store=brick_map", "spine walk.place=gpu prim.place=gpu shade.place=gpu", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"] {
        let mut world = first_world(structure);
        let Some(mut run) = Run::new(structure) else { continue };
        let calls = run.p.calls();
        let (_, first, _) = run.frame(&world);
        eprintln!("{structure}: the first frame ran {first:?}");
        let (before, _, _) = run.frame(&World::new());
        // Steady: the world's changes, the view, colours and lighting as they were.
        let (steady, ran, bytes) = run.frame(&World::new());
        eprintln!("{structure}: steady frame ran {ran:?} of {calls:?}, uploaded {bytes} bytes");
        assert!(kept(&ran), "{structure}: a frame in which nothing changed runs an input or the storage: {ran:?}");
        assert_eq!(bytes, 0, "{structure}: a frame in which nothing changed uploads nothing");
        assert_eq!(steady.matching(&before), 1.0, "{structure}: the steady frame's image changed");

        let patch = few(&world);
        let (image, ran, bytes) = run.frame(&patch);
        world.extend(patch.clone());
        eprintln!("{structure}: a frame of {} changes ran {ran:?}, uploaded {bytes} bytes", patch.len());
        let update = calls.iter().find(|c| c.ends_with(".update")).expect("a storage's update");
        assert!(ran.contains(update), "{structure}: the edit's frame runs {update}: {ran:?}");
        // The changes cross (16 bytes each), or the words they change of the state kept on
        // the CPU (a cell's material, a brick's count where one empties or fills).
        assert!(bytes <= 16 * patch.len(), "{structure}: {bytes} bytes uploaded for {} changes", patch.len());
        let Some(mut fresh) = Run::new(structure) else { return };
        let (expected, _, _) = fresh.frame(&world);
        assert_eq!(image.matching(&expected), 1.0, "{structure}: the patched image differs from a program made anew");

        // The world's changes emptied: the storage's update runs over none.
        let (after, ran, bytes) = run.frame(&World::new());
        eprintln!("{structure}: the changes emptied ran {ran:?}, uploaded {bytes} bytes");
        assert!(!ran.contains(update), "{structure}: {update} runs over no changes: {ran:?}");
        let (again, ran, bytes2) = run.frame(&World::new());
        assert!(kept(&ran) && bytes2 == 0, "{structure}: not steady again after the edit: {ran:?}, {bytes2} bytes");
        assert_eq!(again.matching(&after), 1.0, "{structure}: the image changed with nothing changed");
        assert_eq!(again.matching(&expected), 1.0, "{structure}: the kept image differs from a program made anew");
        shown += 1;
    }
    assert!(shown > 0, "no structure ran");
}

/// The steady frame's and the edit's frame's image, functions run and bytes uploaded.
type Frames = [(Image, Vec<String>, usize); 2];

/// A first frame, then a steady one and one editing a few cells, with `options`, skipping what
/// did not change requested or not.
fn steady_and_edit(structure: &str, options: Options, skips: bool) -> Option<Frames> {
    let world = first_world(structure);
    let mut run = Run::with(structure, options, skips)?;
    run.frame(&world);
    run.frame(&World::new());
    let steady = run.frame(&World::new());
    Some([steady, run.frame(&few(&world))])
}

#[test]
fn the_feature_off_and_writing_whole_give_the_same_images_and_counts_its_difference() {
    let _keep = mr_core::Keep::new();
    let (mut shown, mut more) = (0, 0);
    for structure in ["spine", "spine walk.place=gpu prim.place=gpu shade.place=gpu", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"] {
        let Some(on) = steady_and_edit(structure, Options::default(), true) else { continue };
        let whole = Options { write_changed: false, ..Options::default() };
        let (Some(all), Some(whole)) = (steady_and_edit(structure, Options::default(), false), steady_and_edit(structure, whole, true)) else { continue };
        for (k, frame) in ["steady", "edit"].iter().enumerate() {
            assert_eq!(all[k].0.matching(&on[k].0), 1.0, "{structure}: the {frame} frame's image with skipping off");
            assert_eq!(whole[k].0.matching(&on[k].0), 1.0, "{structure}: the {frame} frame's image writing whole");
        }
        let (ran, ran_all) = (on[0].1.len(), all[0].1.len());
        eprintln!("{structure}: steady frame ran {ran} functions skipping, {ran_all} not");
        assert!(kept(&on[0].1) && !kept(&all[0].1), "{structure}: skipping off runs the input and the storage: {:?}", all[0].1);
        assert!(ran_all > ran, "{structure}: skipping off runs more: {ran_all} against {ran}");
        let (bytes, bytes_whole) = (on[1].2, whole[1].2);
        eprintln!("{structure}: the edit's frame uploaded {bytes} bytes writing changed words, {bytes_whole} whole");
        assert!(bytes_whole >= bytes, "{structure}: writing whole uploads less: {bytes_whole} against {bytes}");
        more += (bytes_whole > bytes) as usize;
        shown += 1;
    }
    assert!(shown > 0, "no structure ran");
    // A structure whose world crosses to a device writes more whole (none does on the CPU only).
    assert!(more > 0 || shown == 1, "writing whole uploaded no more on any structure");
}

/// The feature set while the program runs, off, on and off again, over steady frames and edits:
/// each frame's image is that of the program never switched, off runs every function in every
/// frame, and on, its first run runs everything (over no changes, all but what runs once per
/// change) and those after what they would.
#[test]
fn the_feature_switched_while_running_changes_no_frame() {
    let _keep = mr_core::Keep::new();
    let mut shown = 0;
    for structure in ["spine", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"] {
        let world = first_world(structure);
        let (Some(mut still), Some(mut switched)) = (Run::new(structure), Run::new(structure)) else { continue };
        let g = mr_testing::structure(structure);
        let view = mr_testing::input_of(&g, "camera data");
        // A program's first run calls everything (an open function compiled into its callers is
        // no call of its own).
        let (_, calls, _) = still.frame(&world);
        switched.frame(&world);
        // Per frame, whether the feature is requested and whether cells change.
        let frames = [(true, false), (true, true), (false, false), (false, false), (false, true), (true, false), (true, false), (true, true), (false, true), (false, false), (true, true), (true, false), (true, false)];
        let (mut edit, mut before) = (few(&world), true);
        for (k, (on, edits)) in frames.into_iter().enumerate() {
            if on != before {
                switched.p.set_knob(view, SKIP, f64::from(u8::from(on))).unwrap();
            }
            let changes = if edits { edit.clone() } else { World::new() };
            if edits {
                edit.values_mut().for_each(|m| *m = if *m == 1 { 2 } else { 1 });
            }
            let (a, b) = (still.frame(&changes), switched.frame(&changes));
            assert_eq!(a.0.matching(&b.0), 1.0, "{structure}: frame {k}'s image");
            match on && before {
                true => assert_eq!(a.1, b.1, "{structure}: frame {k} runs what the one never switched does"),
                false => {
                    // On, the storage's update, once per change, has nothing to run over none.
                    let idle = |c: &String| on && !edits && c.ends_with(".update");
                    let all: Vec<_> = calls.iter().filter(|c| !idle(c)).cloned().collect();
                    assert_eq!(b.1, all, "{structure}: frame {k} runs everything");
                }
            }
            before = on;
        }
        shown += 1;
    }
    assert!(shown > 0, "no structure ran");
}

/// A node reading its view for the features it requests alone is made with them and not run
/// again when the view changes: of faces given made into triangles with textures requested, once
/// nothing runs again, a frame whose view moved (the faces and the world unchanged) runs nothing
/// of the triangles, and its triangles are the frame's before.
#[test]
fn a_view_read_for_its_features_alone_runs_nothing_again_when_it_moves() {
    assert_eq!(runs_when_the_view_moves(false), 0, "read for its features alone");
    assert_eq!(runs_when_the_view_moves(true), 2, "a planted copy whose function reads the view runs at each move");
}

/// The runs of the triangles' function over two frames moving the view, once nothing ran again
/// (`reading`: a copy of `faces_to_triangles` whose function reads the view, planted in its
/// place); the triangles of each such frame are the frame's before where none ran.
fn runs_when_the_view_moves(reading: bool) -> usize {
    let g = mr_testing::built(|s| {
        let view = s.input("camera data").named("view").field("w", 16).field("h", 16).field("textures", 1);
        let world = s.input("world").named("world");
        let faces = s.input("faces").named("faces");
        let tris = s.node("faces_to_triangles").named("tris");
        tris.read("faces", faces);
        tris.read("pictures", world);
        tris.read("view", view);
        s.output(tris.out("triangles")).named("triangles");
    });
    let mut lib = mr_parts::library();
    if reading {
        let mut c = lib.component("faces_to_triangles").unwrap();
        let view = c.inputs.iter().position(|p| p.name == "view").unwrap();
        c.functions[0].reads.push(mr_core::Read::Input { input: view, how: mr_core::Access::AtAny });
        lib.components_mut().iter_mut().find(|(n, _)| *n == "faces_to_triangles").unwrap().1 = mr_core::component_maker(move || c.clone());
    }
    let mut p = Program::compile_with(&g, &lib, Options { builds: Builds::Wait, ..Options::default() }).unwrap_or_else(|e| panic!("{e:?}"));
    for (name, el, w) in mr_testing::feeder(&p.inputs()).values() {
        p.set_input(&name, &el, w).unwrap();
    }
    let runs = |p: &Program| p.ran().iter().filter(|f| f.starts_with("tris.") || f.starts_with("faces.")).count();
    // The frames until nothing runs again (a frame of the inputs as given).
    let mut first = p.next_values().unwrap();
    let made = runs(&p);
    let mut steady = false;
    for _ in 0..8 {
        first = p.next_values().unwrap();
        if runs(&p) == 0 {
            steady = true;
            break;
        }
    }
    assert!(made > 0 && steady, "the triangles made, then nothing run again (reading: {reading})");
    let mut ran = 0;
    for x in [3.0, -7.5] {
        p.set_input_field("view", "x", x).unwrap();
        let moved = p.next_values().unwrap();
        let now = runs(&p);
        if now == 0 {
            assert_eq!(format!("{moved:?}"), format!("{first:?}"), "the triangles as before");
        }
        ran += now;
    }
    ran
}

/// `port` as the member it stands as, where it does.
fn stood(port: &Port) -> Port {
    port.standing().unwrap_or_else(|| port.clone())
}

/// Whether `port` is read as a value given whole: stored, and no list of changes.
fn whole(port: &Port) -> bool {
    let port = stood(port);
    port.stored.is_some() && port.changes.is_none()
}

/// The functions of `c` making its state of values given whole: once a run, pure, writing the
/// state alone, reading such a value and no changes. Whether one reads the state it replaces
/// is not asked, so one that stops reading it stays found.
fn builds(c: &Component) -> Vec<usize> {
    let once = |f: &FnDecl| f.domain == Domain::Once && f.pure && f.writes == [Write::State];
    let reads = |f: &FnDecl| (0..c.inputs.len()).filter(|&i| f.reads_input(i)).collect::<Vec<_>>();
    let fits = |f: &FnDecl| {
        let read = reads(f);
        once(f) && read.iter().any(|&i| whole(&c.inputs[i])) && read.iter().all(|&i| stood(&c.inputs[i]).changes.is_none())
    };
    (0..c.functions.len()).filter(|&f| fits(&c.functions[f])).collect()
}

/// Whether `c` gives other values from run to run while its inputs stand still, as it declares: a
/// function not pure, or one changing its state by what it was (it reads the state it writes) and
/// reading no changes, as one drawing a jitter anew each frame does.
fn moves(c: &Component) -> bool {
    let changes = |f: &FnDecl| (0..c.inputs.len()).any(|i| f.reads_input(i) && stood(&c.inputs[i]).changes.is_some());
    c.functions.iter().any(|f| !f.pure || f.writes_state() && f.reads.contains(&Read::State) && !changes(f))
}

/// Adds node `id` of component `name` to `g`, each of its inputs (but one `given` an output)
/// read from what stands still: a stored value from an input node, open functions from the
/// first component giving them that stands still itself ([`moves`]) and can be fed so. Refused,
/// naming the type, where an input it needs has no such maker that is not fed by changes; with
/// `changing`, an input of changes is read from an input node too.
fn fed_still(lib: &Library, g: &mut BuiltStructure, id: &str, name: &str, given: Option<(usize, &str)>, path: &[&str], changing: bool) -> Result<(), String> {
    let c = lib.component(name).expect("a component of the library");
    g.nodes.push(mr_testing::node_of(id, name));
    for (i, input) in c.inputs.iter().enumerate() {
        let port = stood(input);
        let own = format!("{id}_{}", input.name);
        let from = match given {
            Some((at, from)) if at == i => from.to_string(),
            _ if whole(input) || changing && port.changes.is_some() => {
                g.inputs.push(mr_testing::input_node(&own, &input.category_name(), &[]));
                own
            }
            _ => {
                let gives = |c: &Component| c.outputs.iter().find(|o| o.typed() == port.typed()).map(|o| o.name);
                let made = lib.components().iter().filter(|(n, _)| port.stored.is_none() && *n != name && !path.contains(n)).find_map(|(maker, make)| {
                    let make = make();
                    let out = gives(&make).filter(|_| !moves(&make))?;
                    let mut tried = g.clone();
                    fed_still(lib, &mut tried, &own, maker, None, &[path, &[name]].concat(), changing).ok()?;
                    *g = tried;
                    Some(format!("{own}.{out}"))
                });
                match made {
                    Some(from) => from,
                    None if input.need == Need::Optional => continue,
                    None => return Err(format!("its input `{}` ({}) has no maker fed by no changes", input.name, port.category_name())),
                }
            }
        };
        g.edges.push(mr_testing::link(&from, &format!("{id}.{}", input.name)));
    }
    Ok(())
}

/// The structure of node `c` of component `name` fed by what stands still, and with `changing` by
/// changes ([`fed_still`]), each output shown, an open one through the probe of its type, on the
/// device its code is for.
fn still_structure(lib: &Library, name: &str, changing: bool) -> Result<BuiltStructure, String> {
    let mut g = BuiltStructure::default();
    fed_still(lib, &mut g, "c", name, None, &[], changing)?;
    let c = lib.component(name).expect("a component of the library");
    let native: Vec<&str> = lib.apis().iter().filter(|a| a.1.facts.native).map(|a| a.0).collect();
    let mut on_device = vec![];
    for (p, port) in c.outputs.iter().enumerate() {
        let from = format!("c.{}", port.name);
        if port.stored_form().is_some() {
            mr_testing::show(&mut g, port.name, &from);
            continue;
        }
        let made = lib.made();
        let (probe, at) = check::probe_of(&made, port.typed()).ok_or_else(|| format!("its output `{}` has no probe", port.name))?;
        let id = format!("probe{p}");
        fed_still(lib, &mut g, &id, probe.name, Some((at, &from)), &[], changing)?;
        mr_testing::show(&mut g, port.name, &format!("{id}.{}", probe.component.outputs[0].name));
        if !c.functions.iter().any(|f| f.writes_output(p) && f.apis.iter().any(|a| native.contains(a))) {
            on_device.push(id);
        }
    }
    if !on_device.is_empty() {
        mr_testing::on_gpu(&mut g, |n| on_device.contains(&n.id));
    }
    Ok(g)
}

/// The functions [`builds`] finds that need the state they replace, and so run in every run:
/// `COMPONENT.FUNCTION` and why.
const NEED_THEIR_STATE: &[(&str, &str)] = &[];

/// Every component of the library making its state of a value given whole makes it once: with
/// the same inputs in three runs, the first makes it and the third does not, unless it is
/// listed with the reason it needs the state it replaces. One structure per component.
#[test]
fn a_state_made_of_a_value_given_whole_is_not_made_again_while_it_stands() {
    let _keep = mr_core::Keep::new();
    // What feeds a node may be a generator, which stands in a structure as a technique.
    let shipped = mr_parts::library();
    let lib = shipped.components().iter().fold(shipped.clone(), |lib, (name, make)| with(&lib, name, make()));
    let (mut shown, mut again, mut left) = (0, vec![], vec![]);
    for (name, make) in lib.components() {
        let c = make();
        let found = builds(&c);
        if found.is_empty() {
            continue;
        }
        let g = match still_structure(&lib, name, false) {
            Ok(g) => g,
            Err(why) => {
                // Only what cannot be fed without changes is left out: it reads open functions.
                assert!(c.inputs.iter().any(|i| i.stored_form().is_none()), "{name}: {why}");
                eprintln!("LEFT OUT {name}: {why}");
                continue;
            }
        };
        let options = Options { builds: Builds::Wait, ..Options::default() };
        let Some(mut p) = mr_testing::made(&g, &lib, options) else {
            eprintln!("SKIPPED {name}: a device it needs cannot be opened");
            continue;
        };
        mr_parts::set_size(&mut p, [16, 16]).unwrap();
        let mut runs = (0..3).map(|_| {
            p.next_values().unwrap_or_else(|e| panic!("{name}: {e}"));
            p.ran()
        });
        let (first, _, third) = (runs.next().unwrap(), runs.next().unwrap(), runs.next().unwrap());
        for f in found {
            let (function, said) = (format!("c.{}", c.functions[f].name), format!("{name}.{}", c.functions[f].name));
            assert!(first.contains(&function), "{said} did not run in the first run: {first:?}");
            let ran = third.contains(&function);
            match NEED_THEIR_STATE.iter().any(|(l, _)| *l == said) {
                true => left.push((said, ran)),
                false if ran => again.push(said),
                false => shown += 1,
            }
        }
    }
    eprintln!("{shown} made once, {} made again: {again:?}", again.len());
    assert!(again.is_empty(), "made again of the same values: {again:?}");
    let stale: Vec<_> = NEED_THEIR_STATE.iter().filter(|(l, _)| !left.iter().any(|(s, ran)| s == l && *ran)).collect();
    assert!(stale.is_empty(), "listed, but not made again: {stale:?}");
    assert!(shown > 0, "no component makes its state of a value given whole");
}

/// `lib` with `c` in the place of its component `name`. A generator belongs outside a structure:
/// its functions stand in one as a technique's.
fn with(lib: &Library, name: &str, c: Component) -> Library {
    let meta = if c.meta.contains(&("is", "generator")) { &[("is", "technique")] } else { c.meta };
    let c = Component { meta, ..c };
    let mut lib = lib.clone();
    lib.components_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = mr_core::component_maker(move || c.clone());
    lib
}

/// The functions of `c` folding changes into its state: pure, reading changes and the state it
/// writes, and giving no changes.
fn folds(c: &Component) -> Vec<usize> {
    let of_changes = |p: &Port| stood(p).changes.is_some();
    let fits = |f: &FnDecl| {
        f.pure
            && f.reads.contains(&Read::State)
            && f.writes.contains(&Write::State)
            && (0..c.inputs.len()).any(|i| f.reads_input(i) && of_changes(&c.inputs[i]))
            && !(0..c.outputs.len()).any(|o| f.writes_output(o) && of_changes(&c.outputs[o]))
    };
    (0..c.functions.len()).filter(|&f| fits(&c.functions[f])).collect()
}

/// Per frame, every output's name and words, and the functions run.
type Given = Vec<(Vec<(String, Vec<u32>)>, Vec<String>)>;

/// An input of changes: its name, its element and the words of the whole world.
type Changing = (String, InputElement, Vec<u32>);

/// `g` as a program over 16 x 16, skipping what need not run or not, its other inputs given their
/// first values, and its inputs of changes. `None` where a device it needs cannot be opened.
fn changing(lib: &Library, g: &BuiltStructure, skips: bool) -> Option<(Program, Vec<Changing>)> {
    // Nothing built: no build swapped in between frames.
    let options = Options { fuse: false, ..Options::default() };
    let mut p = mr_testing::made(&asking(g, lib, skips), lib, options)?;
    mr_parts::set_size(&mut p, [16, 16]).unwrap();
    let inputs = p.inputs();
    let of_changes = |name: &str| {
        let (_, ty) = inputs.iter().find(|(n, _)| n == name).expect("an input");
        mr_core::input::stored_type(lib, ty).unwrap().changes.is_some()
    };
    let mut changing = vec![];
    for (name, element, words) in mr_testing::feeder(&inputs).values() {
        match of_changes(&name) {
            true => changing.push((name, element, words)),
            false => p.set_input(&name, &element, words).unwrap(),
        }
    }
    assert!(!changing.is_empty(), "no input of changes: {inputs:?}");
    Some((p, changing))
}

/// What `g` gives over the whole world, three empty changes, an edit of a few cells and an empty
/// change, its other inputs still, skipping what need not run or not. `None` where a device it
/// needs cannot be opened.
fn over_changes(lib: &Library, g: &BuiltStructure, skips: bool) -> Option<Given> {
    let (mut p, changing) = changing(lib, g, skips)?;
    let edit = |world: &[u32]| {
        let cells = world.as_chunks::<4>().0.iter().map(|c| ([c[0] as i32, c[1] as i32, c[2] as i32], c[3])).collect();
        few(&cells).iter().flat_map(|(c, &m)| [c[0] as u32, c[1] as u32, c[2] as u32, m]).collect()
    };
    let frames = ["world", "none", "none", "none", "edit", "none"].map(|frame| {
        for (name, element, world) in &changing {
            let words = match frame {
                "world" => world.clone(),
                "edit" => edit(world),
                _ => vec![],
            };
            p.set_input(name, element, words).unwrap();
        }
        let out = p.next_values().unwrap_or_else(|e| panic!("{e}"));
        (out.into_iter().map(|o| (o.name, o.words.to_vec())).collect(), p.ran())
    });
    Some(frames.into())
}

/// The first frame in which skipping gives other outputs than running every function does.
fn differs(skipping: &Given, all: &Given) -> Option<usize> {
    skipping.iter().zip(all).position(|(a, b)| a.0 != b.0)
}

/// Every pure function of the library folding changes into its state gives over empty changes
/// what it gave before them, so none that counts its runs or learns from its own last output
/// states itself pure: skipped in the frames of no change and run in the others, its structure
/// gives what it gives with every function run in every frame.
#[test]
fn a_function_folding_changes_gives_the_same_not_run_over_an_empty_one() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let (mut shown, mut wrong) = (0, vec![]);
    for (name, make) in lib.components() {
        let c = make();
        let found = folds(&c);
        if found.is_empty() {
            continue;
        }
        let lib = with(&lib, name, c.clone());
        let g = still_structure(&lib, name, true).unwrap_or_else(|why| panic!("{name}: {why}"));
        let (Some(skipping), Some(all)) = (over_changes(&lib, &g, true), over_changes(&lib, &g, false)) else {
            eprintln!("SKIPPED {name}: a device it needs cannot be opened");
            continue;
        };
        if let Some(frame) = differs(&skipping, &all) {
            wrong.push(format!("{name}: other outputs in frame {frame}"));
        }
        for f in found {
            let function = format!("c.{}", c.functions[f].name);
            let ran: Vec<bool> = skipping.iter().map(|(_, ran)| ran.contains(&function)).collect();
            if ran != [true, false, false, false, true, false] {
                wrong.push(format!("{name}: `{function}` ran in the frames {ran:?}"));
            }
            shown += 1;
        }
    }
    eprintln!("{shown} functions folding changes");
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(shown > 0, "no function folds changes");
}

/// A technique asking its blocks in turn, by a count of its runs, planted as pure: it stands
/// still over empty changes, and its structure gives other blocks than running it does.
#[test]
fn a_function_counting_its_runs_planted_as_pure_is_found() {
    let _keep = mr_core::Keep::new();
    let mut lib = mr_parts::library();
    let mut c = lib.component("hole_tiles").unwrap();
    assert!(folds(&c).is_empty(), "it states that it runs regardless");
    c.functions[0].pure = true;
    assert_eq!(folds(&c), [0]);
    lib.components_mut().iter_mut().find(|(n, _)| *n == "hole_tiles").unwrap().1 = mr_core::component_maker(move || c.clone());
    let g = still_structure(&lib, "hole_tiles", true).unwrap();
    let [skipping, all] = [true, false].map(|skip| over_changes(&lib, &g, skip).expect("on the host"));
    assert!(differs(&skipping, &all).is_some(), "the same blocks, not run: {:?}", skipping[2].1);
}

/// The bytes this process's threads freed, each its own. What a node holds is what dropping it
/// frees, whatever it holds it in: counted where memory is given back, so no component says it.
/// The libraries are Rust dylibs, whose allocator is the standard library's own; it frees by the
/// C library's `free`, and that of an executable stands before the C library's.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod freed {
    use std::{cell::Cell, ffi::c_void};

    thread_local! {
        // Constant and without a destructor: reading it allocates nothing.
        static BYTES: Cell<usize> = const { Cell::new(0) };
    }

    unsafe extern "C" {
        fn __libc_free(p: *mut c_void);
        fn malloc_usable_size(p: *mut c_void) -> usize;
    }

    /// The C library's `free`, counting what it gives back.
    ///
    /// # Safety
    /// As the C library's.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn free(p: *mut c_void) {
        // SAFETY: `p` is what the caller may free: null or allocated by the C library, whose
        // other functions are its own here.
        unsafe {
            BYTES.set(BYTES.get().wrapping_add(malloc_usable_size(p)));
            __libc_free(p);
        }
    }

    /// The bytes dropping `v` frees on this thread.
    pub fn by_dropping<T>(v: T) -> usize {
        let before = BYTES.get();
        drop(v);
        BYTES.get().wrapping_sub(before)
    }
}

/// Elsewhere no memory is counted.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod freed {
    pub fn by_dropping<T>(_: T) -> usize {
        0
    }
}

/// What a [`Weighed`] node says of itself: the words of its bindings after its last call, and,
/// once its program let go of it, the node.
#[derive(Default)]
struct Scale {
    words: usize,
    node: Option<Box<dyn DynNode>>,
}

/// A node that says after each of its calls how many words its bindings hold, and leaves its
/// node to be weighed where its program drops it.
struct Weighed {
    inner: Option<Box<dyn DynNode>>,
    scale: Arc<Mutex<Scale>>,
}

impl Weighed {
    fn inner(&self) -> &dyn DynNode {
        &**self.inner.as_ref().expect("held until dropped")
    }
}

impl DynNode for Weighed {
    fn call(&mut self, function: usize, io: &mut Io) {
        self.inner.as_mut().expect("held until dropped").call(function, io);
        self.scale.lock().unwrap().words = self.inner().words().iter().map(Vec::len).sum();
    }
    fn words_version(&self) -> u64 {
        self.inner().words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.inner().words()
    }
}

impl Drop for Weighed {
    fn drop(&mut self) {
        // Not where a call failed: the test fails by that.
        if let Ok(mut scale) = self.scale.lock() {
            scale.node = self.inner.take();
        }
    }
}

/// What the node of `c`, component `name`, holds over `values` of the world's changes: the words
/// of its bindings after each, and its bytes after the last, what its program held with it
/// dropped before it. `None` where a device it needs cannot be opened.
fn weighed(lib: &Library, name: &str, c: &Component, values: &[World]) -> Option<(Vec<usize>, usize)> {
    let scale = Arc::new(Mutex::new(Scale::default()));
    let (new, said) = (c.new.clone(), scale.clone());
    let new = mr_core::node_maker(move |k| Box::new(Weighed { inner: Some(new(k)), scale: said.clone() }));
    let lib = with(lib, name, Component { new, ..c.clone() });
    let g = still_structure(&lib, name, true).unwrap_or_else(|why| panic!("{name}: {why}"));
    let (mut p, changing) = changing(&lib, &g, true)?;
    let words = values.iter().map(|value| {
        let changes: Vec<u32> = value.iter().flat_map(|(c, &m)| [c[0] as u32, c[1] as u32, c[2] as u32, m]).collect();
        for (input, element, _) in &changing {
            p.set_input(input, element, changes.clone()).unwrap();
        }
        p.next_values().unwrap_or_else(|e| panic!("{name}: {e}"));
        scale.lock().unwrap().words
    });
    let words = words.collect();
    drop(p);
    let node = scale.lock().unwrap().node.take().unwrap_or_else(|| panic!("{name}: its node outlives its program"));
    Some((words, freed::by_dropping(node)))
}

/// How many times what a node made afresh from the cells now held holds a kept one may, in words
/// of its bindings as in bytes of its own.
const LOOSE: usize = 4;

/// The cells of a window of the world moving on, one cell of it staying, and at last jumping far
/// away, and the changes between: each value the cells arriving and those departing.
fn moving_on() -> (Vec<World>, Vec<World>) {
    const SIDE: i32 = 8;
    const STEP: i32 = 7;
    // As if at random: a regular world shares its parts at one place of a storage's cubes and
    // not at another, and what it takes would say where it lies.
    let material = |c: [i32; 3]| {
        let mut hasher = DefaultHasher::new();
        c.hash(&mut hasher);
        1 + (hasher.finish() % 4) as u32
    };
    let window = |at: i32| -> World {
        let cells = (0..SIDE * SIDE * SIDE).map(|k| [k % SIDE, k / SIDE % SIDE, k / SIDE / SIDE].map(|v| at + v));
        cells.map(|c| (c, material(c))).collect()
    };
    let mut windows: Vec<World> = (-8..8).map(|k| window(k * STEP)).collect();
    windows.push(window(1000));
    let mut values = vec![windows[0].clone()];
    values.extend(windows.windows(2).map(|w| {
        let gone = w[0].keys().filter(|c| !w[1].contains_key(*c)).map(|&c| (c, 0));
        let come = w[1].iter().filter(|c| !w[0].contains_key(c.0)).map(|(&c, &m)| (c, m));
        gone.chain(come).collect()
    }));
    (windows, values)
}

/// Whether component `c`, `name`, keeps state changes reach: a function of it writes its state,
/// and it reads changes itself or, through open functions, what does ([`still_structure`]).
fn keeps_changes(lib: &Library, name: &str, c: &Component) -> bool {
    let reads = |c: &Component| c.inputs.iter().any(|i| stood(i).changes.is_some());
    c.functions.iter().any(FnDecl::writes_state) && {
        let g = still_structure(lib, name, true).unwrap_or_else(|why| panic!("{name}: {why}"));
        g.nodes.iter().any(|n| reads(&lib.component(&n.component).expect("a component of the library")))
    }
}

/// What component `c`, `name`, holds over the moving window ([`moving_on`]) that departed cells
/// alone ask for: each value after which its words, and each end of the walk (before the jump
/// and after it) where its bytes, are over [`LOOSE`] times those of a node given only the cells
/// now held. With the most times it held of each. `None` where a device it needs cannot be opened.
fn departed_held(lib: &Library, name: &str, c: &Component) -> Option<(Vec<String>, [f64; 2])> {
    let (windows, values) = moving_on();
    let (mut wrong, mut most) = (vec![], [0.0f64; 2]);
    let mut hold = |k: usize, unit: usize, kept: usize, afresh: usize| {
        most[unit] = most[unit].max(kept as f64 / afresh.max(1) as f64);
        if kept > LOOSE * afresh {
            wrong.push(format!("{name}, value {k}: {kept} {}, afresh {afresh}", ["words", "bytes"][unit]));
        }
    };
    let (words, jumped) = weighed(lib, name, c, &values)?;
    let (_, walked) = weighed(lib, name, c, &values[..values.len() - 1])?;
    for (k, (&words, cells)) in words.iter().zip(&windows).enumerate() {
        let (afresh, bytes) = weighed(lib, name, c, std::slice::from_ref(cells))?;
        hold(k, 0, words, afresh[0]);
        match windows.len() - k {
            1 => hold(k, 1, jumped, bytes),
            2 => hold(k, 1, walked, bytes),
            _ => {}
        }
    }
    Some((wrong, most))
}

/// Every component keeping state changes reach ([`keeps_changes`]) holds what the cells now held
/// ask for, not what every cell it ever held did ([`departed_held`]).
#[test]
fn a_storage_lets_go_of_the_cells_that_left() {
    // The components side by side: each is weighed on the thread its programs run on.
    const THREADS: usize = 8;
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let judged = |(name, make): &(&'static str, mr_core::MakeComponent)| {
        let c = make();
        if !keeps_changes(&lib, name, &c) {
            return None;
        }
        let Some((held, [words, bytes])) = departed_held(&lib, name, &c) else {
            eprintln!("SKIPPED {name}: a device it needs cannot be opened");
            return None;
        };
        eprintln!("{name}: at most {words:.2} times the words, {bytes:.2} times the bytes");
        Some(held)
    };
    let next = AtomicUsize::new(0);
    let held: Vec<Vec<String>> = std::thread::scope(|s| {
        let work = || {
            let _keep = mr_core::Keep::new();
            std::iter::from_fn(|| lib.components().get(next.fetch_add(1, Ordering::Relaxed))).filter_map(judged).collect::<Vec<_>>()
        };
        let threads: Vec<_> = (0..THREADS).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().expect("the components of a thread")).collect()
    });
    eprintln!("{} components compared", held.len());
    let wrong = held.concat();
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(!held.is_empty(), "no component keeps state of changes");
}

/// A node that lets go of nothing: each call it holds the room of one window's cells more.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
struct Hoards {
    inner: Box<dyn DynNode>,
    ever: Vec<Vec<[u32; 4]>>,
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
impl DynNode for Hoards {
    fn call(&mut self, function: usize, io: &mut Io) {
        self.ever.push(vec![[0; 4]; 512]);
        self.inner.call(function, io);
    }
}

/// A component giving no words, planted to hold more with every change, is found by its bytes.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn a_node_holding_more_with_every_change_is_found() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let c = lib.component("box_list").unwrap();
    assert!(keeps_changes(&lib, "box_list", &c));
    let of = c.new.clone();
    let new = mr_core::node_maker(move |k| Box::new(Hoards { inner: of(k), ever: vec![] }));
    let (wrong, [words, bytes]) = departed_held(&lib, "box_list", &Component { new, ..c }).expect("on the host");
    assert_eq!(words, 0.0, "it gives no words");
    assert_eq!(wrong.len(), 2, "after the walk and after the jump, {bytes} times the bytes: {wrong:#?}");
}
