//! A renderer written as a Rust program (`mr_core::structure`): every shipped one builds, and
//! is as the converter writes the graph it builds, so what the converter writes builds an equal
//! graph; so for a graph of made-up names holding everything graph text can say; and what the
//! builder names, takes and refuses of its own.
use mr_core::{
    Graph,
    source::{Call, Place},
    structure::{Gate, Node, Structure, written},
};

#[path = "programs/every-statement.rs"]
mod every_statement;

/// The graph a program builds.
fn built(program: fn(&Structure)) -> Graph {
    let s = Structure::default();
    program(&s);
    s.graph_in(&mr_parts::library()).unwrap()
}

/// The text of the program the converter writes of the graph text `text`.
fn converted(text: &str) -> String {
    let description: String = text.lines().map_while(|l| l.strip_prefix('#')).map(|l| format!("{}\n", l.trim())).collect();
    written(&Graph::parse(text).unwrap(), &description).unwrap()
}

#[test]
fn every_shipped_program_builds_and_is_what_the_converter_writes_of_its_graph() {
    let programs = mr_parts::programs();
    assert!(!programs.is_empty());
    let mut wrong = vec![];
    for p in &programs {
        let (graph, text) = (built(p.program), p.graph_text().unwrap());
        assert_eq!(p.graph().unwrap(), graph, "{}", p.name);
        assert_eq!(Graph::parse(&text).unwrap(), graph, "{}", p.name);
        // Read by its name and by its file.
        let file = format!("{}/programs/{}.rs", env!("CARGO_MANIFEST_DIR"), p.name);
        assert_eq!(mr_parts::graph_text(p.name).unwrap(), text);
        assert_eq!(mr_parts::graph_text(file).unwrap(), text);
        if !text.starts_with("# ") {
            wrong.push(format!("programs/{}.rs: no head comment saying what it is", p.name));
        }
        if converted(&text) != p.text {
            wrong.push(format!("programs/{0}.rs: not as the converter writes it: run `multirenderer program {0} crates/mr-parts/programs`", p.name));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn everything_graph_text_says_a_program_says() {
    let text = include_str!("programs/every-statement.graph");
    let graph = Graph::parse(text).unwrap();
    assert_eq!(built(every_statement::program), graph);
    assert_eq!(include_str!("programs/every-statement.rs"), converted(text));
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
    let text = "kernel dev_dev1 = dev,dev1\ninput view : some category x=1\n\
                node cam = some_camera tilt=0.5\nnode some_walk = some_walk in dev_dev1 api some_api on dev1\n\
                edge view -> cam.pose\nedge cam.eye -> some_walk.eye late\n\
                edge cam.rays -> some_walk.rays async waiting=inf\n\
                edge cam.more -> some_walk.more observe seen gate latency=20\noutput shown = some_walk.hits\n";
    assert_eq!(s.graph().unwrap(), Graph::parse(text).unwrap());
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
    let text = "kernel dev_dev1 = dev,dev1\ninput some_category : some category\n\
                node walk = walk in dev_dev1\nnode walk3 = walk\nnode walk2 = store\n\
                edge some_category -> walk.view\nedge walk.hits -> walk3.hits observe hits\n\
                output hits2 = walk3.hits\noutput some_category = some_category\n";
    assert_eq!(s.graph().unwrap(), Graph::parse(text).unwrap());
}

/// A knob's value is also a mode's name, as the library declares it, as in graph text.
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
    assert_eq!(s.graph_in(&lib).unwrap().nodes[0].knobs, [(knob.to_string(), mode.value)]);
    // Without the library a name is no value.
    assert!(s.graph().unwrap_err().contains(mode.name));
}

#[test]
fn what_no_structure_is_is_refused() {
    let refused = |build: &dyn Fn(&Structure), says: &str| {
        let s = Structure::default();
        build(&s);
        let e = s.graph().unwrap_err();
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
    refused(&|s| { s.node("a").named("two words"); }, "graph text cannot say");
    refused(&|s| { let n = s.node("a"); n.read("in", n.out("out")).gate(Gate::default().knob("latency", "soon")); }, "soon");
    let other = Structure::default();
    let theirs = other.node("a");
    let s = Structure::default();
    s.output(s.node("a").out("out"));
    theirs.read("in", s.node("b").out("out"));
    assert!(other.graph().unwrap_err().contains("another structure"));
    // A graph naming what is not there is no structure's.
    for (text, says) in [
        ("node a = b\nedge c.d -> a.e", "no node is named `c`"),
        ("node a = b in k", "no unit is named `k`"),
        ("node a = b\nnode a = b", "more than one input node, node or group named `a`"),
    ] {
        let e = written(&Graph::parse(text).unwrap(), "").unwrap_err();
        assert!(e.contains(says), "{e}");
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
    let g = s.graph().unwrap();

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

/// Where a graph was said is no part of what it is; graph text says no place.
#[test]
fn graphs_equal_but_for_their_places_are_equal() {
    let one = mr_testing::built(|s| _ = s.node("some_part").knob("k", 1));
    let other = mr_testing::built(|s| {
        s.node("some_part").knob("k", 1);
    });
    assert_ne!(one.nodes[0].places.made, other.nodes[0].places.made);
    assert_eq!(one, other);
    let read = Graph::parse(&one.to_string()).unwrap();
    assert_eq!(read, one);
    assert_eq!(read.nodes[0].places.to_string(), "by no program");
}

#[test]
fn every_node_of_a_shipped_program_was_made_in_its_file() {
    for p in mr_parts::programs() {
        let file = format!("crates/mr-parts/programs/{}.rs", p.name);
        for n in &p.graph().unwrap().nodes {
            let at = n.places.made.unwrap_or_else(|| panic!("{}: {} has no place", p.name, n.id));
            assert!(at.file.ends_with(&file), "{}: {} at {at}", p.name, n.id);
            let line = p.text.lines().nth(at.line as usize - 1).unwrap();
            assert!(line.contains(&format!("s.node({:?})", n.component)), "{}: {} at {at}: {line}", p.name, n.id);
        }
    }
}
