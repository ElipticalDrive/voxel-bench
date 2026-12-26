//! The parts of a hit that follow from what every hit holds (where the ray leaves what it hit,
//! from its cell and the ray), given by the ray query's type where a walk does not give them:
//! every walk of the library not giving the exit, over cells, volumes or boxes, sees through the
//! panes of the world letting light through, the same with its rays on the CPU and on the GPU,
//! whose code for the part is another (the exit itself is held to answers worked by hand beside
//! the type); and a program not asking for the part holds no code of it, the one asking holds the type's.
use mr_core::structure::{Input, Node, Structure};
use mr_core::{Builds, BuiltStructure, Library, Options, check::Compared, compile::StoredOutput};
use mr_testing::{built, frame_stored, placed, recorded, rounding_bound};

/// The program showing transparency, whose walk of cells each walk stands in for.
const THROUGH: &str = "spine-transparency";

/// The world of panes the programs are fed, by its use of transparency.
fn panes() -> &'static str {
    let using = mr_parts::worlds().into_iter().find(|w| w.1.features(w.1.small).contains("transparency"));
    using.expect("a world using transparency").0
}

const SIZE: [u32; 2] = [48, 32];
const FRAMES: usize = 2;

/// What a walk reads on the input named: the world's changes, or what a store makes of them.
#[derive(Clone, Copy, Debug)]
enum Reads {
    Changes(&'static str),
    /// The store, its input, its output, the walk's input.
    Made(&'static str, &'static str, &'static str, &'static str),
}

/// The library's walks not giving the exit themselves: every component (no generator) giving a
/// ray query on `query` whose one input it needs is the world's changes or a structure some
/// component makes of the changes alone (a volume, boxes, heights), the first by name making
/// it; and what it reads.
fn walks() -> Vec<(&'static str, Reads, mr_core::Component)> {
    let lib = mr_parts::library();
    let g = mr_testing::structure(THROUGH);
    let walk = g.nodes.iter().find(|n| n.id == "cells").expect("the walk of cells");
    let walk = lib.component(&walk.component).expect("its component");
    let (query, changes) = (walk.outputs[0].ty, walk.inputs[0].ty);
    let made = |c: &mr_core::Component| mr_core::meta::meaning(&lib, c) != Some(mr_core::Meaning::Generator);
    let mut all: Vec<(&'static str, mr_core::Component)> = lib.components().iter().filter_map(|(n, _)| Some((*n, lib.component(n)?))).filter(|(_, c)| made(c)).collect();
    all.sort_by_key(|(n, _)| *n);
    // The one input a component needs.
    let needed = |c: &mr_core::Component| {
        let mut needed = c.inputs.iter().filter(|i| i.need == mr_core::Need::Always);
        needed.next().filter(|_| needed.next().is_none()).map(|i| (i.name, i.ty))
    };
    let reads = |(input, ty): (&'static str, std::any::TypeId)| {
        if ty == changes {
            return Some(Reads::Changes(input));
        }
        all.iter().find_map(|(store, c)| {
            let (from, _) = needed(c).filter(|n| n.1 == changes)?;
            let out = c.outputs.iter().find(|o| o.ty == ty)?;
            Some(Reads::Made(store, from, out.name, input))
        })
    };
    let gives = |c: &mr_core::Component| c.outputs.iter().any(|o| o.name == "query" && o.ty == query && !o.gives.contains(&"exit") && o.carries.is_empty());
    let walks = all.iter().filter(|(_, c)| gives(c));
    walks.filter_map(|(n, c)| Some((*n, reads(needed(c)?)?, c.clone()))).collect()
}

/// Whether component `c` states code for API `api`.
fn has(c: &mr_core::Component, api: &str) -> bool {
    c.code.iter().any(|(a, _)| *a == api)
}

/// The walk `walk` (reading as `reads`) fed from `world`, its query on `query`.
fn walk_of<'s>(s: &'s Structure, walk: &str, reads: Reads, world: Input<'s>) -> Node<'s> {
    let w = s.node(walk).named("cells");
    match reads {
        Reads::Changes(input) => w.read(input, world),
        Reads::Made(store, from, out, input) => {
            let st = s.node(store).named("store");
            st.read(from, world);
            w.read(input, st.out(out))
        }
    };
    w
}

/// [`THROUGH`] with `walk` as its walk of cells, asked by the shading on the CPU and by the
/// rays there or, when `gpu`, on the GPU (an open function runs in its caller).
fn through(walk: &str, reads: Reads, gpu: bool, transparency: bool) -> BuiltStructure {
    built(|s| {
        let view = s.input("camera data").named("view").field("w", f64::from(SIZE[0])).field("h", f64::from(SIZE[1])).field("textures", 1);
        let view = view.field("lighting", 1).field("transparency", if transparency { 1 } else { 0 });
        let world = s.input("world").named("world");
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let cam = s.node("pinhole_camera").named("cam");
        let cells = walk_of(s, walk, reads, world);
        let rays = placed(s.node("primary").named("rays"), unit);
        let shade = s.node("lit_shade").named("shade");
        cam.read("view", view);
        rays.read("camera", cam.out("camera"));
        rays.read("query", cells.out("query"));
        rays.read("view", view);
        shade.read("hits", rays.out("hits"));
        for part in ["materials", "sky", "lights", "pictures", "transmission"] {
            shade.read(part, world);
        }
        shade.read("camera", cam.out("camera"));
        shade.read("query", cells.out("query"));
        shade.read("view", view);
        let share = mr_testing::shared(s, "light_rays", None, view, world, [cam, cells, rays, shade]);
        for part in ["pictures", "transmission"] {
            share.read(part, world);
        }
        s.output(shade.out("colour")).named("image");
    })
}

/// The outputs of [`FRAMES`] frames of `g` fed `world`; `None` where its devices do not open.
fn frames(g: &BuiltStructure, lib: &Library, world: &str) -> Option<Vec<Vec<StoredOutput>>> {
    let program = mr_testing::made(g, lib, Options { builds: Builds::Wait, ..Options::default() })?;
    let mut fed = mr_parts::Fed::with(program, world).unwrap_or_else(|e| panic!("{e}"));
    Some((0..FRAMES).map(|_| frame_stored(&mut fed, SIZE).unwrap_or_else(|f| panic!("{f}"))).collect())
}

/// Every walk of the library not giving the exit itself, whatever it reads made of the
/// world's changes, sees through the panes, and its frames with its rays on the GPU (where it has
/// code there) are its own on the CPU, within the rounding its components state; one lossy by design
/// is not held to that.
#[test]
fn a_walk_that_never_heard_of_exit_sees_through_the_panes_the_same_on_both() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let world = panes();
    let walks = walks();
    let said = mr_core::check::each_at_once(&walks, |(name, reads, c)| {
        if !has(c, "scalar") {
            println!("{name}: no scalar code, the shading's query not made of it");
            return (0, vec![]);
        }
        let of = |gpu, on| frames(&through(name, *reads, gpu, on), &lib, world);
        let here = of(false, true).expect("on the CPU");
        let mut failed = vec![];
        if of(false, false).expect("on the CPU")[0][0].1 == here[0][0].1 {
            failed.push(format!("{name}: the panes let nothing through"));
        }
        let there = if has(c, "wgsl") && c.loss != mr_core::Loss::Design { of(true, true) } else { None };
        let steps = rounding_bound(&lib, &through(name, *reads, true, true));
        for (f, (got, want)) in there.iter().flatten().zip(&here).enumerate() {
            let mut c = Compared::new(&want[0].0, &want[0].2);
            c.add(&got[0].1, &want[0].1);
            if c.beyond(steps).next().is_some() || (steps == 0 && c.equal < c.total) {
                failed.push(format!("{name}, frame {f} on the GPU: {c}, {steps} steps allowed"));
            }
        }
        (1, failed)
    });
    let failed: Vec<String> = said.iter().flat_map(|s| s.1.clone()).collect();
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
    assert!(said.iter().map(|s| s.0).sum::<usize>() >= 2, "too few walks shown");
}

/// The sources built of [`through`] with the walk of cells reading the changes, its rays on
/// the GPU when `gpu`, transparency on when `on`; `None` where the device does not open here.
fn built_of(gpu: bool, on: bool) -> Option<Vec<String>> {
    let (name, reads, _) = walks().into_iter().find(|w| has(&w.2, "scalar") && has(&w.2, "wgsl")).expect("a walk with code on both");
    let g = through(name, reads, gpu, on);
    let world = panes();
    recorded::image(&g, SIZE, |p| mr_parts::Fed::with(p, world).unwrap_or_else(|e| panic!("{e}"))).map(|s| s.2)
}

/// Without transparency no edge holds the exit and no source built names the type's code
/// giving it (the scalar build's Rust, the WGSL); with it, the rays' source calls it on the
/// GPU and the built scalar code gives it through the type's `given`.
#[test]
fn a_program_not_asking_for_the_exit_holds_no_code_of_it() {
    let _keep = mr_core::Keep::new();
    for gpu in [false, true] {
        let Some(plain) = built_of(gpu, false) else {
            eprintln!("gpu {gpu}: no device, skipped");
            continue;
        };
        let all = plain.join("\n");
        for trace in ["given_cast", "::given(", ".exit"] {
            assert!(!all.contains(trace), "gpu {gpu}: `{trace}` in a built source:\n{all}");
        }
        let asked = built_of(gpu, true).expect("opened before").join("\n");
        let trace = if gpu { "given_cast" } else { "::given(" };
        assert!(asked.contains(trace), "gpu {gpu}: no `{trace}` in the sources built with transparency:\n{asked}");
    }
}
