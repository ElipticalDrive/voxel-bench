//! A renderer written as a Rust program (`mr_core::structure`): every shipped one builds, and
//! is as the converter writes the graph it builds, so what the converter writes builds an equal
//! graph; so for a graph of made-up names holding everything graph text can say; and what the
//! builder names, takes and refuses of its own.
use mr_core::{
    Graph,
    structure::{Gate, Structure, written},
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
        let e = written(&Graph::parse(text).unwrap(), "").unwrap_err();
        assert!(e.contains(says), "{e}");
    }
}
