//! A renderer written as a Rust program (`mr_core::structure`) builds the same graph as graph
//! text saying it: every file of `graphs/` has its program under `programs/`, as the converter
//! writes it, and the two are equal; so for a graph of made-up names holding everything graph
//! text can say; and what the builder names, takes and refuses of its own.
use mr_core::{
    Graph,
    structure::{Gate, Structure, written},
};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[path = "programs/every-statement.rs"]
mod every_statement;

/// The graph a program builds.
fn built(program: fn(&Structure)) -> Graph {
    let s = Structure::default();
    program(&s);
    s.graph_in(&mr_parts::library()).unwrap()
}

#[test]
fn every_shipped_graph_file_has_its_program_building_the_same_graph() {
    let lib = mr_parts::library();
    let programs = mr_parts::programs();
    let mut files: Vec<_> = std::fs::read_dir(format!("{ROOT}/graphs")).unwrap().map(|e| e.unwrap().path()).collect();
    files.retain(|p| p.extension().is_some_and(|x| x == "graph"));
    files.sort();
    assert!(!files.is_empty());
    let mut wrong = vec![];
    for file in &files {
        let name = file.file_stem().unwrap().to_str().unwrap();
        let shown = format!("graphs/{name}.graph");
        let graph = Graph::parse_in(&std::fs::read_to_string(file).unwrap(), &lib).unwrap();
        let again = format!("run `multirenderer program {shown} crates/mr-parts/programs`");
        match programs.iter().find(|p| p.name == name) {
            None => wrong.push(format!("{shown} has no program: {again}")),
            Some(p) if built(p.program) != graph => wrong.push(format!("{shown}: its program builds another graph: {again}")),
            Some(p) if p.text != written(&graph, &shown).unwrap() => {
                wrong.push(format!("{shown}: its program is not as the converter writes it: {again}"))
            }
            Some(_) => {}
        }
    }
    let gone = programs.iter().filter(|p| !files.iter().any(|f| f.file_stem().unwrap() == p.name));
    wrong.extend(gone.map(|p| format!("programs/{}.rs: no graph file of that name", p.name)));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn everything_graph_text_says_a_program_says() {
    let graph = Graph::parse(include_str!("programs/every-statement.graph")).unwrap();
    assert_eq!(built(every_statement::program), graph);
    let text = written(&graph, "crates/mr-parts/tests/programs/every-statement.graph").unwrap();
    assert_eq!(include_str!("programs/every-statement.rs"), text);
}

/// The example of the module's documentation.
#[test]
fn the_example_builds_what_it_says() {
    let s = Structure::default();
    let k = s.kernel(&["dev", "dev1"]);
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
    let k = s.kernel(&["dev", "dev1"]);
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
    refused(&|s| { s.kernel(&["a"]).named("x"); s.kernel(&["b"]).named("x"); }, "more than one kernel named `x`");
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
        ("node a = b in k", "no kernel is named `k`"),
        ("node a = b\nnode a = b", "more than one input node, node or group named `a`"),
    ] {
        let e = written(&Graph::parse(text).unwrap(), "some.graph").unwrap_err();
        assert!(e.contains(says), "{e}");
    }
}
