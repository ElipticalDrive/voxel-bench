//! What data an edge refers to (`mr_core::identity`): a node given two storages of one world at
//! once, or one input holding more than another, is told of for information; two walks over one
//! storage, what is made from a storage beside it, and having several storages are not. Which
//! output passes identity on is asked of every component of the library by what it declares.
use std::any::TypeId;

use mr_core::identity::{Apart, apart};
use mr_core::structure::{BuiltStructure, EdgeSpec};
use mr_core::{Access, Category, Component, Domain, DynNode, EdgeOf, Feature, FnDecl, InputOf, Io, Kind, Library, NodeType, Out, OutputOf, Port, Read, Write, component_maker, node_maker};
use mr_testing::{link, node_of, structure};

struct Never;

impl DynNode for Never {
    fn call(&mut self, _: usize, _: &mut Io) {
        unreachable!("only its declaration is read");
    }
}

/// A component of the type `T`, taking and giving numbers by those names, with these functions.
fn planted<T: 'static>(inputs: &[&'static str], outputs: &[&'static str], functions: Vec<FnDecl>) -> Component {
    let ports = |names: &[&'static str]| names.iter().map(|n| Port::of::<u32>(n).category(NUMBER)).collect();
    let is = Some(TypeId::of::<T>());
    Component { is, inputs: ports(inputs), outputs: ports(outputs), functions, ..Component::new("Planted.", node_maker(|_| Box::new(Never))) }
}

fn once(name: &'static str, reads: Vec<Read>, writes: Vec<Write>) -> FnDecl {
    FnDecl { reads, writes, ..FnDecl::new(name, Domain::Once) }
}

/// The type `T` of those names, its outputs' data of the inputs `of`.
fn typed<T: 'static>(inputs: &[&'static str], outputs: &[&'static str], of: &[&'static str], same: &[&'static str]) -> NodeType {
    let number = EdgeOf::of::<u32>();
    NodeType {
        is: Some(TypeId::of::<T>()),
        inputs: inputs.iter().map(|i| InputOf::new(i, number)).collect(),
        outputs: outputs.iter().map(|o| OutputOf::new(o, number)).collect(),
        of: if inputs.len() > 1 && !of.is_empty() { outputs.iter().map(|o| (*o, of.to_vec())).collect() } else { vec![] },
        same: if same.is_empty() { vec![] } else { vec![same.to_vec()] },
        ..Default::default()
    }
}

/// What a number looks like, and a feature concerning that.
const LOOK: Kind = Kind { name: "look", doc: "planted" };
const NUMBER: Category = Category::new("number", "Planted.").carrying(&[LOOK]);
const SHINE: Feature = Feature { name: "shine", doc: "planted", concerns: &[LOOK] };

struct Source;
struct Store;
struct Walk;
struct Both;
struct Kept;
struct Lit;
struct Unsaid;
struct Meets;

const OUT: Write = Write::Output { port: 0, how: Out::One };
const fn input(input: usize) -> Read {
    Read::Input { input, how: Access::AtAny }
}

/// `lib` with the planted: `source` (gives `out`), `store` (keeps `a`, gives `x` and `y` from its
/// state), `walk` (gives `out` of `a`), `both` (of `a` and `b`), `kept` (keeps `a` and `b`),
/// `lit` (gives `out` of `a`, with the feature `shine` where `b` is bound), `unsaid` (its type
/// states not what `out` is of), and `meets`, expecting `a` and `b` of the same data.
fn with_planted(mut lib: Library) -> Library {
    let keeps = |of: usize| once("keep", (0..of).map(input).chain([Read::State]).collect(), vec![Write::State]);
    let gives = |port: usize| once("give", vec![Read::State], vec![Write::Output { port, how: Out::One }]);
    let (ab, out) = (&["a", "b"][..], &["out"][..]);
    let parts = [
        ("source", planted::<Source>(&[], out, vec![once("give", vec![], vec![OUT])])),
        ("store", planted::<Store>(&["a"], &["x", "y"], vec![keeps(1), gives(0), gives(1)])),
        ("walk", planted::<Walk>(&["a"], out, vec![once("walk", vec![input(0)], vec![OUT])])),
        ("both", planted::<Both>(ab, out, vec![once("join", vec![input(0), input(1)], vec![OUT])])),
        ("kept", planted::<Kept>(ab, out, vec![keeps(2), gives(0)])),
        ("lit", Component { inputs: vec![Port::of::<u32>("a").category(NUMBER), Port::of::<u32>("b").optional().only_with(SHINE)], ..planted::<Lit>(ab, out, vec![once("light", vec![input(0), input(1)], vec![OUT])]) }),
        ("unsaid", planted::<Unsaid>(ab, out, vec![once("join", vec![input(0), input(1)], vec![OUT])])),
        ("meets", planted::<Meets>(ab, out, vec![once("meet", vec![input(0), input(1)], vec![OUT])])),
    ];
    lib.components_mut().extend(parts.map(|(n, c)| (n, component_maker(move || c.clone()))));
    lib.types_mut().extend::<Vec<(&'static str, mr_core::MakeNodeType)>>(vec![
        ("a source", || typed::<Source>(&[], &["out"], &[], &[])),
        ("a store", || typed::<Store>(&["a"], &["x", "y"], &[], &[])),
        ("a walk", || typed::<Walk>(&["a"], &["out"], &[], &[])),
        ("a join", || typed::<Both>(&["a", "b"], &["out"], &["a", "b"], &[])),
        ("a kept join", || typed::<Kept>(&["a", "b"], &["out"], &["a", "b"], &[])),
        ("a lit walk", || typed::<Lit>(&["a", "b"], &["out"], &["a"], &[])),
        ("one unsaid", || typed::<Unsaid>(&["a", "b"], &["out"], &[], &[])),
        ("where two meet", || typed::<Meets>(&["a", "b"], &["out"], &["a"], &["a", "b"])),
    ]);
    lib
}

fn words(all: &[String]) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}

/// The structure of `nodes` (`NAME COMPONENT`) and `edges` (`FROM TO`, `late` after it for one).
fn built(nodes: &[&str], edges: &[&str]) -> BuiltStructure {
    let node = |n: &&str| n.split_once(' ').map(|(id, c)| node_of(id, c)).unwrap();
    let edge = |e: &&str| {
        let words: Vec<&str> = e.split(' ').collect();
        EdgeSpec { late: words.len() > 2, ..link(words[0], words[1]) }
    };
    BuiltStructure { nodes: nodes.iter().map(node).collect(), edges: edges.iter().map(edge).collect(), ..Default::default() }
}

/// Every way two lines meet, each as its line says: what is told is what each input is of and
/// where they part, exactly.
#[test]
fn what_meets_is_told_by_its_lines_alone() {
    const NODES: &[&str] = &[
        "world source", "mesh source", "one store", "two store", "far walk", "near walk", "joined both", "twice both", "copies both", "held kept", "again kept",
        "round both", "own unsaid", "meet meets",
    ];
    const EDGES: &[&str] = &[
        "world.out one.a", "world.out two.a", "one.x far.a", "one.x near.a", "far.out joined.a", "mesh.out joined.b", "far.out twice.a", "near.out twice.b",
        "one.x copies.a", "two.x copies.b", "one.x held.a", "two.x held.b", "one.x again.a", "again.out again.b late", "one.x round.a", "round.out round.b late",
        "one.x own.a", "one.x own.b",
    ];
    let lib = with_planted(Library::new(vec![], vec![], vec![]));
    let told = |a: &str, b: &str| {
        let into = [format!("{a} meet.a"), format!("{b} meet.b")];
        let edges: Vec<&str> = EDGES.iter().copied().chain(into.iter().map(String::as_str)).collect();
        apart(&built(NODES, &edges), &lib)
    };
    let silent = [
        ("far.out", "near.out", "two walks over one storage"),
        ("one.x", "one.y", "two outputs of one storage"),
        ("far.out", "one.y", "a walk beside its storage"),
        ("near.out", "world.out", "what a storage is made from beside a walk over it"),
        ("twice.out", "one.x", "a value joined with itself"),
        ("held.out", "copies.out", "a storage of a join beside the join"),
        ("again.out", "one.x", "a storage of its own last value too"),
        ("round.out", "far.out", "a value fed back"),
    ];
    for (a, b, why) in silent {
        assert_eq!(told(a, b), vec![], "{why}");
        assert_eq!(told(b, a), vec![], "{why}, the other way round");
    }
    // Which inputs, what each is of, where they part.
    type Case<'a> = (&'a str, &'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a str);
    let apart: [Case; 7] = [
        ("one.x", "two.x", &["one"], &["two"], &["world"], "two storages of one world"),
        ("far.out", "two.y", &["one"], &["two"], &["world"], "a walk over one storage, and another storage"),
        ("joined.out", "one.x", &["mesh", "one"], &["one"], &["one"], "one holding more"),
        ("joined.out", "world.out", &["mesh", "one"], &["world"], &["world"], "one holding more than the world"),
        ("held.out", "one.x", &["held"], &["one"], &["one"], "a storage of two copies beside one of them"),
        ("mesh.out", "world.out", &["mesh"], &["world"], &[], "two that share nothing"),
        ("own.out", "one.x", &["own"], &["one"], &[], "one of a type not stating what it is of"),
    ];
    for (a, b, of_a, of_b, at, why) in apart {
        for (a, b, of_a, of_b) in [(a, b, of_a, of_b), (b, a, of_b, of_a)] {
            let all = told(a, b);
            let [t] = &all[..] else { panic!("{why}: {all:?}") };
            let sorted = |of: &[String]| {
                let mut of = of.to_vec();
                of.sort();
                of
            };
            assert_eq!((t.node.as_str(), t.one.input.as_str(), t.other.input.as_str()), ("meet", "a", "b"), "{why}");
            assert_eq!((sorted(&t.one.of), sorted(&t.other.of), &t.parted[..]), (of_a.iter().map(|s| s.to_string()).collect(), of_b.iter().map(|s| s.to_string()).collect(), &at.iter().map(|s| s.to_string()).collect::<Vec<_>>()[..]), "{why}");
        }
    }
    let said = told("one.x", "two.x")[0].to_string();
    assert_eq!(said, "node `meet` expects its inputs `a` and `b` to be of the same data, and nothing guarantees it: `a` is of `one`, `b` of `two`; their lines part at `world`");
    let said = told("mesh.out", "world.out")[0].to_string();
    assert!(said.ends_with("`a` is of `mesh`, `b` of `world`, and their lines share nothing"), "{said}");
}

/// What one side's value supports and the other's does not is told of the side lacking it, though no
/// view requests it; with neither or both supporting it, nothing.
#[test]
fn the_features_one_side_lacks_are_named() {
    const NODES: &[&str] = &["world source", "one store", "two store", "shining lit", "bright lit", "dull lit", "meet meets"];
    const EDGES: &[&str] = &["world.out one.a", "world.out two.a", "one.x shining.a", "world.out shining.b", "two.x bright.a", "world.out bright.b", "two.x dull.a"];
    let lib = with_planted(Library::new(vec![], vec![], vec![]));
    for (a, b, lacks) in [("shining", "dull", [vec![], vec!["shine"]]), ("dull", "shining", [vec!["shine"], vec![]]), ("shining", "bright", [vec![], vec![]])] {
        let into = [format!("{a}.out meet.a"), format!("{b}.out meet.b")];
        let edges: Vec<&str> = EDGES.iter().copied().chain(into.iter().map(String::as_str)).collect();
        let told = apart(&built(NODES, &edges), &lib);
        let [t] = &told[..] else { panic!("{a} and {b}: {told:?}") };
        assert_eq!([&t.one.lacks, &t.other.lacks], [&lacks[0], &lacks[1]], "{a} and {b}");
        assert_eq!(t.to_string().contains("lacks `shine`"), lacks.concat().len() == 1, "{t}");
    }
}

/// A program's own conversion of several values states what its output is of as the library's types
/// do; of one value it need not, and one of several stating nothing says so.
#[test]
fn a_conversion_states_what_its_output_is_of() {
    mod stating {
        mr_core::conversion! {
            Stating: "Planted.";
            takes { a: u32, b: u32 }
            gives { out: u32 }
            of { out: [b] }
        }
    }
    mod silent {
        mr_core::conversion! {
            Silent: "Planted.";
            takes { a: u32, b: u32 }
            gives { out: u32 }
        }
    }
    assert_eq!(stating::node_type().data_of("out"), Some(vec!["b"]));
    assert_eq!(silent::node_type().data_of("out"), None);
    assert_eq!(typed::<Walk>(&["a"], &["out"], &[], &[]).data_of("out"), Some(vec!["a"]));
}

/// Many joins in a row, each of two walks over the one before, are followed in no time: the ways
/// back through them double with each.
#[test]
fn lines_are_followed_without_listing_their_ways() {
    let mut nodes = vec!["n0 source".to_string(), "meet meets".into(), "other store".into()];
    let mut edges = vec!["n0.out other.a".to_string(), "other.x meet.b".into()];
    for k in 1..=60 {
        let (last, out) = (k - 1, if k == 1 { "out" } else { "x" });
        nodes.extend([format!("l{k} store"), format!("r{k} store"), format!("j{k} both"), format!("n{k} store")]);
        edges.extend([format!("n{last}.{out} l{k}.a"), format!("n{last}.{out} r{k}.a"), format!("l{k}.x j{k}.a"), format!("r{k}.x j{k}.b"), format!("j{k}.out n{k}.a")]);
    }
    edges.push("n60.x meet.a".into());
    let lib = with_planted(Library::new(vec![], vec![], vec![]));
    let told = apart(&built(&words(&nodes), &words(&edges)), &lib);
    assert!(told.len() == 1 && told[0].parted == ["n0"], "{told:?}");
}

fn type_of(t: &NodeType, input: &str) -> Option<TypeId> {
    t.inputs.iter().find(|i| i.name == input).map(|i| i.edge.ty)
}

/// Of every component of the library, two nodes made from one value and given to one node, by what
/// the component declares: one keeping no state, or a table beside which its answer still asks what
/// it is of, passes identity on and nothing is told; one answering from its state alone, or writing
/// it as it answers, begins one of its own and the two are told of. What is made from changes and
/// may meet other data of the world must keep them to be whole, so always begins one. Each beside
/// what it is made from is not told of.
#[test]
fn every_component_passes_on_or_begins_as_it_declares() {
    let lib = mr_parts::library();
    let made = lib.made();
    let (mut nodes, mut edges) = (vec!["given source".to_string()], vec![]);
    let (mut expected, mut storages) = (vec![], 0);
    // The edge types a group of inputs of the same data asks, at once or through what makes them.
    let mut asked: Vec<TypeId> = made.types.iter().flat_map(|(_, t)| t.same.iter().flatten().filter_map(|n| type_of(t, n))).collect();
    let mut at = 0;
    while at < asked.len() {
        let of = made.types.iter().flat_map(|(_, t)| t.outputs.iter().filter(|o| o.edge.ty == asked[at]).flat_map(|o| t.data_of(o.name).unwrap().into_iter().filter_map(|n| type_of(t, n))));
        let new: Vec<TypeId> = of.filter(|ty| !asked.contains(ty)).collect();
        asked.extend(new);
        at += 1;
    }
    for (p, t) in made.parts.iter().filter_map(|p| Some((p, &made.types[p.ty?].1))) {
        let c = &p.component;
        for (k, o) in c.outputs.iter().enumerate().filter(|(_, o)| o.truth_of.is_none() && o.only_with.is_empty()) {
            let of: Vec<usize> = t.data_of(o.name).into_iter().flatten().filter_map(|n| c.inputs.iter().position(|i| i.name == n)).collect();
            if of.is_empty() {
                continue;
            }
            let id = |what: &str| format!("{what}-{}-{}", p.name, o.name);
            nodes.extend([format!("{} {}", id("a"), p.name), format!("{} {}", id("b"), p.name), format!("{} meets", id("meet")), format!("{} meets", id("beside"))]);
            for &i in &of {
                let member = if c.inputs[i].list { ".0" } else { "" };
                edges.extend(["a", "b"].map(|n| format!("given.out {}.{}{member}", id(n), c.inputs[i].name)));
            }
            edges.extend([
                format!("{}.{} {}.a", id("a"), o.name, id("meet")),
                format!("{}.{} {}.b", id("b"), o.name, id("meet")),
                format!("{}.{} {}.a", id("a"), o.name, id("beside")),
                format!("given.out {}.b", id("beside")),
            ]);
            let writers = c.functions.iter().filter(|f| f.writes_output(k) && !f.writes_state());
            let asks = writers.flat_map(|f| &f.reads).any(|r| matches!(r, Read::Input { input, .. } if of.contains(input)));
            let sort = match (c.functions.iter().any(FnDecl::writes_state), asks) {
                (false, true) => "keeping nothing",
                (true, true) => "keeping a table and still asking",
                (true, false) => "keeping its own copy",
                (false, false) => "making its own",
            };
            let changes = |&i: &usize| c.inputs[i].standing().as_ref().unwrap_or(&c.inputs[i]).changes.is_some();
            if of.iter().any(changes) && asked.contains(&o.typed()) {
                storages += 1;
                assert!(!asks, "{}: a storage of changes answering from them alone", p.name);
            }
            expected.push((id("meet"), sort));
        }
    }
    let lib = with_planted(lib);
    let told: Vec<String> = apart(&built(&words(&nodes), &words(&edges)), &lib).into_iter().map(|a: Apart| a.node).collect();
    assert!(storages > 0, "no storage of changes");
    for sort in ["keeping nothing", "keeping a table and still asking", "keeping its own copy"] {
        assert!(expected.iter().any(|e| e.1 == sort), "no component is {sort}: the test says nothing of it");
    }
    let begins = |sort: &str| matches!(sort, "keeping its own copy" | "making its own");
    let wrong: Vec<_> = expected.iter().filter(|(meet, sort)| told.contains(meet) != begins(sort)).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let beside: Vec<_> = told.iter().filter(|n| n.starts_with("beside-")).collect();
    assert!(beside.is_empty(), "told of beside what they are made from: {beside:?}");
}

/// The shipped programs with a node told of, each with those nodes: the one asking exposure of a
/// storage of its own on the host beside hits of the device's.
#[test]
fn of_the_shipped_programs_one_gives_a_node_two_storages() {
    let lib = mr_parts::library();
    let told: Vec<(String, Vec<String>)> = mr_testing::shipped()
        .into_iter()
        .map(|(name, g)| (name, apart(&g, &lib).into_iter().map(|a| a.to_string()).collect()))
        .filter(|(_, a): &(String, Vec<String>)| !a.is_empty())
        .collect();
    let line = "node `kept` expects its inputs `hits` and `volume` to be of the same data, and nothing guarantees it: `hits` is of `store`, `volume` of `kept_store`; their lines part at `world.geometry`";
    assert_eq!(told, [("discover-incremental-gpu".to_string(), vec![line.to_string()])]);
}

/// A mesh joined into the query asked beside a volume of the world alone is told of once, by the
/// node asking both: the storage they share and the mesh one holds more; nothing is refused for it.
#[test]
fn a_mesh_joined_into_one_of_two_inputs_is_told_of() {
    let lib = mr_parts::library();
    let (mut g, tiled) = (structure("spine-mesh"), structure("discover"));
    let from = |to: &str| g.edges.iter().find(|e| e.to == mr_testing::end(to)).unwrap().from.clone();
    let (query, volume) = (from("prim.query"), from("walk.volume"));
    g.nodes.extend(tiled.nodes.iter().filter(|n| ["disc", "seed"].contains(&n.id.as_str())).cloned());
    for e in tiled.edges.iter().filter(|e| ["disc", "seed"].contains(&e.to.node.as_str())) {
        let mut e = e.clone();
        match e.to.port.as_str() {
            "query" => e.from = query.clone(),
            "volume" => e.from = volume.clone(),
            _ => {}
        }
        g.edges.push(e);
    }
    mr_testing::show(&mut g, "tiled", "disc.hits");
    let told = apart(&g, &lib);
    let [t] = &told[..] else { panic!("one node: {told:?}") };
    println!("{t}");
    assert_eq!((t.node.as_str(), t.one.input.as_str(), t.other.input.as_str()), ("disc", "query", "volume"));
    assert_eq!((&t.other.of, &t.parted), (&vec![volume.node.clone()], &vec![volume.node.clone()]), "{t}");
    assert!(t.one.of.len() == 2 && t.one.of.contains(&volume.node), "{t}");
    assert_eq!(mr_core::Program::refused(&g, &lib, Default::default()), vec![], "told of, not refused");
}
