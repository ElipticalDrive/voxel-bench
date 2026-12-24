//! Structures derived from the world are kept while nothing they are made from changes, and
//! patched by what changed: the spine on the CPU (spine), with its walk on the GPU
//! reading the storage kept on the CPU and all on the GPU (settings placing its nodes). The world reaches the storage as a list of changes, which the
//! storage applies cell by cell. Counted by `Program::ran` (the functions a frame ran) and
//! `Program::uploaded` (bytes written from the host in a frame): a frame in which no input
//! changed runs neither the inputs nor the storage, uploads nothing, and its image is the one
//! before (the camera, writing its state, runs in every frame, and what reads it); a frame
//! changing a few cells runs the storage's update over those changes and what reads the
//! storage, and uploads no more than the changes or the words they changed; its image is the
//! one a program made anew from the patched world gives. Before, every function of the
//! schedule ran in every frame (`Program::calls`), the storage's update over an empty list of
//! changes included. With skipping off (`Options::skip_unchanged`) the steady frame runs the
//! inputs and the storage again; with writing whole (`Options::write_changed` off) the edit's
//! frame uploads more; the images are the same either way.
use mr_testing::unopened;
use std::collections::BTreeMap;

use mr_core::{Builds, InputElement, Options, Program};
use mr_parts::image::Image;

const SCREEN: [u32; 2] = [160, 100];

/// A world as cells and their materials (no entry: empty).
type World = BTreeMap<[i32; 3], u32>;

/// A program of a graph, its inputs given their first values but `world`, set per frame.
struct Run {
    p: Program,
    element: InputElement,
}

impl Run {
    /// `None` where a device of the graph cannot be opened.
    fn new(graph: &str) -> Option<Run> {
        Run::with(graph, Options::default())
    }

    /// [`Run::new`] compiled with `options`.
    fn with(graph: &str, options: Options) -> Option<Run> {
        let g = mr_testing::graph(graph);
        // Built code in place from the first frame: no build swapped in between frames.
        let wait = Options { builds: Builds::Wait, ..options };
        let mut p = match Program::compile_with(&g, &mr_parts::library(), wait) {
            Ok(p) => p,
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED {graph}: {e:?}");
                return None;
            }
            Err(e) => panic!("{graph}: {e:?}"),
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

/// The first world's geometry the graph's world source gives (all of it, as changes).
fn first_world(graph: &str) -> World {
    let g = mr_testing::graph(graph);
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
    for graph in ["spine", "spine walk.place=gpu prim.place=gpu shade.place=gpu", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"] {
        let mut world = first_world(graph);
        let Some(mut run) = Run::new(graph) else { continue };
        let calls = run.p.calls();
        let (_, first, _) = run.frame(&world);
        eprintln!("{graph}: the first frame ran {first:?}");
        let (before, _, _) = run.frame(&World::new());
        // Steady: the world's changes, the view, colours and lighting as they were.
        let (steady, ran, bytes) = run.frame(&World::new());
        eprintln!("{graph}: steady frame ran {ran:?} of {calls:?}, uploaded {bytes} bytes");
        assert!(kept(&ran), "{graph}: a frame in which nothing changed runs an input or the storage: {ran:?}");
        assert_eq!(bytes, 0, "{graph}: a frame in which nothing changed uploads nothing");
        assert_eq!(steady.matching(&before), 1.0, "{graph}: the steady frame's image changed");

        let patch = few(&world);
        let (image, ran, bytes) = run.frame(&patch);
        world.extend(patch.clone());
        eprintln!("{graph}: a frame of {} changes ran {ran:?}, uploaded {bytes} bytes", patch.len());
        let update = calls.iter().find(|c| c.ends_with(".update")).expect("a storage's update");
        assert!(ran.contains(update), "{graph}: the edit's frame runs {update}: {ran:?}");
        // The changes cross (16 bytes each), or the words they change of the state kept on
        // the CPU (a cell's material, a brick's count where one empties or fills).
        assert!(bytes <= 16 * patch.len(), "{graph}: {bytes} bytes uploaded for {} changes", patch.len());
        let Some(mut fresh) = Run::new(graph) else { return };
        let (expected, _, _) = fresh.frame(&world);
        assert_eq!(image.matching(&expected), 1.0, "{graph}: the patched image differs from a program made anew");

        // The world's changes emptied: the storage's update runs over none.
        let (after, ran, bytes) = run.frame(&World::new());
        eprintln!("{graph}: the changes emptied ran {ran:?}, uploaded {bytes} bytes");
        assert!(!ran.contains(update), "{graph}: {update} runs over no changes: {ran:?}");
        let (again, ran, bytes2) = run.frame(&World::new());
        assert!(kept(&ran) && bytes2 == 0, "{graph}: not steady again after the edit: {ran:?}, {bytes2} bytes");
        assert_eq!(again.matching(&after), 1.0, "{graph}: the image changed with nothing changed");
        assert_eq!(again.matching(&expected), 1.0, "{graph}: the kept image differs from a program made anew");
        shown += 1;
    }
    assert!(shown > 0, "no graph ran");
}

/// The steady frame's and the edit's frame's image, functions run and bytes uploaded.
type Frames = [(Image, Vec<String>, usize); 2];

/// A first frame, then a steady one and one editing a few cells, with `options`.
fn steady_and_edit(graph: &str, options: Options) -> Option<Frames> {
    let world = first_world(graph);
    let mut run = Run::with(graph, options)?;
    run.frame(&world);
    run.frame(&World::new());
    let steady = run.frame(&World::new());
    Some([steady, run.frame(&few(&world))])
}

#[test]
fn each_option_off_gives_the_same_images_and_counts_its_difference() {
    let _keep = mr_core::Keep::new();
    let (mut shown, mut more) = (0, 0);
    for graph in ["spine", "spine walk.place=gpu prim.place=gpu shade.place=gpu", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"] {
        let Some(on) = steady_and_edit(graph, Options::default()) else { continue };
        let run_all = Options { skip_unchanged: false, ..Options::default() };
        let whole = Options { write_changed: false, ..Options::default() };
        let (Some(all), Some(whole)) = (steady_and_edit(graph, run_all), steady_and_edit(graph, whole)) else { continue };
        for (k, frame) in ["steady", "edit"].iter().enumerate() {
            assert_eq!(all[k].0.matching(&on[k].0), 1.0, "{graph}: the {frame} frame's image with skipping off");
            assert_eq!(whole[k].0.matching(&on[k].0), 1.0, "{graph}: the {frame} frame's image writing whole");
        }
        let (ran, ran_all) = (on[0].1.len(), all[0].1.len());
        eprintln!("{graph}: steady frame ran {ran} functions skipping, {ran_all} not");
        assert!(kept(&on[0].1) && !kept(&all[0].1), "{graph}: skipping off runs the input and the storage: {:?}", all[0].1);
        assert!(ran_all > ran, "{graph}: skipping off runs more: {ran_all} against {ran}");
        let (bytes, bytes_whole) = (on[1].2, whole[1].2);
        eprintln!("{graph}: the edit's frame uploaded {bytes} bytes writing changed words, {bytes_whole} whole");
        assert!(bytes_whole >= bytes, "{graph}: writing whole uploads less: {bytes_whole} against {bytes}");
        more += (bytes_whole > bytes) as usize;
        shown += 1;
    }
    assert!(shown > 0, "no graph ran");
    // A graph whose world crosses to a device writes more whole (none does on the CPU only).
    assert!(more > 0 || shown == 1, "writing whole uploaded no more on any graph");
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
