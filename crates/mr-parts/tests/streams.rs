//! A type's ways into a raw stream and back (`mr_core::Way`), and the generic nodes `write` and
//! `read` calling them.
use std::ops::Range;
use std::sync::Arc;

use mr_core::structure::Settings;
use mr_core::{BuiltStructure, Category, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Library, Mode, Options, Out, Port, Program, Stored, Structure, Way, Write};

/// Numbers, a type of this test's own: whole ones, its elements.
type Numbers = Arc<Vec<u32>>;

/// Numbers as bytes, each added `more` modulo 2^32 and that taken off again; those missing are 7.
struct Shifted;

impl Way for Shifted {
    const NAME: &'static str = "shifted";
    const KNOBS: &'static [KnobDecl] =
        &[KnobDecl { name: "more", default: Some(1.0), doc: "what is added to each number", range: Some((0.0, 9.0)), step: 1.0, ..KnobDecl::NONE }];
    type Value = Numbers;
    fn write(v: &Numbers, k: &Knobs) -> Vec<u8> {
        v.iter().flat_map(|n| n.wrapping_add(k.get("more") as u32).to_le_bytes()).collect()
    }
    fn read(bytes: &[u8], k: &Knobs) -> Result<Numbers, String> {
        Ok(Arc::new(bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b).wrapping_sub(k.get("more") as u32)).collect()))
    }
    fn read_lacking(bytes: &[u8], missing: &[Range<usize>], k: &Knobs) -> Result<Numbers, String> {
        let end = missing.last().map_or(0, |m| m.end).max(bytes.len());
        let there = |at: usize| at < bytes.len() && !missing.iter().any(|m| m.contains(&at));
        let number = |at: usize| (at..at + 4).all(there).then(|| Shifted::read(&bytes[at..at + 4], k).map(|v| v[0]));
        (0..end).step_by(4).map(|at| number(at).unwrap_or(Ok(7))).collect::<Result<Vec<_>, _>>().map(Arc::new)
    }
}

/// Numbers as their low bytes: breaks every one from 256, and says it loses nothing.
struct Broken;

impl Way for Broken {
    const NAME: &'static str = "broken";
    const KNOBS: &'static [KnobDecl] = &[KnobDecl {
        name: "low",
        default: Some(0.0),
        doc: "whether the low bytes alone are written",
        modes: &[Mode { value: 0.0, name: "all" }, Mode { value: 1.0, name: "low" }],
        ..KnobDecl::NONE
    }];
    type Value = Numbers;
    fn write(v: &Numbers, k: &Knobs) -> Vec<u8> {
        let kept = if k.get("low") == 1.0 { 0xff } else { u32::MAX };
        v.iter().flat_map(|n| (n & kept).to_le_bytes()).collect()
    }
    fn read(bytes: &[u8], _: &Knobs) -> Result<Numbers, String> {
        Ok(Arc::new(bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()))
    }
}

fn numbers(name: &'static str) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Numbers>().expect("numbers").to_vec();
    let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Arc::new(w.to_vec()) as Numbers) as mr_core::Value;
    Port::of::<Numbers>(name).category(Category::new("planted numbers", "Whole numbers.")).stored(Stored::new(1, up, down))
}

struct Gives(Vec<u32>);

impl DynNode for Gives {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Arc::new(self.0.clone()) as Numbers);
    }
}

/// What the planted source gives.
const GIVEN: [u32; 4] = [3, 1, 4_000_000_000, 5];

/// The library with a source of numbers whose type states the ways `port` does.
fn library(port: fn(&'static str) -> Port) -> Library {
    let mut lib = mr_parts::library();
    let source = move || Component {
        outputs: vec![port("numbers")],
        functions: vec![FnDecl { writes: vec![Write::Output { port: 0, how: Out::One }], apis: vec!["scalar"], ..FnDecl::new("give", Domain::Once) }],
        ..Component::new("Gives numbers.", mr_core::node_maker(|_| Box::new(Gives(GIVEN.to_vec()))))
    };
    lib.components_mut().push(("planted_numbers", mr_core::component_maker(source)));
    lib
}

fn both(name: &'static str) -> Port {
    numbers(name).streams::<Shifted>().streams::<Broken>()
}

#[test]
fn every_way_of_every_type_gives_its_values_back() {
    let all = mr_core::check::way_round_trips(&mr_parts::library());
    let failed: Vec<_> = all.iter().filter(|(_, _, r)| !matches!(r, Ok(n) if *n > 0)).collect();
    assert!(all.len() > 1 && failed.is_empty(), "{} ways; failed: {failed:#?}", all.len());
    // A way a type states of its own is among them, beside the one its stored form gives.
    assert!(all.iter().any(|(ty, way, _)| *way != mr_core::stream::STORED && all.iter().any(|(t, w, _)| t == ty && w != way)), "{all:?}");
}

#[test]
fn a_way_breaking_a_value_is_caught_by_its_name() {
    let tried = mr_core::check::way_round_trips(&library(both));
    let planted: Vec<_> = tried.iter().filter(|(ty, _, _)| ty == "planted numbers").collect();
    assert_eq!(planted.iter().map(|p| p.1).collect::<Vec<_>>(), ["stored", "shifted", "broken"]);
    let wrong: Vec<_> = tried.iter().filter(|(_, _, r)| r.is_err()).map(|(ty, way, r)| (ty.as_str(), *way, r.as_ref().unwrap_err())).collect();
    assert!(wrong.len() == 1 && (wrong[0].0, wrong[0].1) == ("planted numbers", "broken"), "{wrong:?}");
    // At the value of the way's knob that breaks it, not at its default.
    assert!(wrong[0].2.contains("low 1") && wrong[0].2.contains("loses nothing"), "{wrong:?}");
}

fn knobs(values: &[(&'static str, f64)]) -> Knobs {
    Knobs { values: values.to_vec(), ..Knobs::default() }
}

#[test]
fn a_stream_of_another_header_or_cut_short_is_refused_saying_which() {
    let port = both("value");
    let ways = port.ways();
    let [stored, shifted, broken] = &ways[..] else { panic!("{ways:?}") };
    let (one, all) = (knobs(&[("more", 1.0)]), knobs(&[("low", 0.0)]));
    let value: mr_core::Value = Box::new(Arc::new(GIVEN.to_vec()) as Numbers);
    let stream = shifted.write(&port, &value, &one);
    let read = |v: Result<mr_core::Value, String>| v.map(|v| v.downcast_ref::<Numbers>().unwrap().to_vec());
    assert_eq!(read(shifted.read(&port, stream.bytes(), &[], &one)).unwrap(), GIVEN);
    let refused = |r: Result<mr_core::Value, String>, says: &str| {
        let why = read(r).expect_err(says);
        assert!(why.contains(says), "{why}");
    };
    let other = mr_core::stream::port("value");
    refused(other.ways()[0].read(&other, stream.bytes(), &[], &one), "is of `planted numbers`, and `raw stream` is to be read");
    refused(broken.read(&port, stream.bytes(), &[], &all), "by the way `shifted`, and is to be read by `broken`");
    refused(shifted.read(&port, stream.bytes(), &[], &knobs(&[("more", 2.0)])), "at `more` 1, and is to be read at `more` 2");
    refused(shifted.read(&port, &[9; 40], &[], &one), "begins with no header");
    // Cut anywhere: in its header, and after it where the way takes no missing pieces.
    let kept = stored.write(&port, &value, &one);
    for len in 0..kept.bytes().len() {
        refused(stored.read(&port, &kept.bytes()[..len], &[], &one), "cut short");
    }
    let longer = [kept.bytes(), &[0; 4]].concat();
    refused(stored.read(&port, &longer, &[], &one), "goes on");
    // One stating what it makes of missing pieces makes it, of those within and of the end.
    let len = stream.bytes().len();
    assert_eq!(read(shifted.read(&port, &stream.bytes()[..len - 2], &[], &one)).unwrap(), [3, 1, 4_000_000_000, 7]);
    let gap = len - 12..len - 11;
    assert_eq!(read(shifted.read(&port, stream.bytes(), std::slice::from_ref(&gap), &one)).unwrap(), [3, 7, 4_000_000_000, 5]);
}

/// Numbers written by `way` and read back by `back`, each a mode of the knob or its number.
fn through(way: &str, back: &str) -> Structure {
    let s = Structure::default();
    let source = s.node("planted_numbers").named("source");
    let written = s.node("write").named("written").knob("way", way);
    written.read("value", source.out("numbers"));
    let read = s.node("read").named("read").of("planted numbers").knob("way", back);
    read.read("stream", written.out("stream"));
    s.output(read.out("value")).named("o");
    s
}

fn compiled(g: &BuiltStructure, lib: &Library) -> Program {
    Program::compile_with(g, lib, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{g}"))
}

fn run(p: &mut Program) -> Result<Vec<u32>, String> {
    p.next_stored().map(|mut o| o.remove(0).1.to_vec()).map_err(|f| f.to_string())
}

#[test]
fn a_generic_node_writes_and_reads_any_type_by_the_way_its_knob_names() {
    // The library as it stands: the numbers have the one way of their stored form alone.
    let plain = library(numbers);
    assert_eq!(run(&mut compiled(&through("stored", "stored").built_in(&plain).unwrap(), &plain)).unwrap(), GIVEN);
    assert!(through("shifted", "stored").built_in(&plain).unwrap_err().contains("(stored = 0)"));

    // A type stating more: they are modes of the knob, and their knobs the node's own.
    let lib = library(both);
    let g = through("shifted", "shifted").built_in(&lib).unwrap();
    let node = |id: &str| mr_core::split::component_of(&g, &lib, id).unwrap();
    for id in ["written", "read"] {
        let c = node(id);
        assert_eq!(c.knobs.iter().map(|k| k.name).collect::<Vec<_>>(), ["way", "more", "low"]);
        assert_eq!(c.knobs[0].modes.iter().map(|m| m.name).collect::<Vec<_>>(), ["stored", "shifted", "broken"]);
    }
    let mut p = compiled(&g, &lib);
    assert_eq!(run(&mut p).unwrap(), GIVEN);
    // Set as any node's: before it is compiled by a setting's words, and live, on both.
    let mut set = g.clone();
    Settings::parse(["written.more=4", "read.more=4", "read.way=broken"]).unwrap().apply(&mut set, &lib, &[]).unwrap();
    assert_eq!(set.nodes[2].knobs.iter().find(|k| k.0 == "way").unwrap().1, 2.0);
    let unknown = Settings::parse(["read.axis=1"]).unwrap().apply(&mut set, &lib, &[]).unwrap_err();
    assert!(unknown.contains("has no knob `axis`"), "{unknown}");
    for node in ["written", "read"] {
        let way = p.knob_value(node, "way", "stored").unwrap();
        p.set_knob(node, "way", way).unwrap();
    }
    assert_eq!(run(&mut p).unwrap(), GIVEN);
    // Read by another way than it was written by: the run fails, saying which.
    p.set_knob("read", "way", 1.0).unwrap();
    let why = run(&mut p).unwrap_err();
    assert!(why.contains("by the way `stored`, and is to be read by `shifted`"), "{why}");
}

#[test]
fn a_generic_node_with_no_type_or_way_is_refused_by_name() {
    let lib = library(both);
    let refused = |s: &Structure, says: &str| {
        let all: Vec<String> = Program::refused(&s.built().unwrap(), &lib, Options::default()).iter().map(|e| e.to_string()).collect();
        assert!(all.iter().any(|e| e.contains(says)), "{says}: {all:?}");
    };
    let s = Structure::default();
    let source = s.node("planted_numbers").named("source");
    s.node("write").named("unbound");
    let written = s.node("write").named("written").of("planted numbers");
    written.read("value", source.out("numbers"));
    let read = s.node("read").named("untold");
    read.read("stream", written.out("stream"));
    let other = s.node("read").named("unknown").of("no such type");
    other.read("stream", written.out("stream"));
    let world = s.node("write").named("world_written");
    world.read("value", s.input("world"));
    let given = s.node("write").named("volume_written");
    given.read("value", s.node("dense_grid").named("grid").out("volume"));
    s.output(written.out("stream"));
    refused(&s, "nothing is bound to its input `value`");
    refused(&s, "names no type to read back");
    refused(&s, "no stored type `no such type`");
    refused(&s, "is to read `planted numbers` back, and it is no `read`");
    refused(&s, "`world` states no way into a raw stream and back: its members");
    refused(&s, "it has no stored form");
}
