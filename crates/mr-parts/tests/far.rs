//! A unit on a far machine: the same program's worker process serving it over loopback (this
//! test binary run again, its address taken by the system), the edge from its node to the
//! reader here a gate with a real far end. The values it gives are the one-machine program's,
//! exactly; a type with no stored form between machines is refused before anything runs, naming
//! the edge and both machines; a wrong key is refused; the far process killed is reported, named.
use std::{
    env,
    io::{BufRead, BufReader},
    net::SocketAddr,
    process::{Child, Command, Stdio},
    sync::Arc,
};

use mr_core::structure::Structure;
use mr_core::{Component, Domain, DynNode, FnDecl, Io, Library, Options, Out, Port, Program, Read, Access, Stored, Write};
use mr_core::far::{self, Key};

/// What a far side started by this test serves: the machine its program names.
const CHILD: &str = "MR_FAR_CHILD";
/// The environment variable holding the far side's key.
const KEY: &str = "MR_FAR_KEY";

type Numbers = Arc<Vec<u32>>;

fn numbers(name: &'static str) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Numbers>().expect("numbers").to_vec();
    let down = |w: &[u32], _: Option<mr_core::Value>| Box::new(Arc::new(w.to_vec()) as Numbers) as mr_core::Value;
    Port::of::<Numbers>(name).stored(Stored::new(1, up, down))
}

/// Gives other numbers each run: the run's number, twice it, seven.
#[derive(Default)]
struct Counter(u32);

impl DynNode for Counter {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        io.put_value(0, Box::new(Arc::new(vec![self.0, 2 * self.0, 7]) as Numbers));
    }
}

/// Each number plus 1000.
struct Plus;

impl DynNode for Plus {
    fn call(&mut self, _: usize, io: &mut Io) {
        let given = io.value(0).expect("connected").downcast_ref::<Numbers>().expect("numbers");
        io.put_value(0, Box::new(Arc::new(given.iter().map(|n| n + 1000).collect::<Vec<u32>>()) as Numbers));
    }
}

fn library() -> Library {
    let mut lib = mr_parts::library();
    let f = |reads, pure| FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], pure, apis: vec!["scalar"], ..FnDecl::new("f", Domain::Once) };
    let input = || vec![Read::Input { input: 0, how: Access::AtAny }];
    let counter = Component {
        outputs: vec![numbers("numbers")],
        functions: vec![f(vec![], false)],
        ..Component::new("Other numbers each run.", mr_core::node_maker(|_| Box::new(Counter::default())))
    };
    let plus = Component {
        inputs: vec![numbers("numbers")],
        outputs: vec![numbers("more")],
        functions: vec![f(input(), true)],
        ..Component::new("Each number plus 1000.", mr_core::node_maker(|_| Box::new(Plus)))
    };
    // A type with no stored form.
    let loose = Component { outputs: vec![Port::of::<Vec<f32>>("loose")], ..counter.clone() };
    let tight = Component { inputs: vec![Port::of::<Vec<f32>>("loose")], ..plus.clone() };
    lib.components_mut().extend([
        ("counter", mr_core::component_maker(move || counter.clone())),
        ("plus", mr_core::component_maker(move || plus.clone())),
        ("loose", mr_core::component_maker(move || loose.clone())),
        ("tight", mr_core::component_maker(move || tight.clone())),
    ]);
    lib
}

/// The counter on a unit of machine `machine` (`None`: this one), read by `plus` here, whose
/// numbers are the output; `source` and `reader` the components.
fn program(machine: Option<&str>, source: &str, reader: &str) -> mr_core::structure::Assembled {
    let s = Structure::default();
    let mut there = s.unit(&["cpu"]).named("there");
    if let Some(m) = machine {
        there = there.on_machine(m);
    }
    let counted = s.node(source).named("counted").within(there);
    let port = if source == "loose" { "loose" } else { "numbers" };
    let more = s.node(reader).named("more");
    more.read(port, counted.out(port));
    s.output(more.out("more")).named("o");
    s.assembled(library()).unwrap_or_else(|e| panic!("{e}"))
}

fn compile(a: &mr_core::structure::Assembled) -> Result<Program, String> {
    Program::compile_with(&a.graph, &a.library, Options::default()).map_err(|e| format!("{e:?}"))
}

/// Serves as the far machine named by [`CHILD`], when this test binary is run again as one.
#[test]
fn child() {
    let Ok(machine) = env::var(CHILD) else { return };
    let key = Key::from_env(KEY).unwrap();
    let build = move || Ok(program(Some(&machine), "counter", "plus"));
    far::serve(None, key, build, compile).unwrap();
}

/// A far side started, serving machine `machine` with the key `key`; ended when dropped.
struct FarSide(Child, SocketAddr);

impl Drop for FarSide {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(machine: &str, key: &str) -> FarSide {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", "child", "--nocapture", "--test-threads=1"]);
    command.env(CHILD, machine).env(KEY, key).stdout(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    // The harness may say the test's name first, on the same line.
    let said = lines.map_while(Result::ok).find_map(|l| Some(l.split_once("far machine listening on ")?.1.to_string()));
    let address = said.expect("the far side says where it listens").parse().unwrap();
    FarSide(child, address)
}

fn key(text: &str) -> Key {
    let path = env::temp_dir().join(format!("mr-far-key-{}-{text}", std::process::id()));
    std::fs::write(&path, format!("{text}\n")).unwrap();
    let key = Key::from_file(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    key
}

fn values(p: &mut Program) -> Result<Vec<u32>, String> {
    Ok(p.next_stored().map_err(|f| f.to_string())?.remove(0).1.to_vec())
}

#[test]
fn a_node_on_a_far_machine_gives_what_it_gives_here_and_its_death_is_reported() {
    let here = program(None, "counter", "plus");
    let mut one = compile(&here).unwrap();
    let side = start("far-values", "the key of far-values");
    far::reach("far-values", side.1, key("the key of far-values"));
    let mut two = compile(&program(Some("far-values"), "counter", "plus")).unwrap();
    let shown = two.edges().iter().find(|e| e.edge == "counted.numbers -> more.numbers").expect("shown").clone();
    assert_eq!(shown.gates, ["far end on machine `far-values`"], "{shown:?}");
    for run in 1..=3 {
        let (a, b) = (values(&mut one).unwrap(), values(&mut two).unwrap());
        assert_eq!(a, [1000 + run, 1000 + 2 * run, 1007]);
        assert_eq!(a, b, "run {run}");
    }
    drop(side);
    let lost = values(&mut two).expect_err("the far side is gone");
    assert!(lost.contains("machine `far-values` at ") && lost.contains("the connection failed"), "{lost}");
}

#[test]
fn a_wrong_key_is_refused() {
    let side = start("far-key", "the right key");
    far::reach("far-key", side.1, key("a wrong key"));
    let refused = compile(&program(Some("far-key"), "counter", "plus")).err().expect("refused");
    assert!(refused.contains("refused the connection: the key shown is not the one it was started with"), "{refused}");
}

#[test]
fn a_type_with_no_stored_form_between_machines_is_refused_before_anything_runs() {
    // No far side is started, nor reached: refused before anything connects.
    let a = program(Some("far-loose"), "loose", "tight");
    let said: Vec<String> = Program::refused(&a.graph, &a.library, Options::default()).iter().map(|e| e.to_string()).collect();
    let said = said.join("\n");
    assert!(said.contains("counted.loose -> more.loose"), "{said}");
    assert!(said.contains("no stored form") && said.contains("from machine `far-loose` to this machine"), "{said}");
}

#[test]
fn a_program_built_otherwise_is_refused_by_name() {
    let side = start("far-other", "k");
    far::reach("far-other", side.1, key("k"));
    // The far side builds the counter read by `plus`; this one has a reader of another name.
    let s = Structure::default();
    let there = s.unit(&["cpu"]).named("there").on_machine("far-other");
    let counted = s.node("counter").named("counted").within(there);
    let more = s.node("plus").named("other");
    more.read("numbers", counted.out("numbers"));
    s.output(more.out("more")).named("o");
    let refused = compile(&s.assembled(library()).unwrap()).err().expect("refused");
    assert!(refused.contains("runs a program built from") && refused.contains("they differ"), "{refused}");
}
