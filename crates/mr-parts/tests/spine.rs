//! The spine (camera and world, one voxel storage, a walk, primary rays, shading) and the world's
//! faces scattered into the screen, each held to itself: what the compiler does to a structure
//! (placements on devices, nodes split across devices, APIs chosen, one-unit units, live knobs,
//! fusion) leaves its picture what the same structure gives unfused on the host ([`plain`]), word
//! for word, their components being exact. Components themselves are checked against their
//! types' references by the component checks (`tests/references.rs`), and each edge type for
//! each way it can travel by `tests/joints.rs`.
use mr_testing::drawn::{Rng, seed};
use mr_testing::{unfed, edge_between, frame, structure, rays, shown, twice, unopened, walk};

use mr_parts::image::Image;
use mr_core::{Builds, BuiltStructure, Library, MakeComponent, Options, Program, UnitSpec};

const SCREEN: [u32; 2] = [160, 100];

/// The spine's nodes and edges as the structure's shape gives them: the node its output shows
/// (shading), the one feeding it (the rays), the feeder of the rays that is itself fed by a
/// node (the walk), the feeder of the rays that nothing feeds (the camera).
struct Spine {
    cam: String,
    walk: String,
    prim: String,
    shade: String,
    /// The rays' hits as the rays end it and as the shading does.
    hits_out: String,
    hits_in: String,
    /// The camera's edge into the rays, at the rays' end.
    camera_in: String,
    /// The structure's output, at the shading's end.
    colour: String,
}

impl Spine {
    fn of(g: &BuiltStructure) -> Spine {
        let (shade, prim, walk, cam) = (shown(g), rays(g), walk(g), unfed(g));
        let hits = edge_between(g, &prim.id, &shade.id);
        Spine {
            cam: cam.id.clone(),
            walk: walk.id.clone(),
            prim: prim.id.clone(),
            shade: shade.id.clone(),
            hits_out: hits.from.to_string(),
            hits_in: hits.to.to_string(),
            camera_in: edge_between(g, &cam.id, &prim.id).to.to_string(),
            colour: g.outputs[0].1.to_string(),
        }
    }
}

/// Two frames of `g`'s image output (the world arrives on the first, nothing changes on the
/// second).
fn frames(g: &BuiltStructure) -> Vec<Image> {
    frames_with(g, Options::default())
}

fn frames_with(g: &BuiltStructure, options: Options) -> Vec<Image> {
    frames_in(&mr_parts::library(), g, options)
}

fn frames_in(lib: &Library, g: &BuiltStructure, options: Options) -> Vec<Image> {
    let mut p = Program::compile_with(g, lib, options).map(mr_testing::fed).unwrap_or_else(|e| panic!("{e:?}"));
    (0..2)
        .map(|_| {
            frame(&mut p, SCREEN).unwrap()
                .into_iter()
                .find(|(n, _)| n == "image")
                .unwrap()
                .1
        })
        .collect()
}

/// The spine's views: the default camera and a low one looking across the floor.
fn views(g: &BuiltStructure) -> Vec<BuiltStructure> {
    let mut low = g.clone();
    let view = low.inputs.iter_mut().find(|i| i.name == "view").unwrap();
    view.fields.extend([
        ("x".into(), 30.0),
        ("y".into(), 2.5),
        ("z".into(), -6.0),
        ("ty".into(), 6.0),
    ]);
    vec![g.clone(), low]
}

/// `g` with every node on the default unit, its API the one the compiler takes.
fn plain(g: &BuiltStructure) -> BuiltStructure {
    let mut g = g.clone();
    g.topology = Default::default();
    for n in &mut g.nodes {
        (n.unit, n.api, n.on) = (None, None, vec![]);
    }
    g
}

fn no_fusion() -> Options {
    Options { fuse: false, ..Options::default() }
}

fn assert_matches(g: &BuiltStructure, what: &str) {
    assert_matches_in(&mr_parts::library(), g, what);
}

/// `g` gives, in each view and frame, what it gives [`plain`] and unfused; one with a node having
/// no code for the host ([`lacking`]), what it gives unfused where it is.
fn assert_matches_in(lib: &Library, g: &BuiltStructure, what: &str) {
    let mut held = plain(g);
    if let Err(errs) = Program::compile_with(&held, lib, no_fusion()) {
        assert!(errs.iter().all(|e| lacking(&e.reason)), "{what}, on the host: {errs:?}");
        held = g.clone();
    }
    for (v, (view, held)) in views(g).iter().zip(views(&held)).enumerate() {
        let held = frames_in(lib, &held, no_fusion());
        for (f, image) in frames_in(lib, view, Options::default()).iter().enumerate() {
            let share = image.matching(&held[f]);
            assert_eq!(share, 1.0, "{what}, view {v}, frame {f}: {:.3} % of pixels equal", 100.0 * share);
        }
    }
}

/// Whether `g` compiles in `lib`; where it does not for want of a device only, `false`, said
/// as skipped.
fn opens(g: &BuiltStructure, lib: &Library) -> bool {
    let Err(e) = Program::compile(g, lib).map(mr_testing::fed) else { return true };
    assert!(unopened(&e), "{e:?}");
    eprintln!("SKIPPED: {e:?}");
    false
}

/// The spine, every node in a unit `gpu` of the device `gpu`.
fn all_on_the_gpu() -> BuiltStructure {
    let mut g = structure("spine");
    mr_testing::on_gpu(&mut g, |_| true);
    g
}

/// The world's faces scattered into the screen, the nearest winning per pixel (on the host, by
/// compute on the GPU and by the hardware rasteriser), are the same fused as the rules decide and
/// with fusion off. The two on `gpu` are skipped where it cannot be opened.
#[test]
fn scattered_faces_are_the_same_fused_or_not() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    for name in ["faces.rs", "faces raster.place=gpu shade.place=gpu", "faces raster=hardware_face_raster raster.place=gpu shade.place=gpu"] {
        let g = structure(name);
        if !opens(&g, &mr_parts::library()) {
            return;
        }
        for (v, view) in views(&g).iter().enumerate() {
            for (f, (a, b)) in frames(view).iter().zip(&frames_with(view, no_fusion())).enumerate() {
                assert_eq!(a.matching(b), 1.0, "{name}, view {v}, frame {f}");
            }
        }
    }
}

/// The pieces placements are made of are tested, not every placement: a placement is right where
/// each of its nodes is right on its device and each edge crossing between devices is right.
/// Each component on each device its code offers is held to its type's reference by the
/// component checks (`tests/references.rs`, at every placement), each edge type crossing between devices (or engines) each way by `tests/joints.rs`; here a fixed number is
/// drawn per run ([`DRAWN`], from [`seed`]: `MR_DRAW_SEED` draws them again), so the work never
/// grows with the product of nodes, components and places.
const DRAWN: usize = 12;

/// The node of `g` with the most alternatives ([`alternatives`]; the first among equals), so
/// that each of them in its place tries the most.
fn most_varied(made: &mr_core::meta::Made, g: &BuiltStructure) -> usize {
    (0..g.nodes.len()).rev().max_by_key(|&i| alternatives(made, &g.nodes[i].component).len()).expect("a node")
}

/// The components that may stand in the place of component `c`, which a node of a shipped structure
/// is, and give its answer: those of its node type stating its subtype
/// ([`mr_core::meta::subtype`]; another subtype, such as a camera of another projection, gives
/// another answer by design), but for a generator, which is no node of a structure. `c` among them.
fn alternatives(made: &mr_core::meta::Made, c: &str) -> Vec<&'static str> {
    let p = made.part(c).unwrap_or_else(|| panic!("`{c}` in the library"));
    let ty = p.ty.unwrap_or_else(|| panic!("`{c}` has a node type"));
    let form = &made.types[ty].1;
    let own = mr_core::meta::subtype(form, p.component.meta);
    made.of_type(made.types[ty].0)
        .filter(|q| q.meaning != Some(mr_core::Meaning::Generator) && mr_core::meta::subtype(form, q.component.meta) == own)
        .map(|q| q.name)
        .collect()
}

/// Only components of the slot's subtype stand in its place: a planted component of the
/// camera's node type stating another projection is of its type but not among the alternatives
/// of the camera of faces, and one stating the camera's own projection is.
#[test]
fn alternatives_are_of_the_slot_s_subtype() {
    let mut lib = mr_parts::library();
    let cam = structure("faces.rs").nodes.iter().find(|n| n.id == "cam").expect("a camera node").component.clone();
    let of = |meta: &'static [(&'static str, &'static str)], c: &str| -> MakeComponent {
        let base = mr_parts::library().component(c).expect("the camera");
        mr_core::component_maker(move || mr_core::Component { meta, ..base.clone() })
    };
    lib.components_mut().push(("planted_other", of(&[("is", "technique"), ("projection", "panoramic")], &cam)));
    lib.components_mut().push(("planted_same", of(&[("is", "technique"), ("projection", "pinhole")], &cam)));
    let made = lib.made();
    let ty = made.type_name(made.part(&cam).expect("listed")).expect("typed");
    assert!(made.of_type(ty).any(|p| p.name == "planted_other"), "the planted component is of the camera's type");
    let alt = alternatives(&made, &cam);
    assert!(alt.contains(&"planted_same") && alt.contains(&cam.as_str()), "{alt:?}");
    assert!(!alt.contains(&"planted_other"), "{alt:?}");
}

/// Each structure of `tried` (what it is, the structure) compiled with `lib` and, where valid, held
/// to itself ([`assert_matches_in`]), at once on all cores; an invalid one may only be refused for
/// reasons
/// `allowed` admits, or for a device not reached here. Whether each was valid.
fn valid_matching(lib: &Library, tried: &[(String, BuiltStructure)], allowed: fn(&str) -> bool) -> Vec<bool> {
    mr_core::check::each_at_once(tried, |(what, g)| match Program::compile(g, lib).map(mr_testing::fed) {
        Ok(_) => {
            assert_matches_in(lib, g, what);
            true
        }
        Err(errs) => {
            if !unopened(&errs) {
                for e in errs {
                    assert!(allowed(&e.reason), "{what}: {e}");
                }
            }
            false
        }
    })
}

/// Refused for want of code for a back end, a stored form to cross, or code to rebuild state.
fn lacking(reason: &str) -> bool {
    (reason.contains("and has no `") && reason.ends_with("` code"))
        || reason.contains("has no stored form to cross")
        || reason.contains("no code to rebuild that state here")
}

/// Each node of `g`, its component and where it is: unit, devices and API.
fn placed(g: &BuiltStructure) -> String {
    let at: Vec<String> = g
        .nodes
        .iter()
        .map(|n| format!("{} ({}) in {:?} on {:?} at {:?}", n.id, n.component, n.unit, n.on, n.api))
        .collect();
    format!("{at:?}")
}

/// The spine and the faces structure with a unit `gpu` on the device `gpu`; `None` (said as
/// skipped) where that device cannot be opened.
fn with_gpu_unit() -> Option<Vec<(&'static str, BuiltStructure)>> {
    if !opens(&structure("spine walk.place=gpu prim.place=gpu shade.place=gpu"), &mr_parts::library()) {
        return None;
    }
    Some(
        ["spine", "faces.rs"]
            .into_iter()
            .map(|name| {
                let mut g = structure(name);
                g.topology.units.push(UnitSpec::on("gpu", &["gpu"]));
                (name, g)
            })
            .collect(),
    )
}

/// [`DRAWN`] placements of each of the spine and the faces structure drawn from [`seed`]: its node
/// of the most alternatives ([`most_varied`]) given one of them, each node in the default unit or
/// the unit on `gpu`. Each valid one gives what it gives on the host; an invalid one may only lack code or a
/// stored form. Skipped where `gpu` cannot be opened.
#[test]
fn drawn_placements_give_what_the_host_does() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some(structures) = with_gpu_unit() else { return };
    let lib = mr_parts::library();
    let made = lib.made();
    let s = seed();
    let mut rng = Rng(s);
    let mut tried = vec![];
    for (name, base) in &structures {
        for k in 0..DRAWN {
            let mut g = base.clone();
            let at = most_varied(&made, &g);
            let alt = alternatives(&made, &g.nodes[at].component);
            g.nodes[at].component = alt[rng.below(alt.len())].to_string();
            for n in &mut g.nodes {
                n.unit = rng.heads().then(|| "gpu".into());
            }
            tried.push((format!("{name}, draw {k} of seed {s}: {}", placed(&g)), g));
        }
    }
    let valid = valid_matching(&lib, &tried, lacking).iter().filter(|v| **v).count();
    eprintln!("{} placements drawn from seed {s}, {valid} valid and matching", tried.len());
}

/// Nodes split across both devices of a unit of two (each device running a share of the cells),
/// every other node on one of them: each node split alone, the rest on either device, once; and
/// [`DRAWN`] more drawn from [`seed`] (the storage of its own subtype, each node split or on
/// either device). Each valid structure gives what it gives on the host; an invalid one may only be split
/// where its work is not per pixel, lack code or a stored form, or ask for what is not run yet;
/// at least four are valid. Skipped where `gpu` cannot be opened.
#[test]
fn nodes_split_across_devices_give_what_the_host_does() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    if !opens(&structure("spine walk.place=gpu prim.place=gpu shade.place=gpu"), &lib) {
        return;
    }
    let mut spine = structure("spine");
    spine.topology.units.push(UnitSpec::on("both", &["cpu", "gpu"]));
    let n = spine.nodes.len();
    let made = lib.made();
    let store = most_varied(&made, &spine);
    let stores = alternatives(&made, &spine.nodes[store].component);
    let split = |base: &BuiltStructure, split: &[bool], rest: &[&str]| {
        let mut g = base.clone();
        for (i, node) in g.nodes.iter_mut().enumerate() {
            node.unit = Some("both".into());
            node.on = if split[i] { vec!["cpu".into(), "gpu".into()] } else { vec![rest[i].into()] };
        }
        let at: Vec<String> = g.nodes.iter().map(|n| format!("{} ({}) on {:?}", n.id, n.component, n.on)).collect();
        (at, g)
    };
    let mut tried = vec![];
    for i in 0..n {
        for rest in ["cpu", "gpu"] {
            let (at, g) = split(&spine, &(0..n).map(|j| j == i).collect::<Vec<_>>(), &[rest; 32][..n]);
            tried.push((format!("one split: {at:?}"), g));
        }
    }
    let s = seed();
    let mut rng = Rng(s);
    for k in 0..DRAWN {
        let mut base = spine.clone();
        base.nodes[store].component = stores[rng.below(stores.len())].to_string();
        let on: Vec<bool> = (0..n).map(|_| rng.heads()).collect();
        let rest: Vec<&str> = (0..n).map(|_| if rng.heads() { "gpu" } else { "cpu" }).collect();
        let (at, g) = split(&base, &on, &rest);
        tried.push((format!("draw {k} of seed {s}: {at:?}"), g));
    }
    let valid_each = valid_matching(&lib, &tried, |r| r.starts_with("is split across devices, and") || unstored(r) || lacking(r));
    let valid = valid_each.iter().filter(|v| **v).count();
    eprintln!("{} split placements tried, {valid} valid and matching", tried.len());
    assert!(valid >= 4, "{valid} of {} split placements valid", tried.len());
}

/// Per node of `g`, whether all its functions have code for API `from`: those placed in either
/// engine of the unit on `gpu`.
fn held_in(lib: &Library, from: &str, g: &BuiltStructure) -> Vec<bool> {
    g.nodes
        .iter()
        .map(|n| lib.component(&n.component).unwrap().functions.iter().all(|f| f.apis.contains(&from)))
        .collect()
}

/// `g` with each node `held` admits in the unit on `gpu`, at the API `api` gives it.
fn in_engines(g: &BuiltStructure, held: &[bool], mut api: impl FnMut(usize) -> &'static str) -> BuiltStructure {
    let mut g = g.clone();
    for (i, node) in g.nodes.iter_mut().enumerate() {
        if held[i] {
            node.unit = Some("gpu".into());
            node.api = Some(api(i).into());
        }
    }
    g
}

/// The spine in a unit on `gpu`, with the library holding its API twice ([`twice`]: two engines
/// on that device; the library, the API's name and the copy's). `None` where `gpu` cannot be
/// opened.
fn two_engines() -> Option<(BuiltStructure, Library, &'static str, &'static str)> {
    if !opens(&structure("spine walk.place=gpu prim.place=gpu shade.place=gpu"), &mr_parts::library()) {
        return None;
    }
    let (lib, from, again) = twice();
    let mut spine = structure("spine");
    spine.topology.units.push(UnitSpec::on("gpu", &["gpu"]));
    Some((spine, lib, from, again))
}

/// Refused for want of code for a back end or a stored form.
fn unstored(reason: &str) -> bool {
    (reason.contains("and has no `") && reason.ends_with("` code")) || reason.contains("has no stored form")
}

/// [`DRAWN`] placements of the spine over two engines of one device ([`two_engines`]) drawn from
/// [`seed`]: the storage of its own subtype, each node having code for the API in either engine.
/// Each valid one gives what it gives on the host; an invalid one may only lack code or a stored
/// form. Skipped where `gpu` cannot be opened.
#[test]
fn drawn_placements_over_two_engines_give_what_the_host_does() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((spine, lib, from, again)) = two_engines() else { return };
    let made = lib.made();
    let store = most_varied(&made, &spine);
    let stores = alternatives(&made, &spine.nodes[store].component);
    let s = seed();
    let mut rng = Rng(s);
    let mut tried = vec![];
    for k in 0..DRAWN {
        let mut base = spine.clone();
        base.nodes[store].component = stores[rng.below(stores.len())].to_string();
        let held = held_in(&lib, from, &base);
        let g = in_engines(&base, &held, |_| if rng.heads() { again } else { from });
        tried.push((format!("draw {k} of seed {s}: {}", placed(&g)), g));
    }
    let valid_each = valid_matching(&lib, &tried, unstored);
    let valid = valid_each.iter().filter(|v| **v).count();
    eprintln!("{} placements over two engines drawn from seed {s}, {valid} valid and matching", tried.len());
}

/// The world edited every frame after the first, the whole spine on `gpu` and the rays in the
/// other of its two engines (so the store's open function, called by the walk they call, runs
/// there): the store's state, changed by each frame's edits, reaches them anew each frame, every
/// frame what the host gives of the same edits. Skipped where `gpu` cannot be opened.
#[test]
fn state_edited_each_frame_reaches_its_reader_in_another_engine() {
    if Program::compile(&structure("spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"), &mr_parts::library()).map(mr_testing::fed).is_err() {
        eprintln!("SKIPPED: `gpu` cannot be opened");
        return;
    }
    let (lib, from, again) = twice();
    let mut g = structure("spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu");
    let prim = Spine::of(&g).prim;
    for n in &mut g.nodes {
        n.api = Some(if n.id == prim { again } else { from }.into());
    }
    let run = |g: &BuiltStructure, lib: &Library| {
        let mut p = Program::compile(g, lib).map(mr_testing::fed).unwrap_or_else(|e| panic!("{e:?}"));
        p.feeder.set("world", "edits", 24.0).unwrap();
        (0..4)
            .map(|_| frame(&mut p, SCREEN).unwrap().into_iter().find(|(n, _)| n == "image").unwrap().1)
            .collect::<Vec<_>>()
    };
    let held = run(&plain(&g), &mr_parts::library());
    assert!(held[1].matching(&held[3]) < 0.99, "the edits left the image as it was");
    for (f, (a, b)) in run(&g, &lib).iter().zip(&held).enumerate() {
        assert_eq!(a.matching(b), 1.0, "frame {f}");
    }
}

/// A node may choose its API; one no device of its unit supports is refused for that alone.
/// Every API the library has is tried on the walk, in the default unit.
#[test]
fn a_node_chooses_its_api_and_is_refused_only_for_want_of_a_device() {
    let lib = mr_parts::library();
    let spine = structure("spine");
    let walk = Spine::of(&spine).walk;
    for (api, _) in lib.apis() {
        let mut g = spine.clone();
        g.nodes.iter_mut().find(|n| n.id == walk).unwrap().api = Some(api.to_string());
        match Program::compile(&g, &lib).map(mr_testing::fed) {
            Ok(_) => assert_matches(&g, &format!("walk in {api}")),
            Err(e) => {
                assert_eq!(e.len(), 1, "{e:?}");
                assert_eq!(e[0].at, walk);
                assert!(
                    e[0].reason
                        .starts_with(&format!("no device of its unit supports API `{api}`")),
                    "{e:?}"
                );
            }
        }
    }
}

/// The whole spine in a unit on `gpu`: its calls run as one unit driven from the device, so a
/// frame where nothing outgrows its room waits for the device at most once, checking the unit's
/// end and reading the image back together (growing costs waits of its own; a frame in which
/// nothing changed runs nothing and waits none); the images are those of the host. Skipped where
/// `gpu` cannot be opened.
#[test]
fn a_unit_on_one_device_drives_itself() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let g = all_on_the_gpu();
    if !opens(&g, &lib) {
        return;
    }
    // The fused form from the first frame: no frames of the dynamic form or checks.
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    let mut p = Program::compile_with(&g, &lib, wait).map(mr_testing::fed).unwrap();
    let waits: Vec<usize> = (0..3).map(|_| (frame(&mut p, SCREEN).unwrap(), p.waits()).1).collect();
    assert!(waits[1..].iter().all(|&w| w <= 1), "waits per frame {waits:?}");
    assert_matches(&g, "all in one unit on the GPU");
}

/// A view set while the program runs gives what the structure compiled with it gives on the host,
/// and a knob its code holds may change; an unknown knob or node is refused.
#[test]
fn knobs_change_live() {
    let lib = mr_parts::library();
    let low = [("x", 30.0), ("y", 2.5), ("z", -6.0), ("ty", 6.0)];
    let held = &frames_with(&views(&plain(&structure("spine")))[1], no_fusion())[1];
    let all_gpu = all_on_the_gpu();
    for (what, g) in [
        ("spine", structure("spine")),
        ("all on the GPU", all_gpu),
    ] {
        let mut p = match Program::compile(&g, &lib).map(mr_testing::fed) {
            Ok(p) => p,
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            Err(e) => panic!("{what}: {e:?}"),
        };
        frame(&mut p, SCREEN).unwrap();
        for (k, v) in low {
            p.set_input_field("view", k, v).unwrap();
        }
        let image = frame(&mut p, SCREEN).unwrap()
            .into_iter()
            .find(|(n, _)| n == "image")
            .unwrap()
            .1;
        assert_eq!(image.matching(held), 1.0, "{what}: camera moved live");
        let s = Spine::of(&g);
        assert!(p.set_knob(&s.cam, "nope", 1.0).is_err() && p.set_knob("nobody", "x", 1.0).is_err());
    }
    // A knob whose value the code of the rays into the open holds: rebuilt, and the picture is that
    // of the program compiled with it.
    for place in ["cpu", "gpu"] {
        let of = |reach| structure(&format!("spine-sunlit view.occlusion=1 openness.place={place} openness.reach={reach}"));
        let [mut p, mut want] = match [2, 8].map(|reach| Program::compile(&of(reach), &lib).map(mr_testing::fed)) {
            [Ok(p), Ok(want)] => [p, want],
            [Err(e), _] if unopened(&e) => continue,
            [p, _] => panic!("{place}: {:?}", p.err()),
        };
        let was = frame(&mut p, SCREEN).unwrap();
        p.set_knob("openness", "reach", 8.0).unwrap();
        let now = frame(&mut p, SCREEN).unwrap();
        assert!(now != was && now == frame(&mut want, SCREEN).unwrap(), "{place}");
    }
}

/// Fusion off and on give the same images (built in the background, those of the host), and on a back end
/// whose API fuses (the CPU's, by a build of its own, and the GPU's), primary rays are computed
/// inside the shading call instead of being stored and read.
#[test]
fn fusion_off_and_on_agree() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let s = Spine::of(&structure("spine"));
    let all_gpu = all_on_the_gpu();
    // Per structure: whether prim.hits fuses, and how many functions the fused form does not run
    // (on the CPU the camera's, the store's and the walk's open functions are compiled into the
    // rays too).
    let cases = [
        ("spine", structure("spine"), true, 4),
        ("spine, its rays with a knob", structure("spine prim=last_distance_rays"), true, 4),
        ("spine walk.place=gpu prim.place=gpu shade.place=gpu", structure("spine walk.place=gpu prim.place=gpu shade.place=gpu"), true, 1),
        ("all on the GPU", all_gpu, true, 1),
    ];
    for (what, g, fuses, not_run) in cases {
        let off = Options {
            fuse: false,
            ..Options::default()
        };
        let wait = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        let (fused, unfused) = match (
            Program::compile_with(&g, &lib, wait).map(mr_testing::fed),
            Program::compile_with(&g, &lib, off).map(mr_testing::fed),
        ) {
            (Ok(a), Ok(b)) => (a.calls(), b.calls()),
            (Err(e), _) if unopened(&e) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            (a, b) => panic!("{what}: {:?} {:?}", a.err(), b.err()),
        };
        eprintln!("{what}: fused {fused:?}, unfused {unfused:?}");
        assert!(unfused.contains(&s.hits_out), "{what}");
        assert_eq!(
            !fused.contains(&s.hits_out),
            fuses,
            "{what}: {fused:?}"
        );
        assert_eq!(fused.len() + not_run, unfused.len(), "{what}");
        assert!(fused.iter().all(|c| unfused.contains(c)), "{what}");
        // Built in the background (the default): the dynamic form runs until the fused one is
        // built, compared with it on one frame (shown), and swapped in; a knob changed
        // meanwhile builds it again with the new value. With no check it swaps at once.
        let low = &views(&plain(&g))[1];
        let low_held = frames_with(low, no_fusion());
        let knobs = &lib.component(&g.nodes.iter().find(|n| n.id == s.prim).unwrap().component).unwrap().knobs;
        let mut images = vec![];
        for checks in [1, 0] {
            let options = Options {
                swap_checks: checks,
                ..Options::default()
            };
            let mut p = Program::compile_with(&g, &lib, options).map(mr_testing::fed).unwrap();
            assert_eq!(
                (p.calls(), !p.building().is_empty()),
                (unfused.clone(), fuses),
                "{what}"
            );
            for f in 0..2 {
                for (k, v) in &low.inputs.iter().find(|i| i.name == "view").unwrap().fields {
                    p.set_input_field("view", k, *v).unwrap();
                }
                // A knob changed meanwhile, and back: built again with the value it ends at.
                for knob in knobs {
                    p.set_knob(&s.prim, knob.name, knob.default_value() + 1.0).unwrap();
                    p.set_knob(&s.prim, knob.name, knob.default_value()).unwrap();
                }
                if f == 1 {
                    p.finish_builds();
                    let swapped = if checks == 0 {
                        fused.clone()
                    } else {
                        unfused.clone()
                    };
                    // With no knob nothing was built again: it may have been compared the frame before.
                    let compared = knobs.is_empty() && p.calls() == fused;
                    assert!(compared || p.calls() == swapped, "{what}, {checks} checks: {:?}", p.calls());
                    assert!(
                        p.build_failures().is_empty(),
                        "{what}: {:?}",
                        p.build_failures()
                    );
                }
                images.push(
                    frame(&mut p, SCREEN).unwrap()
                        .into_iter()
                        .find(|(n, _)| n == "image")
                        .unwrap()
                        .1,
                );
            }
            assert_eq!(
                (p.calls(), !p.building().is_empty()),
                (fused.clone(), false),
                "{what}, {checks} checks"
            );
            let shown: Vec<_> = p
                .swap_checks()
                .iter()
                .map(|c| (c.function.as_str(), c.runs, c.equal.clone()))
                .collect();
            let expected = if checks == 0 {
                vec![]
            } else {
                vec![(s.colour.as_str(), 1, Ok(1.0))]
            };
            assert_eq!(shown, expected, "{what}");
        }
        let low_held = [low_held.clone(), low_held].concat();
        for (f, image) in images.iter().enumerate() {
            assert_eq!(
                image.matching(&low_held[f]),
                1.0,
                "{what}, built in the background, frame {} of run {}",
                f % 2,
                f / 2
            );
        }
        for view in &views(&g) {
            let (a, b) = (frames(view), frames_with(view, off));
            for f in 0..2 {
                assert_eq!(
                    a[f].matching(&b[f]),
                    1.0,
                    "{what}, frame {f}: fused against unfused"
                );
            }
        }
    }
}

/// The structure decides fusion per edge: `apart` keeps an edge stored where the rule would fuse
/// it, `fuse` is refused with the rule's reason where it cannot be, and on an edge carrying an
/// open function; fusion off ignores the marks. Every edge's outcome is shown.
#[test]
fn the_structure_marks_fusion_per_edge() {
    use mr_core::EdgeHow;
    let lib = mr_parts::library();
    let s = Spine::of(&structure("spine"));
    let marked = |name: &str, edge_to: &str, mark: bool| {
        let mut g = structure(name);
        g.edges
            .iter_mut()
            .find(|e| e.to.to_string() == edge_to)
            .unwrap()
            .fuse = Some(mark);
        g
    };
    let how = |p: &Program, edge_to: &str| {
        p.edges()
            .iter()
            .find(|e| e.edge.ends_with(edge_to))
            .unwrap()
            .how
            .clone()
    };
    // On the CPU the rule fuses (built together); `apart` keeps it stored.
    let p = Program::compile(&structure("spine"), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.hits_in), EdgeHow::Fused);
    let p = Program::compile(&marked("spine", &s.hits_in, false), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("marked `apart`".into())
    );
    let refused = Program::compile(&marked("spine", &s.camera_in, false), &lib).map(mr_testing::fed)
        .err()
        .unwrap();
    assert!(
        refused.iter().any(|e| e.reason.contains("open function")),
        "{refused:?}"
    );
    // On the CPU an open function is compiled into its caller where the build can hold both;
    // with fusion off it is called through its value.
    let p = Program::compile(&structure("spine"), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.camera_in), EdgeHow::CompiledIn);
    let off = Options {
        fuse: false,
        ..Options::default()
    };
    let p = Program::compile_with(&structure("spine"), &lib, off).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.camera_in), EdgeHow::Called(Some("fusion is off".into())));
    let p = Program::compile_with(&marked("spine", &s.hits_in, true), &lib, off).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("fusion is off".into())
    );
    // On the GPU the rule fuses; `apart` keeps it stored, `fuse` agrees.
    let p = match Program::compile(&structure("spine walk.place=gpu prim.place=gpu shade.place=gpu"), &lib).map(mr_testing::fed) {
        Ok(p) => p,
        Err(e) if unopened(&e) => {
            return eprintln!("SKIPPED: {e:?}");
        }
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(
        (how(&p, &s.hits_in), how(&p, &s.camera_in)),
        (EdgeHow::Fused, EdgeHow::CompiledIn)
    );
    let p = Program::compile(&marked("spine walk.place=gpu prim.place=gpu shade.place=gpu", &s.hits_in, true), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.hits_in), EdgeHow::Fused);
    let p = Program::compile(&marked("spine walk.place=gpu prim.place=gpu shade.place=gpu", &s.hits_in, false), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("marked `apart`".into())
    );
    assert!(
        p.calls().contains(&s.hits_out),
        "{:?}",
        p.calls()
    );
    // Reader and writer on different back ends: `fuse` is refused with the rule's reason.
    let mut split = marked("spine walk.place=gpu prim.place=gpu shade.place=gpu", &s.hits_in, true);
    split
        .nodes
        .iter_mut()
        .find(|n| n.id == s.shade)
        .unwrap()
        .unit = None;
    let refused = Program::compile(&split, &lib).map(mr_testing::fed).err().unwrap();
    assert!(
        refused
            .iter()
            .any(|e| e.reason.contains("marked `fuse`") && e.reason.contains("same one back end")),
        "{refused:?}"
    );
}

