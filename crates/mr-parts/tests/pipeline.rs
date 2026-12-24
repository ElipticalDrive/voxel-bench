//! The check of a compiled pipeline as a black box ([`mr_parts::pipeline`]): every shipped graph
//! is checked against the reference derived from its own nodes, every output within the bound
//! recorded for it, at most the one its components state; a graph with other ends than the
//! plain reference renderer's is said to be unchecked against that one (a user may name a
//! reference graph for a pipeline); a technique planted broken inside a pipeline is caught at
//! its ends; turned off, the reference runs not and the pipeline's frames are its own. The same
//! check made where the program is out of reach ([`mr_parts::pipeline::side_by_side`]):
//! renderers side by side on threads and in worker processes (this test binary run again,
//! `CHILD` says what to serve), one planted broken, each checked on its own; and as `fly` makes
//! it, a renderer's first frame checked, then again after a restart. The reference is set to
//! the corner-case modes the pipeline's nodes state, where they agree.
use mr_testing::graph;
use std::{env, process::Command, process::Stdio};

use mr_core::{Component, Graph, InputValue, Isolated, Keeps, Library, Options, Program, Renderer, Worker, worker};
use mr_parts::{
    pipeline::{Check, Checked, Place, side_by_side, side_by_side_each},
    planted::Dropping,
};

/// What a worker started by this test serves: `GRAPH` or `GRAPH planted`.
const CHILD: &str = "MR_PIPELINE_CHILD";

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;

fn reference() -> Graph {
    graph("reference")
}

fn compiled(g: &Graph, lib: &Library) -> Result<Program, String> {
    Program::compile_with(g, lib, Options { fuse: false, ..Options::default() })
        .map_err(|e| mr_core::compile::said(&e))
}

/// `g` compiled with `lib` and checked against the reference (when `on`), at [`SIZE`].
fn checked(g: &Graph, lib: &Library, on: bool) -> Result<Checked, String> {
    checked_against(g, lib, on.then_some(&reference()))
}

/// `g` compiled with `lib` and checked against `reference` (none: unchecked), at [`SIZE`].
fn checked_against(g: &Graph, lib: &Library, reference: Option<&Graph>) -> Result<Checked, String> {
    let mut c = Checked::new(mr_testing::fed(compiled(g, lib)?), g, reference);
    c.set_size(SIZE)?;
    Ok(c)
}

/// Runs `c` (`g` checked against `reference`) for [`FRAMES`] frames and asserts it compared
/// every output, as checked beside: the largest difference of an element from the reference's
/// over every output and frame, in rounding steps (0: every one equal), `None` where it was not
/// compiled here.
fn runs_checked(name: &str, g: &Graph, mut c: Checked, reference: &Graph) -> Option<u64> {
    for _ in 0..FRAMES {
        if let Err(f) = c.frame() {
            println!("{name}: not compiled here: {f}");
            break;
        }
    }
    // Checked beside (as an isolated renderer is): the same verdict.
    let ours = c.pipeline.program.next_values();
    if let Ok(ours) = &ours {
        let beside = Check::start(g, &c.pipeline.program.stated(), reference, &mr_parts::library(), Place::Here).and_then(|mut b| b.compare(sized(g), ours));
        assert!(beside.is_ok(), "{name}: checked, but not beside: {beside:?}");
    }
    let Some(check) = c.check() else { panic!("{name}: neither checked nor said why not") };
    if check.frames == 0 {
        return None;
    }
    assert_eq!(check.frames, FRAMES, "{name}: {}", check.said());
    assert!(!check.compared.is_empty() && check.compared.iter().all(|o| o.total > 0), "{name}: {}", check.said());
    println!("{name}: {}", check.said());
    let (equal, total, largest) = measured(check);
    Some(if equal == total { 0 } else { largest.expect("a difference in steps") })
}

/// Where the largest difference each shipped graph shows from its derived reference is
/// recorded, in rounding steps: a line `GRAPH STEPS`, `#` starting a comment. The bound its
/// components state ([`mr_testing::rounding_bound`]) is the most a record may allow; the record
/// is what holds, so a graph equal to its reference stays held equal.
const BOUNDS: &str = "records/pipeline-bounds.txt";

/// The runs checked beside each shipped program as it is: one of them given settings choosing
/// a node's component or unit (`NAME SETTING...`), which leave it the same structure.
const SET: &[&str] = &[
    "spine walk.place=gpu prim.place=gpu shade.place=gpu",
    "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu",
    "spine walk=brute_walk",
    "spine-sunlit shade=soft_shadows view.extent=1",
    "blocks bvh=hardware_box_query prim.place=gpu shade.place=gpu",
    "discover store.place=gpu walk.place=gpu disc.place=gpu shade.place=gpu",
    "textured walk.place=gpu prim.place=gpu shade.place=gpu",
    "heights walk.place=gpu prim.place=gpu shade.place=gpu",
    "faces raster=hardware_face_raster raster.place=gpu shade.place=gpu",
    "faces raster.place=gpu shade.place=gpu",
    "columns march.place=gpu shade.place=gpu",
];

/// The bounds recorded ([`BOUNDS`]): (graph, steps), the graph said as [`SET`] says it.
fn recorded_bounds() -> Vec<(String, u64)> {
    let text = std::fs::read_to_string(mr_parts::pipeline::shipped(BOUNDS)).unwrap_or_else(|e| panic!("{BOUNDS}: {e}"));
    let line = |l: &str| {
        let (g, steps) = l.rsplit_once(char::is_whitespace).unwrap_or_else(|| panic!("{BOUNDS}: `{l}` is no `GRAPH STEPS`"));
        (g.to_string(), steps.trim().parse().unwrap_or_else(|e| panic!("{BOUNDS}: `{l}`: {e}")))
    };
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(line).collect()
}

/// Every shipped graph is checked against the reference derived from its own nodes
/// ([`mr_parts::pipeline::reference_of`]: each a reference of its type), every output of it within
/// the bound recorded for it ([`BOUNDS`]), which is within the bound its components state; and
/// so each run of [`SET`].
#[test]
fn every_graph_is_within_its_bound_of_its_derived_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let recorded = recorded_bounds();
    let mut shipped = mr_testing::shipped();
    shipped.extend(SET.iter().map(|s| (s.to_string(), graph(s))));
    let (mut failed, mut checked_n) = (vec![], 0);
    for (name, _) in recorded.iter().filter(|(r, _)| !shipped.iter().any(|(n, _)| n == r)) {
        failed.push(format!("{name}: a bound recorded, but no such graph is shipped"));
    }
    for (name, g) in &shipped {
        let r = match mr_parts::pipeline::reference_of(&lib, g) {
            Ok(r) => r,
            Err(e) => {
                failed.push(format!("{name}: no reference derived: {e}"));
                continue;
            }
        };
        for n in &r.nodes {
            let meaning = lib.component(&n.component).and_then(|c| mr_core::meta::meaning(&lib, &c));
            assert_ne!(meaning, Some(mr_core::Meaning::Compared), "{name}: its reference's node `{}` is no reference", n.id);
        }
        let c = match checked_against(g, &lib, Some(&r)) {
            Ok(c) => c,
            Err(e) => {
                println!("{name}: not compiled here: {e}");
                continue;
            }
        };
        if let Some(why) = &c.not_checked {
            failed.push(format!("{name}: not checked against its derived reference: {why}"));
            continue;
        }
        let Some(shown) = runs_checked(name, g, c, &r) else { continue };
        let stated = mr_testing::rounding_bound(&lib, g);
        checked_n += 1;
        match recorded.iter().find(|(n, _)| n == name).map(|r| r.1) {
            None => failed.push(format!("{name}: no bound recorded in {BOUNDS}; it shows `{name} {shown}`, {stated} stated")),
            Some(b) if b > stated => failed.push(format!("{name}: {b} steps recorded, more than the {stated} its components state")),
            Some(b) if shown > b => failed.push(format!("{name}: {shown} steps from its reference, {b} recorded")),
            Some(b) if shown < b => println!("{name}: {shown} steps from its reference, {b} recorded: may be recorded closer"),
            Some(_) => {}
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(checked_n >= 2, "{checked_n} checked");
}

/// The first technique of `g` reading an input node fed a world with a function writing only
/// state (the world's changes taken in), replaced in the library under its own name by one
/// dropping every call of that function.
fn planted(g: &Graph) -> Library {
    let mut lib = mr_parts::library();
    let inputs: Vec<(String, String)> = mr_parts::inputs_of(g);
    let fed = mr_testing::feeder(&inputs);
    let (name, function) = g
        .edges
        .iter()
        .filter(|e| fed.feeds(&e.from.node))
        .find_map(|e| {
            let n = g.nodes.iter().find(|n| n.id == e.to.node)?;
            let (name, make) = lib.listed(&n.component)?;
            let c = make();
            let f = c.functions.iter().position(|f| f.writes_state() && f.writes.len() == 1 && f.chooses.is_none())?;
            (mr_core::meta::meaning(&lib, &c) == Some(mr_core::Meaning::Compared)).then_some((*name, f))
        })
        .expect("a technique taking in a fed world in the pipeline");
    for (n, make) in lib.components_mut().iter_mut() {
        if *n == name {
            let original = make.clone();
            *make = mr_core::component_maker(move || {
                let c = original();
                let new = c.new.clone();
                Component {
                    new: mr_core::node_maker(move |k| Box::new(Dropping { inner: new(k), drop: Box::new(move |f| f == function) })),
                    ..c
                }
            });
        }
    }
    lib
}

#[test]
fn a_planted_broken_technique_is_caught_at_the_ends() {
    let g = graph("spine");
    let mut c = checked(&g, &planted(&g), true).unwrap();
    assert!(c.not_checked.is_none(), "{:?}", c.not_checked);
    for _ in 0..FRAMES {
        c.frame().unwrap();
    }
    let check = c.check().unwrap();
    println!("planted: {}", check.said());
    assert!(check.compared.iter().any(|o| o.equal < o.total), "not caught: {}", check.said());
}

/// A second reference of a type, deciding what the first decides, leaves the derived reference
/// of a pipeline using it as it was: of two deciding as many of its cases, the first stands in.
#[test]
fn a_second_reference_of_a_type_leaves_the_derived_reference() {
    let mut lib = mr_parts::library();
    let g = graph("spine");
    let derived = |lib: &Library| mr_parts::pipeline::reference_of(lib, &g).unwrap_or_else(|e| panic!("{e}"));
    let first = derived(&lib);
    let swapped = first.nodes.iter().zip(&g.nodes).find(|(r, n)| r.component != n.component).expect("a node swapped");
    let make = lib.listed(&swapped.0.component).expect("in the library").1.clone();
    lib.components_mut().push(("second_reference", make));
    let technique = lib.component(&swapped.1.component).unwrap();
    assert!(mr_core::check::references_of(&lib, &technique).contains(&"second_reference"));
    let components = |r: &Graph| r.nodes.iter().map(|n| n.component.clone()).collect::<Vec<_>>();
    assert_eq!(components(&derived(&lib)), components(&first));
}

/// Of a type with two references deciding a corner case differently, a technique keeping the
/// mode only the second decides is given the second ([`mr_core::check::policy`], as its own
/// check), set to that mode: here the first in the library's order is made to decide the case
/// in every mode but that one.
#[test]
fn a_technique_is_given_the_reference_deciding_the_cases_it_keeps() {
    let mut lib = mr_parts::library();
    let g = graph("spine");
    let before = mr_parts::pipeline::reference_of(&lib, &g).unwrap_or_else(|e| panic!("{e}"));
    // A node, the reference it is given, and a case it keeps that the reference sets.
    let (node, reference, case, mode) = g
        .nodes
        .iter()
        .zip(&before.nodes)
        .find_map(|(n, r)| {
            let p = mr_core::check::policy(&lib, &lib.component(&n.component)?, n.api.as_deref())?;
            let &(case, mode) = p.kept.iter().find(|(case, _)| !p.free.contains(case))?;
            Some((n.id.clone(), r.component.clone(), case, mode))
        })
        .expect("a node keeping a case its reference sets");
    let original = lib.listed(&reference).expect("in the library").1.clone();
    lib.components_mut().push(("second_reference", original.clone()));
    for (_, make) in lib.components_mut().iter_mut().filter(|(n, _)| *n == reference) {
        let original = original.clone();
        *make = mr_core::component_maker(move || {
            let mut r = original();
            for k in r.knobs.iter_mut().filter(|k| k.name == case) {
                k.modes = Box::leak(k.modes.iter().filter(|m| m.name != mode).copied().collect::<Vec<_>>().into_boxed_slice());
            }
            for d in r.cases.decides.iter_mut().filter(|d| d.knob == case) {
                d.any = d.any.filter(|a| a.name != mode);
            }
            r
        });
    }
    let derived = mr_parts::pipeline::reference_of(&lib, &g).unwrap_or_else(|e| panic!("{e}"));
    let at = |r: &Graph| r.nodes.iter().find(|n| n.id == node).expect("the node").clone();
    assert_eq!(at(&derived).component, "second_reference", "node `{node}` keeping {case} = {mode}");
    let (set, _) = mr_core::check::adopt(&lib, &compiled(&g, &lib).unwrap().stated(), &derived);
    let value = lib.component("second_reference").unwrap().knobs.iter().find(|k| k.name == case).and_then(|k| k.modes.iter().find(|m| m.name == mode)).map(|m| m.value);
    assert!(value.is_some() && at(&set).knobs.contains(&(case.to_string(), value.unwrap())), "{:?}", at(&set).knobs);
}

/// In a reference derived node by node, two nodes keeping different modes of one corner case
/// are each set to their own, as their techniques are checked; said per node, nothing said
/// to disagree ([`mr_core::check::adopt`] keeping them). Here, in `spine`, another technique's reference is made to decide a case a
/// node keeps as that node's reference does, and that technique to keep another mode of it.
#[test]
fn a_derived_reference_sets_each_node_to_the_modes_of_its_own_technique() {
    let lib = mr_parts::library();
    let g = graph("spine");
    let derived = mr_parts::pipeline::reference_of(&lib, &g).unwrap_or_else(|e| panic!("{e}"));
    let pairs = || g.nodes.iter().zip(&derived.nodes);
    // A node keeping a case its reference sets, and how that reference declares the case.
    let (one, case, kept, knob, decides) = pairs()
        .find_map(|(n, r)| {
            let policy = mr_core::check::policy(&lib, &lib.component(&n.component)?, n.api.as_deref())?;
            let &(case, mode) = policy.kept.iter().find(|(case, _)| !policy.free.contains(case))?;
            let r = lib.component(&r.component)?;
            let knob = r.knobs.iter().find(|k| k.name == case)?.clone();
            let decides = *r.cases.decides.iter().find(|d| d.knob == case)?;
            Some((n.id.clone(), case, mode, knob, decides))
        })
        .expect("a node keeping a case its reference sets");
    let other = knob.modes.iter().find(|m| m.name != kept && decides.any != Some(**m)).expect("another mode");
    let (mode, value) = (other.name, other.value);
    // Another technique, stating nothing, and its reference.
    let (node, name, reference) = pairs()
        .find_map(|(n, r)| {
            let (name, make) = lib.listed(&n.component)?;
            let c = make();
            let technique = c.cases.keeps.is_empty() && mr_core::meta::meaning(&lib, &c) == Some(mr_core::Meaning::Compared);
            (technique && r.component != n.component && n.id != one).then(|| (n.id.clone(), *name, r.component.clone()))
        })
        .expect("another technique stating nothing");
    let mut two = mr_parts::library();
    for (n, make) in two.components_mut().iter_mut() {
        let original = make.clone();
        if *n == name {
            *make = mr_core::component_maker(move || {
                let mut c = original();
                c.cases.keeps = vec![Keeps { case, mode, ..Default::default() }];
                c
            });
        } else if *n == reference {
            let (knob, decides) = (knob.clone(), decides);
            *make = mr_core::component_maker(move || {
                let mut r = original();
                r.knobs.push(knob.clone());
                r.cases.decides.push(decides);
                r
            });
        }
    }
    let derived = mr_parts::pipeline::reference_of(&two, &g).unwrap_or_else(|e| panic!("{e}"));
    // As a check sets it (its compiling is the real library's, which has neither change).
    let (set, cases) = mr_core::check::adopt(&two, &compiled(&g, &two).unwrap().stated(), &derived);
    println!("{cases}");
    assert!(cases.disagree.is_empty(), "{cases}");
    let on = |m: &str| cases.set.iter().find(|(k, mode, _)| k == case && mode == m).map(|(.., nodes)| nodes.clone());
    assert!(on(kept).is_some_and(|n| n.contains(&one)), "{cases}");
    assert_eq!(on(mode), Some(vec![node.clone()]), "{cases}");
    let knobs = &set.nodes.iter().find(|n| n.id == node).expect("the node").knobs;
    assert!(knobs.contains(&(case.to_string(), value)), "{knobs:?}");
}

#[test]
fn turned_off_nothing_is_run() {
    let lib = mr_parts::library();
    let g = graph("spine");
    let mut off = checked(&g, &lib, false).unwrap();
    let mut plain = mr_testing::fed(compiled(&g, &lib).unwrap());
    mr_parts::set_size(&mut plain, SIZE).unwrap();
    for _ in 0..FRAMES {
        let (a, b) = (off.frame().unwrap(), plain.frame().unwrap());
        assert!(a.iter().zip(&b).all(|(a, b)| a.words == b.words));
    }
    assert!(off.check().is_none() && off.not_checked.is_none());
}

/// The size inputs of `g` given [`SIZE`].
fn sized(g: &Graph) -> Vec<InputValue> {
    mr_parts::sized(g, SIZE).unwrap()
}

/// The program a renderer of `name` makes: of the graph as given, or with its technique
/// planted broken ([`planted`]).
fn make(name: &str, broken: bool) -> Result<Program, String> {
    let g = graph(name);
    let lib = if broken { planted(&g) } else { mr_parts::library() };
    compiled(&g, &lib)
}

/// Whether every output of `check` equals the reference's.
fn clean(check: &Check) -> bool {
    check.compared.iter().all(|o| o.equal == o.total)
}

/// One frame of each renderer of `spine` (the second planted broken) side by side, each
/// checked: the broken one caught, the other clean, each said under its name.
fn checked_side_by_side(renderers: &[Box<dyn Isolated>]) {
    let g = graph("spine");
    let asked: Vec<_> = renderers.iter().map(|r| (&**r, &g, mr_testing::sized(&g, SIZE))).collect();
    let shown = side_by_side(&asked, Some(&reference()));
    assert_eq!(shown.len(), 2);
    let mut verdicts = vec![];
    for (r, s) in renderers.iter().zip(&shown) {
        assert!(s.outputs.is_ok(), "{}: {:?}", r.name(), s.outputs);
        let check = s.check.as_ref().expect("the check is on").as_ref().unwrap_or_else(|e| panic!("{}: {e}", r.name()));
        println!("{}: {}", r.name(), check.said());
        assert_eq!(check.frames, 1);
        verdicts.push(clean(check));
    }
    assert_eq!(verdicts, [true, false], "the plain one clean, the broken one caught");
    // Off: frames, no check.
    let shown = side_by_side(&asked, None);
    assert!(shown.iter().all(|s| s.outputs.is_ok() && s.check.is_none()));
}

#[test]
fn side_by_side_each_renderer_is_checked() {
    let renderers: Vec<Box<dyn Isolated>> = vec![
        Box::new(Renderer::start("plain", || make("spine", false))),
        Box::new(Renderer::start("broken", || make("spine", true))),
    ];
    checked_side_by_side(&renderers);
}

/// Run as a worker when `CHILD` is set (otherwise does nothing).
#[test]
fn child() {
    let Ok(what) = env::var(CHILD) else { return };
    let (name, broken) = what.split_once(' ').map_or((what.as_str(), false), |(n, b)| (n, b == "planted"));
    let name = name.to_string();
    worker::serve(move |_| make(&name, broken)).unwrap();
}

/// A worker serving `what` (see `CHILD`): this test binary run again.
fn start(what: &str) -> Worker {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", mr_testing::test_name(module_path!(), "child").as_str(), "--nocapture", "--test-threads=1"]).env(CHILD, what).stdout(Stdio::null());
    Worker::start(what, command, "")
}

#[test]
fn in_worker_processes_each_renderer_is_checked_here() {
    let renderers: Vec<Box<dyn Isolated>> = vec![Box::new(start("spine")), Box::new(start("spine planted"))];
    checked_side_by_side(&renderers);
}

/// `fly`'s check (what its window does after compiling and after each restart, no window
/// opened): the renderer's first frame checked, the broken one caught both times, the plain
/// one clean both times.
#[test]
fn fly_checks_each_compile_and_restart() {
    let g = graph("spine");
    for broken in [false, true] {
        let mut r = Renderer::start("flown", move || make("spine", broken));
        for compile in ["start", "restart"] {
            if compile == "restart" {
                r.restart().wait().unwrap();
            }
            let shown = side_by_side(&[(&r as &dyn Isolated, &g, mr_testing::sized(&g, SIZE))], Some(&reference()));
            let check = shown[0].check.as_ref().unwrap().as_ref().unwrap();
            println!("broken {broken}, {compile}: {}", check.said());
            assert_eq!(clean(check), !broken, "broken {broken}, {compile}: {}", check.said());
        }
    }
}

/// What a check measured over all its outputs: the elements equal and in all, and the largest
/// difference in rounding steps (`None`: no difference of a kind counted in steps).
fn measured(check: &Check) -> (usize, usize, Option<u64>) {
    let mut largest = None;
    for k in check.compared.iter().flat_map(|o| &o.kinds) {
        assert!(!k.steps.is_empty(), "a difference not counted in rounding steps: {}", check.said());
        largest = largest.max(k.largest);
    }
    (
        check.compared.iter().map(|o| o.equal).sum(),
        check.compared.iter().map(|o| o.total).sum(),
        largest,
    )
}

/// Each pipeline may be given a reference of its own: the plain spine against the plain
/// reference and the column march against its own (derived from it), in one call; the
/// plain one equal, the other closer to its own than the same pipeline against the plain
/// reference.
#[test]
fn each_pipeline_is_checked_against_its_own_reference() {
    let (plain, post) = (graph("spine"), graph("columns"));
    let post_ref = mr_parts::pipeline::reference_of(&mr_parts::library(), &post).unwrap();
    let plain_ref = reference();
    let renderers: Vec<Box<dyn Isolated>> = vec![
        Box::new(Renderer::start("plain", || make("spine", false))),
        Box::new(Renderer::start("columns", || make("columns", false))),
    ];
    let asked = [
        (&*renderers[0], &plain, mr_testing::sized(&plain, SIZE), Some(&plain_ref)),
        (&*renderers[1], &post, mr_testing::sized(&post, SIZE), Some(&post_ref)),
    ];
    let shown = side_by_side_each(&asked);
    let checks: Vec<&Check> = shown.iter().map(|s| s.check.as_ref().expect("checked").as_ref().expect("no error")).collect();
    for (r, c) in renderers.iter().zip(&checks) {
        println!("{}: {}", r.name(), c.said());
    }
    assert!(clean(checks[0]));
    let own = measured(checks[1]);
    let crossed = [(&*renderers[1], &post, mr_testing::sized(&post, SIZE), Some(&plain_ref))];
    let shown = side_by_side_each(&crossed);
    let other = measured(shown[0].check.as_ref().unwrap().as_ref().unwrap());
    println!("measured (equal, total, largest step): own reference {own:?}, the plain one {other:?}");
    assert!(own.0 > other.0 && own.2 < other.2);
}

/// An odd size: the centre column's rays lie in a face's plane, the corner case contact.
const ODD: [u32; 2] = [33, 21];

/// One frame of `g`, compiled with `lib` and at [`ODD`], checked against the reference.
fn odd(g: &Graph, lib: &Library) -> Checked {
    let mut c = Checked::new(mr_testing::fed(compiled(g, lib).unwrap()), g, Some(&reference()));
    c.set_size(ODD).unwrap();
    assert_eq!(c.not_checked, None);
    c.frame().unwrap();
    c
}

#[test]
fn the_reference_is_set_to_the_corner_cases_the_pipeline_states() {
    for (name, lib) in [("spine", mr_parts::library()), ("spine-async", mr_parts::library())] {
        let c = odd(&graph(name), &lib);
        let check = c.check().unwrap();
        println!("{name}: {}", check.said());
        assert!(check.said().contains("contact = step (set on cells)"), "{name}: {}", check.said());
        if name == "spine" {
            assert!(clean(check), "{}", check.said());
        }
    }
    // Out of reach, the same: the program is asked what its nodes state.
    let g = graph("spine");
    let given = || mr_parts::sized(&g, ODD).unwrap().into_iter().chain(mr_testing::sized(&g, SIZE).into_iter().skip(sized(&g).len())).collect::<Vec<_>>();
    let renderers: [Box<dyn Isolated>; 2] = [Box::new(Renderer::start("thread", || make("spine", false))), Box::new(start("spine"))];
    let asked: Vec<_> = renderers.iter().map(|r| (&**r, &g, given())).collect();
    for s in side_by_side(&asked, Some(&reference())) {
        let check = s.check.unwrap().unwrap();
        assert!(clean(&check) && check.cases.set[0].1 == "step", "{}", check.said());
    }
}

/// `g` seen from an eye in a plane between columns of cells, looking along it: the centre
/// column's rays run in the faces on it, which the cells on both sides share.
fn in_a_plane(g: &Graph) -> Graph {
    let mut plane = g.clone();
    for (field, value) in [("x", 16.0), ("y", 12.0), ("z", -10.0), ("tx", 16.0), ("ty", 4.0), ("tz", 16.0)] {
        mr_testing::set_field(&mut plane, "view", field, Some(value));
    }
    assert_ne!(g, &plane);
    plane
}

/// The frame's nearest-wins scatter keeps the first face of those met at once, as its API
/// states; the reference, set to the same, gives the same image also where rays run in the plane
/// between cells, where its own default gives another.
#[test]
fn a_scatters_tie_is_adopted_by_the_reference() {
    let lib = mr_parts::library();
    let c = odd(&in_a_plane(&graph("faces.rs")), &lib);
    let check = c.check().unwrap();
    assert!(check.said().contains("tie = first (set on cells)"), "{}", check.said());
    assert!(clean(check), "{}", check.said());
    let mut first = reference();
    for n in first.nodes.iter_mut().filter(|n| n.component == "cell_walk") {
        n.knobs.push(("tie".into(), 1.0));
    }
    let c = odd(&in_a_plane(&first), &lib);
    assert!(!clean(c.check().unwrap()), "the pose meets no tie");
    let c = odd(&graph("faces raster.place=gpu shade.place=gpu"), &lib);
    assert!(c.check().unwrap().said().contains("tie = any: free"), "{}", c.check().unwrap().said());
}

/// The plain reference renderer has no mesh: it decides none of the cases a pipeline with one
/// states, and reads not its input. Checked against the reference derived from its own nodes
/// ([`mr_parts::pipeline::reference_of`]), every case the pipeline's nodes state is one that graph
/// decides, set on it or left free, and the result is clean.
#[test]
fn a_mesh_pipelines_cases_are_decided_by_its_reference_graph() {
    let lib = mr_parts::library();
    for name in ["mesh", "spine-mesh"] {
        let g = graph(name);
        let named = mr_parts::pipeline::reference_of(&lib, &g).unwrap_or_else(|e| panic!("{name}: {e}"));
        let stated = compiled(&g, &lib).unwrap().stated();
        assert!(checked(&g, &lib, true).unwrap().not_checked.is_some_and(|why| why.contains("node `mesh")), "{name}");
        let plain = mr_core::check::adopt(&lib, &stated, &reference()).1;
        assert!(!plain.undeclared.is_empty(), "{name}: {plain}");
        let mut c = Checked::new(mr_testing::fed(compiled(&g, &lib).unwrap()), &g, Some(&named));
        c.set_size(SIZE).unwrap();
        for _ in 0..FRAMES {
            c.frame().unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
        let check = c.check().unwrap_or_else(|| panic!("{name}: {:?}", c.not_checked));
        println!("{name}: {}", check.said());
        assert!(check.cases.undeclared.is_empty() && check.cases.set.iter().any(|(case, ..)| case == "edge"), "{name}: {}", check.said());
        assert!(check.cases.free.iter().any(|(case, _)| case == "overlap"), "{name}: {}", check.said());
        assert!(clean(check), "{name}: {}", check.said());
    }
}

#[test]
fn a_case_stated_two_ways_leaves_the_default_and_one_unknown_is_named() {
    let g = graph("spine");
    let lib = mr_parts::library();
    let plain = compiled(&g, &lib).unwrap().stated();
    let one = plain.iter().find(|s| s.case == "contact").expect("a node states it");
    // A node of the pipeline stating nothing states another mode of that case, as the
    // reference names it.
    let name = g
        .nodes
        .iter()
        .find_map(|n| {
            let (name, make) = lib.listed(&n.component)?;
            let c = make();
            (c.cases.keeps.is_empty() && mr_core::meta::meaning(&lib, &c) == Some(mr_core::Meaning::Compared)).then_some(*name)
        })
        .expect("a technique stating nothing");
    let (case, mode) = reference()
        .nodes
        .iter()
        .find_map(|n| {
            let c = lib.component(&n.component)?;
            let decl = c.cases.decides.iter().find(|d| d.knob == one.case)?;
            let modes = c.knobs.iter().find(|k| k.name == decl.knob)?.modes;
            Some((decl.knob, modes.iter().find(|m| m.name != one.mode)?.name))
        })
        .expect("the reference decides it");
    // The library with that node's component stating `keeps`.
    let planted = |keeps: Keeps| {
        let mut lib = mr_parts::library();
        let make = &mut lib.components_mut().iter_mut().find(|(n, _)| *n == name).expect("found").1;
        let original = make.clone();
        *make = mr_core::component_maker(move || {
            let mut c = original();
            c.cases.keeps = vec![keeps];
            c
        });
        lib
    };
    let two = planted(Keeps { case, mode, ..Default::default() });
    let c = odd(&g, &two);
    let check = c.check().unwrap();
    println!("two: {}", check.said());
    let (named, who) = &check.cases.disagree[0];
    assert_eq!((named.as_str(), who.len(), check.cases.set.len()), (case, 2, plain.len() - 1));
    assert!(check.said().contains(&format!("{} by {}", one.mode, one.node)) && check.said().contains(&format!("{mode} by ")), "{}", check.said());
    assert!(!clean(check), "the default is not what the walk keeps: {}", check.said());
    let unknown = planted(Keeps { case: "nobody's", mode: "either", ..Default::default() });
    let c = odd(&g, &unknown);
    let check = c.check().unwrap();
    assert!(clean(check) && check.said().contains("nobody's = either: no reference node declares it"), "{}", check.said());
}
