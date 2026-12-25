//! Words crossing from the host to a device are given only where they changed since last sent:
//! the spine with its walk, primary rays and shading on the GPU keeps its storage on the CPU, its open functions compiled into the walk on
//! the GPU with its state, so a patch of the world changes a few of the words the GPU holds;
//! its inputs (view, colours, lighting) and the camera made from the view on the CPU cross to
//! the GPU each frame. Counted by `Program::uploaded` (bytes written from the host in a frame):
//! a frame in which no value changed uploads nothing; each frame's image equals that of a
//! program made anew from the same world and inputs.
use mr_testing::unopened;
use std::collections::BTreeMap;

use mr_core::{Builds, InputElement, Options, Program};
use mr_parts::image::Image;

const RENDERER: &str = "spine walk.place=gpu prim.place=gpu shade.place=gpu";
const SCREEN: [u32; 2] = [160, 100];

/// A world as cells and their materials (no entry: empty).
type World = BTreeMap<[i32; 3], u32>;

/// `changes` in the stored form of world changes.
fn words(changes: &World) -> Vec<u32> {
    changes.iter().flat_map(|(c, &m)| [c[0] as u32, c[1] as u32, c[2] as u32, m]).collect()
}

/// A program of the structure, its inputs given their first values but `world`, given as set
/// here; `None` where the GPU cannot be opened.
struct Run {
    p: Program,
    element: InputElement,
    /// The other inputs: name, element and the words given.
    inputs: Vec<(String, InputElement, Vec<u32>)>,
}

impl Run {
    fn new(world: &World) -> Option<Run> {
        Run::with(world, &[])
    }

    /// A program as [`Run::new`] makes it, the inputs named in `given` given those words.
    fn with(world: &World, given: &[(&str, Vec<u32>)]) -> Option<Run> {
        let g = mr_testing::structure(RENDERER);
        // Built code in place from the first frame: no build swapped in between frames.
        let wait = Options { builds: Builds::Wait, ..Options::default() };
        let mut p = match Program::compile_with(&g, &mr_parts::library(), wait) {
            Ok(p) => p,
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED: {e:?}");
                return None;
            }
            Err(e) => panic!("{e:?}"),
        };
        let mut element = None;
        let mut inputs = vec![];
        for (name, el, w) in mr_testing::feeder(&p.inputs()).values() {
            if name == "world.geometry" {
                element = Some(el);
            } else {
                let w = given.iter().find(|g| g.0 == name).map_or(w, |g| g.1.clone());
                p.set_input(&name, &el, w.clone()).unwrap();
                inputs.push((name, el, w));
            }
        }
        mr_parts::set_size(&mut p, SCREEN).unwrap();
        let mut run = Run { p, element: element.expect("a world input"), inputs };
        run.set(world);
        Some(run)
    }

    /// Gives `changes` as the next frame's world changes.
    fn set(&mut self, changes: &World) {
        self.p.set_input("world.geometry", &self.element, words(changes)).unwrap();
    }

    /// The words input `name` was last given.
    fn input(&self, name: &str) -> Vec<u32> {
        self.inputs.iter().find(|i| i.0 == name).unwrap().2.clone()
    }

    /// Gives input `name` the words `w` for the next frame.
    fn give(&mut self, name: &str, w: Vec<u32>) {
        let k = self.inputs.iter().position(|i| i.0 == name).unwrap();
        self.p.set_input(name, &self.inputs[k].1, w.clone()).unwrap();
        self.inputs[k].2 = w;
    }

    /// One frame with `changes`: its image and the bytes it uploaded.
    fn frame(&mut self, changes: &World) -> (Image, usize) {
        self.set(changes);
        let out = self.p.next_values().unwrap();
        let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
        (image, self.p.uploaded())
    }
}

/// The first world's geometry the structure's world source gives (all of it, as changes).
fn first_world() -> World {
    let g = mr_testing::structure(RENDERER);
    let inputs = mr_parts::inputs_of(&g);
    let (_, _, w) = mr_testing::feeder(&inputs).values().into_iter().find(|v| v.0 == "world.geometry").unwrap();
    w.as_chunks::<4>().0.iter().map(|c| ([c[0] as i32, c[1] as i32, c[2] as i32], c[3])).collect()
}

/// The box of the solid cells: lowest and highest cell.
fn bounds(w: &World) -> ([i32; 3], [i32; 3]) {
    let solid = || w.iter().filter(|(_, m)| **m != 0).map(|(c, _)| *c);
    let lo = solid().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i]))).unwrap();
    let hi = solid().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i]))).unwrap();
    (lo, hi)
}

/// What a patch's frame may upload of the state.
enum Want {
    /// At most these bytes.
    AtMost(usize),
    /// Its bindings changing size whole, the cells' of these bytes among them; no more than a
    /// program made anew uploads.
    Whole(usize),
}

/// The patches, in order (each of the world as the ones before left it), each with what its
/// frame may upload of the state.
fn patches(world: &World) -> Vec<(&'static str, World, Want)> {
    let (lo, hi) = bounds(world);
    let other = |m: u32| if m == 1 { 2 } else { 1 };
    let at = |c: [i32; 3], w: &World| (c, other(*w.get(&c).unwrap_or(&0)));
    let solid: Vec<[i32; 3]> = world.iter().filter(|(_, m)| **m != 0).map(|(c, _)| *c).collect();
    let few: World = [solid[0], solid[solid.len() / 2], solid[solid.len() - 1]].into_iter().map(|c| at(c, world)).collect();
    let nothing: World = world.clone();
    let mut everything = World::new();
    for z in lo[2]..=hi[2] {
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                everything.insert([x, y, z], 3);
            }
        }
    }
    // The last cell of the box: the last word of the cells.
    let end: World = [at(hi, &everything)].into_iter().collect();
    let beyond: World = [([hi[0] + 1, hi[1], hi[2]], 1)].into_iter().collect();
    vec![
        ("cells set as they are", nothing, Want::AtMost(0)),
        // Three cells, a word each (and the count of a brick where one empties or fills).
        ("a few cells", few, Want::AtMost(4 * 6)),
        ("every cell of the box", everything, Want::AtMost(usize::MAX)),
        ("the box's last cell", end, Want::AtMost(4 * 2)),
        ("a cell past the box", beyond, Want::Whole(4 * ((hi[0] + 2 - lo[0]) * (hi[1] + 1 - lo[1]) * (hi[2] + 1 - lo[2])) as usize)),
    ]
}

/// Each patch's frame uploads no more of the state than the words it changed, and its image is
/// the one a program made anew from the patched world gives in its first frame.
#[test]
fn a_patched_state_uploads_only_the_words_that_changed() {
    let _keep = mr_core::Keep::new();
    let mut world = first_world();
    let Some(mut run) = Run::new(&world) else { return };
    let (_, first) = run.frame(&world);
    let (_, second) = run.frame(&World::new());
    let (_, idle) = run.frame(&World::new());
    eprintln!("first frame {first} bytes, the second {second}, then {idle}");
    assert!(first > 1000, "the state's full upload is counted: {first} bytes");
    assert_eq!((second, idle), (0, 0), "frames in which no value changed upload nothing");
    for (what, patch, want) in patches(&world) {
        let (image, bytes) = run.frame(&patch);
        let sent = bytes - idle;
        world.extend(patch.iter().map(|(c, m)| (*c, *m)));
        let Some(mut fresh) = Run::new(&world) else { return };
        let (expected, whole) = fresh.frame(&world);
        let (_, fresh_second) = fresh.frame(&World::new());
        let full = whole - fresh_second;
        eprintln!("{what}: {sent} bytes of the first frame's {full}");
        assert_eq!(image.matching(&expected), 1.0, "{what}: the image differs from a program made anew");
        match want {
            Want::AtMost(most) => assert!(sent <= most.min(full), "{what}: {sent} bytes uploaded, at most {} wanted", most.min(full)),
            Want::Whole(cells) => assert!(
                (cells..=full).contains(&sent),
                "{what}: {sent} bytes uploaded, the cells ({cells} bytes) changing size wanted whole, no more than {full}"
            ),
        }
        let (_, again) = run.frame(&World::new());
        assert_eq!(again, idle, "{what}: a frame changing nothing uploads no state");
    }
}

/// An input changed in some words uploads those words; one changing size is uploaded whole;
/// each frame's image is the one a program made anew with those inputs gives in its first frame.
#[test]
fn inputs_crossing_to_a_device_upload_only_the_words_that_changed() {
    let _keep = mr_core::Keep::new();
    let world = first_world();
    let Some(mut run) = Run::new(&world) else { return };
    run.frame(&world);
    let colours = run.input("world.materials.colours");
    let lighting = run.input("world.lighting.sky");
    assert!(colours.len() >= 6 && lighting.len() >= 3, "materials and a sky to change");
    let brighter = |w: u32| (f32::from_bits(w) * 0.5 + 0.1).to_bits();
    let mut one_colour = colours.clone();
    one_colour[4] = brighter(one_colour[4]);
    let mut sky = lighting.clone();
    sky[0] = brighter(sky[0]);
    let mut more = one_colour.clone();
    more.extend_from_slice(&one_colour[3..6]);
    // Name, words given, bytes the frame uploads (each case leaving its words in place); one
    // changing size uploads its words whole and its count of elements.
    let cases: Vec<(&str, Vec<u32>, usize)> = vec![
        ("world.materials.colours", colours.clone(), 0),
        ("world.materials.colours", one_colour.clone(), 4),
        ("world.lighting.sky", sky.clone(), 4),
        ("world.materials.colours", more.clone(), 4 * more.len() + 4),
        ("world.materials.colours", one_colour.clone(), 4 * one_colour.len() + 4),
    ];
    for (name, words, want) in cases {
        run.give(name, words.clone());
        let (image, bytes) = run.frame(&World::new());
        let (colours, sky) = ("world.materials.colours", "world.lighting.sky");
        let given = [(colours, run.input(colours)), (sky, run.input(sky))];
        let Some(mut fresh) = Run::with(&world, &given) else { return };
        let (expected, _) = fresh.frame(&world);
        eprintln!("{name} of {} words: {bytes} bytes", words.len());
        assert_eq!(image.matching(&expected), 1.0, "{name}: the image differs from a program made anew");
        assert_eq!(bytes, want, "{name} of {} words: {bytes} bytes uploaded, {want} wanted", words.len());
        let (_, again) = run.frame(&World::new());
        assert_eq!(again, 0, "{name}: a frame changing nothing uploads nothing");
    }
}

/// Every API of the library holding words writes into a buffer in place, ordered with the
/// work around it: a copy made before the write keeps the old words, the buffer read after it
/// holds the new ones. A back end answering `false` (the default) would upload every changed
/// value whole. On the first slot it reaches: its code is the same on each.
#[test]
fn every_api_holding_words_writes_in_place() {
    let library = mr_parts::library();
    let apis = library.apis().iter().filter(|(_, d)| !d.facts.native);
    let mut written = 0;
    for (name, decl) in apis {
        if let Some(reach) = (decl.reaches)().first() {
            let backend = match (decl.open)(reach.device) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("SKIPPED {name} on {}: {e}", reach.device);
                    continue;
                }
            };
            let old: Vec<u32> = (0..64).collect();
            let buf = backend.upload(&old);
            let before = backend.copy(&buf, old.len(), None);
            let mut new = old.clone();
            new[3..5].copy_from_slice(&[100, 101]);
            new[63] = 102;
            let wrote = backend.write(&buf, 3, &new[3..5]) && backend.write(&buf, 63, &new[63..]);
            assert!(wrote, "{name} on {}: cannot write in place", reach.device);
            assert_eq!(backend.download(&before, old.len(), None), old, "{name}: a copy made before the write changed");
            assert_eq!(backend.download(&buf, new.len(), None), new, "{name}: the words written are not there");
            written += 1;
        }
    }
    eprintln!("{written} back ends written in place");
}

/// One of 100 copies of a mesh of 5000 triangles moved, the query through its tree on the GPU: the
/// frame uploads no more than the copies' placings and the tree over them, nothing of the mesh,
/// and its image is the one a program made anew gives.
#[test]
fn a_copy_moved_uploads_none_of_its_mesh() {
    let _keep = mr_core::Keep::new();
    let mut g = mr_testing::structure("mesh");
    g.nodes.iter_mut().find(|n| n.id == "tris").expect("the query").component = "triangle_bvh".into();
    g.inputs.push(mr_testing::input_node("copies", "instances", &[]));
    g.edges.push(mr_testing::link("copies", "tris.instances"));
    mr_testing::on_gpu(&mut g, |n| ["prim", "shade"].contains(&n.id.as_str()));
    // Small triangles over a ball of radius 1/2.
    let mut s = 7u64;
    let mut mesh = vec![];
    for _ in 0..5000 {
        let mut near = |by: f32| [0; 3].map(|_| (mr_seeded::unit(&mut s) - 0.5) * by);
        let at = near(1.0);
        for _ in 0..3 {
            let by = near(0.1);
            mesh.extend([0, 1, 2].map(|a| (at[a] + by[a]).to_bits()));
        }
        mesh.push(1);
    }
    // Ten by ten, two cells apart; the one moved in the middle of the view.
    let copies = |moved: f32| -> Vec<u32> {
        let at = |k: usize| [2.0 * (k % 10) as f32, if k == 88 { 9.0 + moved } else { 9.0 }, 2.0 * (k / 10) as f32];
        let rows = |k| [0, 1, 2].map(|r| [0, 1, 2, 3].map(|c| if c == 3 { at(k)[r] } else { f32::from(u8::from(c == r)) }));
        (0..100).flat_map(rows).flatten().map(f32::to_bits).collect()
    };
    let program = || match Program::compile_with(&g, &mr_parts::library(), Options { builds: Builds::Wait, ..Options::default() }) {
        Ok(p) => Some(mr_testing::fed(p)),
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    };
    let frame = |p: &mut mr_parts::Fed, given: &[(&str, &[u32])]| {
        for (name, words) in given {
            let element = p.input_element(name).unwrap().clone();
            p.set_input(name, &element, words.to_vec()).unwrap();
        }
        mr_parts::set_size(p, SCREEN).unwrap();
        let out = p.frame().unwrap();
        let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
        (image, p.uploaded())
    };
    let Some(mut p) = program() else { return };
    let (before, first) = frame(&mut p, &[("mesh", &mesh), ("copies", &copies(0.0))]);
    let (_, idle) = frame(&mut p, &[]);
    let (after, bytes) = frame(&mut p, &[("copies", &copies(1.5))]);
    let Some(mut fresh) = program() else { return };
    let (expected, _) = frame(&mut fresh, &[("mesh", &mesh), ("copies", &copies(1.5))]);
    eprintln!("first frame {first} bytes, one changing nothing {idle}, a copy moved {bytes}");
    assert_eq!(after.matching(&expected), 1.0, "the image differs from a program made anew");
    assert!(after.matching(&before) < 1.0, "the copy moved shows");
    // Twelve words a copy; of the tree less than two nodes a copy, eight words each, and an index.
    let most = 4 * 100 * (12 + 2 * 8 + 1);
    assert!(first > 4 * mesh.len() && idle == 0, "the first frame uploads the mesh, one changing nothing nothing");
    assert!(bytes > 0 && bytes <= most, "{bytes} bytes uploaded, at most {most} wanted");
}
