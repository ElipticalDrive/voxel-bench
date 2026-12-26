//! A renderer written as a Rust program (`mr_core::structure`): every shipped one builds, runs
//! breaking no rule (its picture is given no score), and is as the converter writes the structure
//! it builds, so what the converter writes builds an equal structure; so for a structure of made-up
//! names holding everything a program can state; and what the builder names, takes and refuses of
//! its own. Named settings given a program (a node's component and unit, a knob, an input's field)
//! are applied to what it built: the spine placed on the GPU by them is the program placing it
//! there, picture and structure; what names nothing there is refused by name, with what there is.
use mr_core::{
    Component, BuiltStructure, KnobDecl, Options, Topology, UnitSpec,
    structure::{EdgeSpec, Gate, Node, NodeSpec, Settings, Structure, written},
    source::{Call, Place, Places},
};
use mr_testing::{end, gated, input_node, link, node_of};

#[path = "programs/every-statement.rs"]
mod every_statement;

/// Every shipped program compiles and runs, the world it is fed changing every frame: no frame
/// fails and no output is missing. What its picture is worth is nobody's to say here.
#[test]
fn every_shipped_program_runs() {
    const FRAMES: usize = 3;
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let shipped = mr_testing::shipped();
    let ran = mr_core::check::each_at_once(&shipped, |(name, g)| -> Result<bool, String> {
        let wait = Options { builds: mr_core::Builds::Wait, ..Options::default() };
        let Some(made) = mr_testing::compiled(g, &lib, wait) else {
            println!("{name}: its devices cannot be opened here");
            return Ok(false);
        };
        let mut fed = mr_testing::fed(made.map_err(|e| format!("{name}: {}", mr_core::compile::said(&e)))?);
        if fed.feeder.feeds("world") {
            fed.feeder.set("world", "edits", 24.0)?;
        }
        for f in 0..FRAMES {
            let out = mr_testing::frame_stored(&mut fed, [64, 40]).map_err(|e| format!("{name}, frame {f}: {e}"))?;
            if out.len() != g.outputs.len() || out.iter().any(|o| o.1.is_empty()) {
                return Err(format!("{name}, frame {f}: an output is missing or holds nothing"));
            }
        }
        Ok(true)
    });
    let failed: Vec<&String> = ran.iter().filter_map(|r| r.as_ref().err()).collect();
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(ran.iter().filter(|r| matches!(r, Ok(true))).count() >= 2, "hardly one ran");
}

/// The structure a program builds.
fn built(program: fn(&Structure)) -> BuiltStructure {
    let s = Structure::default();
    program(&s);
    s.built_in(&mr_parts::library()).unwrap()
}

#[test]
fn every_shipped_program_builds_and_is_what_the_converter_writes_of_its_structure() {
    let programs = mr_parts::programs();
    assert!(!programs.is_empty());
    let mut wrong = vec![];
    for p in &programs {
        assert_eq!(p.built().unwrap(), built(p.program), "{}", p.name);
        if p.description().is_empty() {
            wrong.push(format!("programs/{}.rs: no head comment saying what it is", p.name));
        }
        if p.rewritten().unwrap() != p.text {
            wrong.push(format!("programs/{0}.rs: not as the converter writes it: run `multirenderer program {0} crates/mr-parts/programs`", p.name));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// One program stands for one structure: no two shipped ones build the same nodes, by name and node
/// type, joined by the same edges with the same marks, whatever components run them, where, and at
/// what knobs and fields.
#[test]
fn no_two_shipped_programs_stand_for_one_structure() {
    let lib = mr_parts::library();
    let made = lib.made();
    let mut stands = std::collections::BTreeMap::new();
    let mut same = vec![];
    for p in mr_parts::programs() {
        let g = p.built().unwrap();
        let of = |component: &str| made.part(component).and_then(|c| made.type_name(c)).unwrap_or_else(|| panic!("{}: `{component}` is of no type", p.name));
        let mut nodes: Vec<(String, String)> = g.nodes.iter().map(|n| (n.id.clone(), of(&n.component).to_string())).collect();
        nodes.extend(g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())));
        nodes.extend(g.groups.iter().map(|x| (x.name.clone(), x.ty.clone())));
        let mut edges: Vec<_> = g.edges.iter().map(|e| (e.from.to_string(), e.to.to_string(), Some((e.timing(), e.fuse == Some(false))))).collect();
        edges.extend(g.outputs.iter().map(|(name, from)| (from.to_string(), name.clone(), None)));
        edges.extend(g.groups.iter().flat_map(|x| x.members.iter().map(|(m, from)| (from.to_string(), format!("{}.{m}", x.name), None))));
        nodes.sort();
        edges.sort();
        if let Some(other) = stands.insert((nodes, edges), p.name) {
            same.push(format!("{other} and {}", p.name));
        }
    }
    assert!(same.is_empty(), "one structure, two programs: {same:?}");
}

/// A program stating everything one can is written again, word for word, from the structure it
/// builds: nothing it states is lost on the way.
#[test]
fn everything_a_program_states_is_written_again() {
    let p = mr_parts::Written { name: "every-statement", text: include_str!("programs/every-statement.rs"), program: mr_core::structure::build::<every_statement::Renderer> };
    assert_eq!(p.rewritten().unwrap(), p.text);
}

fn set(values: &[(&str, f64)]) -> Vec<(String, f64)> {
    values.iter().map(|(n, v)| (n.to_string(), *v)).collect()
}

/// The topology of the one unit `dev_dev1`.
fn on_both() -> Topology {
    Topology { units: vec![UnitSpec::on("dev_dev1", &["dev", "dev1"])], ..Topology::default() }
}

/// The example of the module's documentation.
#[test]
fn the_example_builds_what_it_says() {
    let s = Structure::default();
    let k = s.unit(&["dev", "dev1"]);
    let view = s.input("some category").named("view").field("x", 1);
    let cam = s.node("some_camera").named("cam").knob("tilt", 0.5);
    let walk = s.node("some_walk").within(k).api("some_api").on(&["dev1"]);
    cam.read("pose", view);
    walk.read("eye", cam.out("eye")).late();
    walk.read("rays", cam.out("rays")).asynchronous().knob("waiting", f64::INFINITY);
    walk.read("more", cam.out("more")).observe("seen").gate(Gate::default().knob("latency", 20));
    s.output(walk.out("hits")).named("shown");
    let (unit, api, on) = (Some("dev_dev1".into()), Some("some_api".into()), vec!["dev1".into()]);
    let gates = vec![gated(&[("latency", 20.0)])];
    let want = BuiltStructure {
        topology: on_both(),
        inputs: vec![input_node("view", "some category", &[("x", 1.0)])],
        nodes: vec![
            NodeSpec { knobs: set(&[("tilt", 0.5)]), ..node_of("cam", "some_camera") },
            NodeSpec { unit, api, on, ..node_of("some_walk", "some_walk") },
        ],
        edges: vec![
            link("view", "cam.pose"),
            EdgeSpec { late: true, ..link("cam.eye", "some_walk.eye") },
            EdgeSpec { asynchronous: true, knobs: set(&[("waiting", f64::INFINITY)]), ..link("cam.rays", "some_walk.rays") },
            EdgeSpec { observe: Some("seen".into()), gates, ..link("cam.more", "some_walk.more") },
        ],
        outputs: vec![("shown".into(), end("some_walk.hits"))],
        ..BuiltStructure::default()
    };
    assert_eq!(s.built().unwrap(), want);
}

/// The names given stand; an object given none is named after what it is, numbered from 2 where
/// that is taken, by a name given anywhere or by an object created before.
#[test]
fn an_object_given_no_name_is_named_after_what_it_is() {
    let s = Structure::default();
    let k = s.unit(&["dev", "dev1"]);
    let view = s.input("some category");
    let a = s.node("walk").within(k);
    let b = s.node("walk");
    s.node("store").named("walk2");
    a.read("view", view);
    b.read("hits", a.out("hits")).observe("hits");
    s.output(b.out("hits"));
    s.output(view);
    let want = BuiltStructure {
        topology: on_both(),
        inputs: vec![input_node("some_category", "some category", &[])],
        nodes: vec![NodeSpec { unit: Some("dev_dev1".into()), ..node_of("walk", "walk") }, node_of("walk3", "walk"), node_of("walk2", "store")],
        edges: vec![link("some_category", "walk.view"), EdgeSpec { observe: Some("hits".into()), ..link("walk.hits", "walk3.hits") }],
        outputs: vec![("hits2".into(), end("walk3.hits")), ("some_category".into(), end("some_category"))],
        ..BuiltStructure::default()
    };
    assert_eq!(s.built().unwrap(), want);
}

/// A knob's value is also a mode's name, as the library declares it.
#[test]
fn a_knob_takes_the_name_of_a_mode() {
    let lib = mr_parts::library();
    let modes = |name: &'static str| {
        let knobs = lib.component(name).map_or(vec![], |c| c.knobs);
        knobs.into_iter().find_map(move |k| Some((name, k.name, *k.modes.first()?)))
    };
    let (component, knob, mode) = lib
        .components()
        .iter()
        .find_map(|(name, _)| modes(name))
        .expect("a knob with modes");
    let s = Structure::default();
    s.node(component).knob(knob, mode.name);
    assert_eq!(s.built_in(&lib).unwrap().nodes[0].knobs, [(knob.to_string(), mode.value)]);
    // Without the library a name is no value.
    assert!(s.built().unwrap_err().contains(mode.name));
}

#[test]
fn what_no_structure_is_is_refused() {
    let refused = |build: &dyn Fn(&Structure), says: &str| {
        let s = Structure::default();
        build(&s);
        let e = s.built().unwrap_err();
        assert!(e.contains(says), "{e}");
    };
    refused(&|s| { s.node("a").named("x"); s.input("b").named("x"); }, "more than one input node, node or group named `x`");
    refused(&|s| { s.unit(&["a"]).named("x"); s.unit(&["b"]).named("x"); }, "more than one unit named `x`");
    refused(
        &|s| {
            let n = s.node("a");
            n.read("in", n.out("out")).observe("x");
            s.output(n.out("out")).named("x");
        },
        "more than one output or observed edge named `x`",
    );
    refused(&|s| { let n = s.node("a"); n.read("in", n.out("out")).late().iterated(); }, "marked more than once");
    for name in ["two words", "a.b", "a=b", ""] {
        refused(&|s| { s.node("a").named(name); }, &format!("`{name}`: a name is one word without `.` or `=`"));
        refused(&|s| { s.unit(&["a"]).named(name); }, "a name is one word");
        refused(&|s| { s.output(s.node("a").out("out")).named(name); }, "a name is one word");
        refused(&|s| { let n = s.node("a"); n.read("in", n.out("out")).observe(name); }, "a name is one word");
    }
    refused(&|s| { let n = s.node("a"); n.read("in", n.out("out")).gate(Gate::default().knob("latency", "soon")); }, "soon");
    let other = Structure::default();
    let theirs = other.node("a");
    let s = Structure::default();
    s.output(s.node("a").out("out"));
    theirs.read("in", s.node("b").out("out"));
    assert!(other.built().unwrap_err().contains("another structure"));
    // A structure no program builds is written as none, and says why where it is said.
    let whole = || BuiltStructure { nodes: vec![node_of("a", "b")], edges: vec![link("a.out", "a.in")], ..BuiltStructure::default() };
    type Change = fn(&mut BuiltStructure);
    let changes: [(Change, &str); 8] = [
        (|g| g.edges[0].from = end("c.d"), "no node is named `c`"),
        (|g| g.nodes[0].unit = Some("k".into()), "no unit is named `k`"),
        (|g| g.nodes.push(node_of("a", "b")), "more than one input node, node or group named `a`"),
        (|g| g.nodes[0].id = "two words".into(), "a name is one word"),
        (|g| (g.edges[0].late, g.edges[0].iterated) = (true, true), "marked more than once"),
        (|g| (g.edges[0].observe, g.outputs) = (Some("x".into()), vec![("x".into(), end("a.out"))]), "more than one output or observed edge named `x`"),
        (|g| g.checked = true, "only the system sets"),
        (|g| g.without.push(("a".into(), vec!["lighting"])), "only the system sets"),
    ];
    assert!(written(&whole(), "", |_| None).is_ok());
    for (change, says) in changes {
        let mut g = whole();
        change(&mut g);
        let e = written(&g, "", |_| None).unwrap_err();
        assert!(e.contains(says), "{e}");
        assert!(g.to_string().contains(&e), "{g}");
    }
}

/// A function of a program: what it creates has its own line.
fn made_inside<'s>(s: &'s Structure, line: &mut u32) -> Node<'s> {
    *line = line!() + 1;
    s.node("some_part")
}

/// One that passes its caller's line through.
#[track_caller]
fn made_for_the_caller(s: &Structure) -> Node<'_> {
    s.node("some_part")
}

/// Everything created or changed through the API says the line of the call that did it.
#[test]
fn what_a_program_makes_knows_the_line_that_made_it() {
    let here = |at: Option<Place>| at.map(|p| (p.file, p.line));
    let at = |line: u32| Some((file!(), line));
    let s = Structure::default();
    let (k, unit) = (s.unit(&["dev"]), line!());
    let (view, input) = (s.input("some category"), line!());
    let (cam, node) = (s.node("some_camera").named("cam").knob("tilt", 1), line!());
    let (walk, chained) = (
        s.node("some_walk")
            .named("walk")
            .knob("steps", 2),
        line!() - 3,
    );
    let (both, group) = (s.group("some members").named("both"), line!());
    let (edge, read) = (walk.read("eye", cam.out("eye")), line!());
    let gated = line!() + 1;
    edge.gate(Gate::default().knob("latency", 20)).observe("seen");
    cam.read("pose", view);
    cam.knob("tilt", 3); let set = line!();
    both.member("near", cam.out("near")); let member = line!();
    k.cores(2); let cores = line!();
    s.default_unit(k); let default = line!();
    let shown = s.output(walk.out("hits")); let output = line!();
    shown.named("image"); let named = line!();
    let mut inside = 0;
    made_inside(&s, &mut inside).named("inside");
    made_for_the_caller(&s).named("passed"); let passed = line!();
    let g = s.built().unwrap();

    let node_named = |id: &str| &g.nodes.iter().find(|n| n.id == id).unwrap().places;
    assert_eq!(here(node_named("cam").made), at(node));
    assert_eq!(here(node_named("cam").said(Call::Knob, "tilt")), at(set), "the call that set it last");
    assert_eq!(here(node_named("cam").said(Call::Named, "")), at(node));
    assert_eq!(node_named("cam").said(Call::Knob, "roll"), None);
    assert_eq!(here(node_named("walk").made), at(chained), "where the chain began");
    assert_eq!(here(node_named("walk").said(Call::Knob, "steps")), at(chained + 2));
    assert_eq!(here(node_named("inside").made), at(inside));
    assert_eq!(here(node_named("passed").made), at(passed));
    assert_eq!(node_named("passed").to_string(), format!("at {}:{passed}", file!()));
    let unit_of = &g.topology.units[0].places;
    assert_eq!((here(unit_of.made), here(unit_of.said(Call::Cores, ""))), (at(unit), at(cores)));
    assert_eq!(here(g.inputs[0].places.made), at(input));
    let group_of = &g.groups[0].places;
    assert_eq!((here(group_of.made), here(group_of.said(Call::Member, "near"))), (at(group), at(member)));
    let edge = &g.edges[0];
    assert_eq!((here(edge.places.made), here(edge.places.said(Call::Observe, ""))), (at(read), at(gated)));
    let gate = &edge.gates[0].places;
    assert_eq!((here(gate.made), here(gate.said(Call::Knob, "latency"))), (at(gated), at(gated)));
    assert_eq!(here(g.places.said(Call::Output, "image")), at(output));
    assert_eq!(here(g.places.said(Call::Named, "image")), at(named));
    assert_eq!(here(g.places.said(Call::DefaultUnit, "")), at(default));
}

/// Where a structure was said is no part of what it is; what no program made says so.
#[test]
fn structures_equal_but_for_their_places_are_equal() {
    let one = mr_testing::built(|s| _ = s.node("some_part").knob("k", 1));
    let other = mr_testing::built(|s| {
        s.node("some_part").knob("k", 1);
    });
    assert_ne!(one.nodes[0].places.made, other.nodes[0].places.made);
    assert_eq!(one, other);
    let mut by_none = one.clone();
    by_none.nodes[0].places = Places::default();
    assert_eq!(by_none, one);
    assert_eq!(by_none.nodes[0].places.to_string(), "by no program");
}

#[test]
fn every_node_of_a_shipped_program_was_made_in_its_file() {
    for p in mr_parts::programs() {
        let file = format!("crates/mr-parts/programs/{}.rs", p.name);
        for n in &p.built().unwrap().nodes {
            let at = n.places.made.unwrap_or_else(|| panic!("{}: {} has no place", p.name, n.id));
            assert!(at.file.ends_with(&file), "{}: {} at {at}", p.name, n.id);
            let line = p.text.lines().nth(at.line as usize - 1).unwrap();
            let (_, value) = mr_parts::PLACED.iter().find(|(c, _)| *c == n.component).unwrap();
            assert!(line.contains(&format!("s.add({value})")), "{}: {} at {at}: {line}", p.name, n.id);
        }
    }
}

/// The shipped program `name`'s structure given the settings `words`.
fn given(name: &str, words: &[&str]) -> Result<BuiltStructure, String> {
    let settings = Settings::parse(words.iter().copied())?;
    mr_parts::program(name).unwrap().built_with(&settings)
}

#[test]
fn the_spine_placed_on_the_gpu_by_settings_is_the_spine_with_those_nodes_in_a_gpu_unit() {
    let spine = mr_testing::unasked("spine");
    for placed in [&["walk", "prim", "shade"][..], &["cam", "store", "walk", "prim", "shade"]] {
        let words: Vec<String> = placed.iter().map(|n| format!("{n}.place=gpu")).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let g = given("spine", &words).unwrap();
        let units: Vec<(&str, &[String])> = g.topology.units.iter().map(|u| (u.name.as_str(), &u.devices[..])).collect();
        assert_eq!(units, [("gpu", &["gpu".to_string()][..])], "{words:?}");
        for n in &g.nodes {
            assert_eq!(n.unit.as_deref(), placed.contains(&n.id.as_str()).then_some("gpu"), "{words:?}: {}", n.id);
        }
        // But for the units, the spine: one structure.
        let mut unplaced = g.clone();
        unplaced.topology = spine.topology.clone();
        unplaced.nodes.iter_mut().for_each(|n| n.unit = None);
        assert_eq!(unplaced, spine, "{words:?}");
    }
}

#[test]
fn a_setting_chooses_a_component_of_the_node_s_type_a_knob_and_a_field() {
    let g = given("spine", &["shade=sky_shade", "walk=brute_walk", "view.w=64", "view.w=32"]).unwrap();
    let node = |id: &str| g.nodes.iter().find(|n| n.id == id).unwrap().component.clone();
    assert_eq!((node("shade"), node("walk")), ("sky_shade".to_string(), "brute_walk".to_string()));
    assert!(g.inputs[0].fields.contains(&("w".to_string(), 32.0)), "{:?}", g.inputs[0].fields);
    // The structure is the same: what each node runs is all that changed.
    let spine = mr_testing::unasked("spine");
    assert_eq!((g.edges.len(), g.nodes.len()), (spine.edges.len(), spine.nodes.len()));
    // An output's connection is no setting.
    assert_eq!(given("spine", &["image=none"]).unwrap(), spine);
}

#[test]
fn a_setting_naming_nothing_there_is_refused_by_name_with_what_there_is() {
    let refused = |words: &[&str]| given("spine", words).unwrap_err();
    let cases = [
        (&["shadd=face_shade"][..], "no node or input node `shadd` (there are: cam, store, walk, prim, shade, view, world)"),
        (&["shade=no_such_shade"], "no component `no_such_shade` (there are: "),
        (&["shade=lit_shade"], "`lit_shade` is of node type `lit_shading`, the node of node type `shading`"),
        (&["walk.place=nowhere"], "no unit `nowhere` (units: none; device slots: "),
        (&["view=face_shade"], "`view` is an input node, which runs no component"),
        (&["view.w=wide"], "a field's value is a number, not `wide`"),
    ];
    for (words, said) in cases {
        let e = refused(words);
        assert!(e.contains(said), "{words:?}: {e}");
        assert!(e.contains(&format!("`{}`", words[0])), "{words:?}: {e}");
    }
    assert!(Settings::parse(["=x"]).is_err() && Settings::parse(["n.=x"]).is_err());
}

/// `place` names a node's unit: a component's knob of that name cannot be set by name.
#[test]
fn a_knob_named_place_cannot_be_set_by_name() {
    fn placed() -> Component {
        let c = Component::new("Gives nothing.", mr_core::node_maker(|_| unimplemented!()));
        Component { knobs: vec![KnobDecl { name: "place", ..Default::default() }], ..c }
    }
    let mut a = mr_parts::assembled(|s| _ = s.own_node("some_placed", placed).named("n")).unwrap();
    let e = Settings::parse(["n.place=gpu"]).unwrap().apply(&mut a.structure, &a.library, &[]).unwrap_err();
    assert!(e.contains("declares a knob `place`, which cannot be set by name"), "{e}");
}

/// The time limit the system gives a node whose calls a device's host submits is the node's: it
/// stays as the component and the place change, and a component with none has it refused.
#[test]
fn a_time_limit_is_the_node_s_whatever_it_runs_and_wherever() {
    let node = |words: &[&str], id: &str| given("spine", words).unwrap().nodes.into_iter().find(|n| n.id == id).unwrap();
    let said = ("time_limit".to_string(), 50.0);
    for words in [
        &["shade.time_limit=50"][..],
        &["shade.time_limit=50", "shade=sky_shade", "shade.place=gpu"],
        &["shade.place=cpu", "shade=sky_shade", "shade.time_limit=50"],
    ] {
        assert!(node(words, "shade").knobs.contains(&said), "{words:?}");
    }
    fn native() -> Component {
        Component::new("Gives nothing.", mr_core::node_maker(|_| unimplemented!()))
    }
    let mut a = mr_parts::assembled(|s| _ = s.own_node("some_native", native).named("n")).unwrap();
    let e = Settings::parse(["n.time_limit=50"]).unwrap().apply(&mut a.structure, &a.library, &[]).unwrap_err();
    assert!(e.contains("`some_native` has no knob `time_limit`"), "{e}");
    // A node whose functions are only called by others makes no call of its own.
    assert!(given("spine", &["walk.time_limit=50"]).unwrap_err().contains("has no knob `time_limit`"));
    let mut wrong = given("spine", &[]).unwrap();
    for value in [-1.0, f64::NAN, f64::INFINITY] {
        wrong.nodes.iter_mut().find(|n| n.id == "shade").unwrap().knobs = vec![("time_limit".into(), value)];
        let e = mr_core::Program::compile(&wrong, &mr_parts::library()).map(|_| ()).unwrap_err();
        let of_it: Vec<_> = e.iter().filter(|e| e.reason.contains("time_limit")).collect();
        assert!(of_it.len() == 1 && of_it[0].at == "shade" && of_it[0].reason.contains("milliseconds"), "{e:?}");
    }
}

/// A knob the program wrote belongs to the component it wrote it for: another chosen by a
/// setting keeps those it declares, whichever order the settings come in; a knob a setting names
/// that the chosen component lacks is refused by name.
#[test]
fn a_component_chosen_by_a_setting_drops_the_program_s_knobs_it_lacks() {
    let disc = |g: &BuiltStructure| g.nodes.iter().find(|n| n.id == "disc").unwrap().clone();
    let first = given("discover-incremental", &["disc=quadtree_discover", "raster=face_grid", "raster.density=4"]).unwrap();
    let later = given("discover-incremental", &["raster.density=4", "raster=face_grid", "disc=quadtree_discover"]).unwrap();
    assert_eq!(first, later);
    let d = disc(&first);
    assert_eq!((d.component.as_str(), &d.knobs[..]), ("quadtree_discover", &[][..]));
    assert_eq!(first.nodes.iter().find(|n| n.id == "raster").unwrap().knobs, [("density".to_string(), 4.0)]);
    assert!(disc(&given("discover-incremental", &[]).unwrap()).knobs.iter().any(|(k, _)| k == "sky"));
    for words in [["disc=quadtree_discover", "disc.sky=2"], ["disc.sky=2", "disc=quadtree_discover"]] {
        let e = given("discover-incremental", &words).unwrap_err();
        assert!(e.contains("`disc.sky=2`: `quadtree_discover` has no knob `sky`"), "{words:?}: {e}");
    }
    if let Some(p) = mr_testing::compiled(&first, &mr_parts::library(), Options::default()) {
        p.unwrap_or_else(|e| panic!("{e:?}"));
    }
}

/// What an input holds is asked by its name as the program wrote it; one of a type of members
/// stands as its members, and asked by its written name it names each of them, which answer.
#[test]
fn an_input_of_members_asked_by_its_written_name_names_its_members() {
    let a = mr_parts::program("spine").unwrap().assembled().unwrap();
    let held = |name: &str| mr_parts::input_held(&a.structure, &a.library, name);
    let names = mr_parts::inputs_of(&a.structure).into_iter().map(|i| i.0);
    let members: Vec<String> = names.filter(|n| n.starts_with("world.")).collect();
    assert!(members.len() > 1, "{members:?}");
    let e = held("world").unwrap_err();
    assert!(e.starts_with("input node `world` stands as its members"), "{e}");
    for m in &members {
        assert!(e.contains(&format!("`{m}`")), "{m}: {e}");
        held(m).unwrap_or_else(|e| panic!("{m}: {e}"));
    }
    assert!(held("view").is_ok());
    assert_eq!(held("worl").unwrap_err(), "no input node `worl`");
}
