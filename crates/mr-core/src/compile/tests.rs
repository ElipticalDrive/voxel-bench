//! Validity from declarations alone, with stand-in components (a number source, a doubler,
//! and a sink of another type) and stand-in APIs: `native` on the host's device `host`, and
//! `text` (holding words) on a device `dev`.
use super::{nodes::check_declaration, *};
use crate::{Io, Knobs, backend::{ApiFacts, Backend}, graph::Graph, model::{Read, Write}};
use crate::{ApiDecl, Cache, Component, FnDecl, Out, Port, Reach, model::Access};

struct NativeBackend;
impl Backend for NativeBackend {
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        node.call(f, io);
    }
}
struct TextBackend;
impl Backend for TextBackend {}

fn apis() -> Vec<(&'static str, ApiDecl)> {
    vec![
        (
            "native",
            ApiDecl {
                facts: ApiFacts {
                    native: true,
                    allocates: true,
                    fuses: false,
                    ties: &[],
                    repeats: &[],
                },
                reaches: || {
                    vec![Reach {
                        device: "host",
                        host: true,
                    }]
                },
                open: crate::opener(|_| Ok(Box::new(NativeBackend))),
                cache: Cache::None("a test's"),
                forms: &[],
            },
        ),
        (
            "text",
            ApiDecl {
                facts: ApiFacts {
                    native: false,
                    allocates: false,
                    fuses: true,
                    ties: &[],
                    repeats: &[],
                },
                reaches: || {
                    vec![Reach {
                        device: "dev",
                        host: false,
                    }]
                },
                open: crate::opener(|_| Ok(Box::new(TextBackend))),
                cache: Cache::None("a test's"),
                forms: &[],
            },
        ),
    ]
}

struct Num(u32);
impl DynNode for Num {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.inputs.first().map_or(1, |_| *io.input::<u32>(0) * 2);
        io.put(0, v + self.0);
    }
}

/// A number, with its stored form (one word), so that it can be an output.
fn num(name: &'static str) -> Port {
    let upload = |v: &Value| vec![*v.downcast_ref::<u32>().expect("a number")];
    Port::of::<u32>(name).stored(crate::Stored::new(1, upload, |w, _| Box::new(w[0])))
}

fn component(input: bool, out: Port) -> Component {
    Component {
        inputs: if input {
            vec![Port::of::<u32>("in")]
        } else {
            vec![]
        },
        outputs: vec![out],
        functions: vec![FnDecl {
            reads: if input {
                vec![Read::Input {
                    input: 0,
                    how: Access::AtAny,
                }]
            } else {
                vec![]
            },
            writes: vec![Write::Output {
                port: 0,
                how: Out::One,
            }],
            pure: true,
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(|_| Box::new(Num(0))))
    }
}

/// Adds what is connected: one of `a` and `b` (alternatives), and `bias` if there.
struct Sum;
impl DynNode for Sum {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: u32 = (0..3).filter_map(|i| io.input_if::<u32>(i)).sum();
        io.put(0, v);
    }
}

fn sum() -> Component {
    let read = |input| Read::Input {
        input,
        how: Access::AtAny,
    };
    Component {
        inputs: vec![
            Port::of::<u32>("a").one_of("operand"),
            Port::of::<u32>("b").one_of("operand"),
            Port::of::<u32>("bias").optional(),
        ],
        outputs: vec![num("out")],
        functions: vec![FnDecl {
            reads: vec![read(0), read(1), read(2)],
            writes: vec![Write::Output {
                port: 0,
                how: Out::One,
            }],
            pure: true,
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(|_| Box::new(Sum)))
    }
}

/// Doubles its input, taking 30 ms over it.
struct Slow;
impl DynNode for Slow {
    fn call(&mut self, _: usize, io: &mut Io) {
        std::thread::sleep(std::time::Duration::from_millis(30));
        io.put(0, *io.input::<u32>(0) * 2);
    }
}

/// Sets of numbers, stored one word each.
type Set = Vec<u32>;
fn set_port(name: &'static str) -> Port {
    fn upload(v: &Value) -> Vec<u32> {
        v.downcast_ref::<Set>().unwrap().clone()
    }
    fn download(w: &[u32], _: Option<Value>) -> Value {
        Box::new(w.to_vec())
    }
    Port::of::<Set>(name).stored(crate::Stored {
        ..crate::Stored::new(1, upload, download)
    })
}

/// Work creating work: each number above 1 is split into two halves for the next round;
/// ones are done.
struct Halve;
impl DynNode for Halve {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (mut next, mut done) = (vec![], vec![]);
        for &n in io.input::<Set>(0) {
            if n > 1 {
                next.extend([n / 2, n - n / 2]);
            } else {
                done.push(n);
            }
        }
        io.put(0, next);
        io.put(1, done);
    }
}

fn halve() -> Component {
    Component {
        inputs: vec![set_port("in")],
        outputs: vec![set_port("next"), set_port("done")],
        functions: vec![FnDecl {
            reads: vec![Read::Input {
                input: 0,
                how: Access::AtOwn,
            }],
            writes: vec![
                Write::Output {
                    port: 0,
                    how: Out::Work,
                },
                Write::Output {
                    port: 1,
                    how: Out::Emit,
                },
            ],
            pure: true,
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Items { input: 0 })
        }],
        ..Component::new("", crate::node_maker(|_| Box::new(Halve)))
    }
}

struct Seeds;
impl DynNode for Seeds {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<Set>(0, vec![5, 3]);
    }
}

/// A set of one value, its knob `k` plus one.
struct Dial(u32);
impl DynNode for Dial {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<Set>(0, vec![self.0 + 1]);
    }
}

struct Count;
impl DynNode for Count {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, io.input::<Set>(0).len() as u32);
    }
}

fn set_node(input: bool, new: fn(&Knobs) -> Box<dyn DynNode>) -> Component {
    Component {
        inputs: if input { vec![set_port("in")] } else { vec![] },
        outputs: vec![if input {
            num("out")
        } else {
            set_port("out")
        }],
        functions: vec![FnDecl {
            reads: if input {
                vec![Read::Input {
                    input: 0,
                    how: Access::AtAny,
                }]
            } else {
                vec![]
            },
            writes: vec![Write::Output {
                port: 0,
                how: if input { Out::One } else { Out::Emit },
            }],
            pure: true,
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(new))
    }
}

fn lib() -> Library {
    Library::new(
        vec![
            ("halve", crate::component_maker(halve)),
            ("seeds", crate::component_maker(|| set_node(false, |_| Box::new(Seeds)))),
            ("count", crate::component_maker(|| set_node(true, |_| Box::new(Count)))),
            ("sum", crate::component_maker(sum)),
            ("source", crate::component_maker(|| component(false, num("out")))),
            ("bare", crate::component_maker(|| component(false, Port::of::<u32>("out")))),
            ("text_source", crate::component_maker(|| {
                let mut c = component(false, Port::of::<u32>("out"));
                c.functions[0].apis = vec!["text"];
                c.code = vec![("text", "")];
                c
            })),
            ("double", crate::component_maker(|| component(true, num("out")))),
            ("slow", crate::component_maker(|| Component {
                new: crate::node_maker(|_| Box::new(Slow)),
                ..component(true, num("out"))
            })),
            ("other", crate::component_maker(|| component(false, Port::of::<f32>("out")))),
            ("dial", crate::component_maker(|| Component {
                knobs: vec![crate::KnobDecl {
                    name: "k",
                    default: 0.0,
                    doc: "its value",
                    modes: &[],
                    range: None,
                }],
                new: crate::node_maker(|k| Box::new(Dial(k.get("k") as u32))),
                ..set_node(false, |_| Box::new(Seeds))
            })),
        ],
        vec![],
        apis(),
    )
}

fn compile(text: &str) -> Result<Program, Vec<Invalid>> {
    Program::compile(&Graph::parse(text).unwrap(), &lib())
}

fn reasons(text: &str) -> Vec<String> {
    compile(text)
        .err()
        .expect("expected invalid")
        .into_iter()
        .map(|e| e.to_string())
        .collect()
}

/// The value of node `id`'s first output, shown, after one run (what nothing reads does not
/// run).
fn run(text: &str, id: &str) -> u32 {
    let graph = Graph::parse(text).unwrap();
    let node = graph.nodes.iter().find(|n| n.id == id).expect("the node");
    let first = lib().component(&node.component).expect("known").outputs[0].name;
    let mut p = compile(&format!("{text}output shown = {id}.{first}\n")).unwrap_or_else(|e| panic!("{e:?}"));
    p.next_values().unwrap();
    let n = p.plan.nodes.iter().position(|n| n.id == id).unwrap();
    let slot = p.plan.nodes[n].slots[0];
    *p.slots[slot]
        .native
        .as_ref()
        .unwrap()
        .downcast_ref()
        .unwrap()
}

#[test]
fn a_node_needs_only_the_inputs_it_says_it_needs() {
    let s = "node x = source\nnode s = sum\n";
    assert_eq!(run(&format!("{s}edge x.out -> s.a\n"), "s"), 1);
    assert_eq!(run(&format!("{s}edge x.out -> s.b\n"), "s"), 1);
    let both = format!(
        "{s}node y = source\nedge x.out -> s.a\nedge y.out -> s.b\nedge y.out -> s.bias\n"
    );
    assert_eq!(run(&both, "s"), 3);
    assert_eq!(
        reasons(&format!("{s}edge x.out -> s.bias\n")),
        ["s: needs one of its inputs `a`, `b` connected (operand)"]
    );
}

#[test]
fn a_chain_runs_in_dependency_order_whatever_the_file_order() {
    let p = compile("node b = double\nnode a = source\nedge a.out -> b.in\noutput o = b.out\n").unwrap();
    assert_eq!(p.schedule, vec![(1, 0), (0, 0)]);
}

#[test]
fn an_iterated_edge_runs_its_cycle_in_rounds_until_it_carries_nothing() {
    let g = "node s = seeds\nnode h = halve\nnode c = count\nedge s.out -> h.in\n\
             edge h.done -> c.in\n";
    let rounds = format!("{g}edge h.next -> h.in iterated\n");
    // 5 and 3 split down to ones: eight, gathered over the rounds.
    assert_eq!(run(&rounds, "c"), 8);
    // Without the iterated edge, one round: nothing is done yet.
    assert_eq!(run(g, "c"), 0);
    // Read after the rounds, the fed value joins them too (the last round's is empty).
    let fed = format!("{rounds}node d = count\nedge h.next -> d.in\n");
    assert_eq!(run(&fed, "d"), 4 + 6 + 2);
    assert_eq!(
        reasons("node h = halve\nnode c = count\nedge h.done -> c.in\nedge h.next -> h.in iterated\n"),
        [
            "h.next -> h.in: h.in has no value for the first round: bind it by an edge that is not iterated too",
            "h: needs input `in`, which is not connected"
        ]
    );
    let r = reasons(&format!("{g}node t = seeds\nedge t.out -> h.in iterated\n"));
    assert_eq!(r, ["t.out -> h.in: mismatched types: an iterated edge closes a cycle of the frame, and `f` reads the input without leading to `t.f`, which writes the value"]);
    // The only way back is a late edge: the iterated edge closes no cycle of the run.
    let late = "node s = seeds\nnode t = halve\nnode h = halve\nedge s.out -> t.in\n\
                edge t.next -> h.in late\nedge h.next -> t.in iterated\n";
    let r = reasons(late);
    assert_eq!(r.len(), 1, "{r:?}");
    assert!(r[0].starts_with("h.next -> t.in: mismatched types: an iterated edge closes a cycle of the frame"), "{r:?}");
    let r = reasons("node a = source\nnode b = double\nedge a.out -> b.in\nedge b.out -> b.in iterated\n");
    assert!(r[0].starts_with("b.out -> b.in: mismatched types: an iterated edge carries a set of items"), "{r:?}");
}

#[test]
fn a_scatter_its_api_runs_several_times_per_call_writes_nothing_but_scatters() {
    // A planted API running a unique scatter's function several times per call.
    let mut lib = lib();
    let mut twice = lib.apis().iter().find(|(n, _)| *n == "text").expect("text").1.clone();
    twice.facts.repeats = &[crate::Combine::Unique];
    lib.apis_mut().push(("twice", twice));
    let node = |apis: Vec<&'static str>, beside: Option<Write>| {
        let mut writes = vec![Write::Output { port: 0, how: Out::Scatter(crate::Combine::Unique, crate::Extent { input: 0, shape: |_| [4, 1] }) }];
        writes.extend(beside);
        let mut c = component(false, set_port("grid"));
        c.inputs = vec![set_port("in")];
        if matches!(beside, Some(Write::Output { .. })) {
            c.outputs.push(Port::of::<u32>("one"));
        }
        c.functions[0].reads = vec![Read::Input { input: 0, how: Access::AtAny }];
        c.functions[0].writes = writes;
        c.functions[0].apis = apis;
        c
    };
    let one = Some(Write::Output { port: 1, how: Out::One });
    let e = check_declaration(&node(vec!["native", "twice"], one), &lib).expect_err("refused");
    assert_eq!(
        e,
        "`f` scatters into `grid` with Unique in `twice`, which runs such a function several times per call, so it writes nothing but scatters; it writes output `one` too"
    );
    let e = check_declaration(&node(vec!["twice"], Some(Write::State)), &lib).expect_err("refused");
    assert!(e.ends_with("it writes its state too"), "{e}");
    // Beside other writes in an API running it once per call, or alone in one repeating it:
    // valid.
    assert_eq!(check_declaration(&node(vec!["native", "text"], one), &lib), Ok(()));
    assert_eq!(check_declaration(&node(vec!["twice"], None), &lib), Ok(()));
}

#[test]
fn only_a_once_function_writing_only_state_chooses_among_samplings() {
    let lib = lib();
    let with = |domain, writes: Vec<Write>, spread| {
        let mut c = component(false, Port::of::<u32>("out"));
        c.functions.push(FnDecl {
            reads: vec![Read::State],
            writes,
            apis: vec!["native"],
            chooses: Some(crate::Samplings { spread }),
            ..FnDecl::new("advance", domain)
        });
        check_declaration(&c, &lib)
    };
    let once = crate::Domain::Once;
    assert_eq!(with(once, vec![Write::State], 0.01), Ok(()));
    let open = crate::Domain::Open;
    for refused in [with(open, vec![Write::State], 0.0), with(once, vec![], 0.0), with(once, vec![Write::State], 1.5)] {
        let e = refused.expect_err("refused");
        assert!(e.starts_with("mismatch of facts: `advance` states that its state only chooses"), "{e}");
    }
}

#[test]
fn invalid_graphs_say_why_where() {
    let r = reasons("node a = other\nnode b = double\nedge a.out -> b.in\n");
    assert!(r[0].starts_with("a.out -> b.in: mismatched types"), "{r:?}");
    assert_eq!(
        reasons("node b = double\n"),
        ["b: needs input `in`, which is not connected"]
    );
    assert_eq!(
        reasons("node a = source k=1\n"),
        ["a: `source` has no knob `k`"]
    );
    assert_eq!(
        reasons("node a = nothing\n"),
        ["a: no component `nothing` in the library"]
    );
    let r =
        reasons("node a = double\nnode b = double\nedge a.out -> b.in\nedge b.out -> a.in\n");
    assert_eq!(r, ["a.f, b.f: a cycle with no timing to break it"]);
    let r = reasons("node a = bare\nnode b = double\nedge a.out -> b.in gate latency=0\n");
    assert_eq!(
        r,
        ["a.out -> b.in: mismatched types: a gate on an edge carrying u32, which has no stored form to send: a gate sends what crosses as bytes, and a value is bytes only in its type's stored form"]
    );
    let r = reasons("node a = bare\noutput shown = a.out\n");
    assert!(
        r[0].starts_with("a.out: mismatched types: output `shown` carries u32, which has no stored form"),
        "{r:?}"
    );
    // So too where the API holds words: one reason for one fault.
    let r = reasons("kernel k = dev\nnode a = text_source in k\noutput shown = a.out\n");
    assert_eq!(r, ["a.out: mismatched types: output `shown` carries u32, which has no stored form"]);
}

#[test]
fn devices_apis_and_kernels_are_chosen_or_refused_generically() {
    // The default kernel lives on the host's device, whose only API is `native`.
    assert_eq!(run("node a = source api native\n", "a"), 1);
    // An API is refused only for want of a device of the kernel supporting it.
    assert_eq!(
        reasons("node a = source api text\n"),
        ["a: no device of its kernel supports API `text` (`host` supports native)"]
    );
    // On a device supporting it, what is missing is the component's code.
    assert_eq!(
        reasons("kernel k = dev\nnode a = source in k\n"),
        ["a.f: runs on `dev` and has no `text` code"]
    );
    // A kernel of two devices: the API decides the device where only one supports it.
    let both = "kernel k = host,dev\nnode a = source in k";
    assert_eq!(run(&format!("{both}\n"), "a"), 1);
    assert_eq!(run(&format!("{both} on host\n"), "a"), 1);
    assert_eq!(
        reasons(&format!("{both} on dev\n")),
        ["a.f: runs on `dev` and has no `text` code"]
    );
    // Splitting across devices: only per-index work over a grid without state splits.
    assert_eq!(
        reasons(&format!("{both} on host,dev\n")),
        [
            "a: is split across devices, and `f` is not a function over a grid writing one value per index and no state"
        ]
    );
    assert_eq!(
        reasons(&format!("{both} on host,host\n")),
        ["a: device `host` given twice"]
    );
    assert_eq!(
        reasons("kernel k = elsewhere\n"),
        ["k: no device `elsewhere` in this run (there are: host, dev)"]
    );
}

#[test]
fn the_time_of_each_function_is_measured_when_asked_and_only_then() {
    let text = "node x = source\nnode h = slow\nnode l = double\n";
    let graph = Graph::parse(&format!("{text}edge x.out -> h.in\nedge x.out -> l.in\noutput h = h.out\noutput l = l.out\n")).unwrap();
    let mut off = Program::compile(&graph, &lib()).unwrap();
    off.next_values().unwrap();
    assert!(off.times().is_empty() && crate::Status::of(&off).node_times().is_empty());
    let on = Options { time_functions: true, ..Options::default() };
    let mut p = Program::compile_with(&graph, &lib(), on).unwrap();
    let start = std::time::Instant::now();
    p.next_values().unwrap();
    let whole = start.elapsed();
    let times = p.times();
    let names: Vec<&str> = times.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(names, p.ran(), "every function run, once each");
    let nodes = crate::Status::of(&p).node_times();
    let took = |id: &str| nodes.iter().find(|n| n.0 == id).map(|n| n.1).unwrap();
    assert!(nodes.iter().all(|n| n.1.unmeasured == 0), "{nodes:?}");
    assert!(took("h").took >= std::time::Duration::from_millis(30), "{nodes:?}");
    assert!(took("h").took > took("l").took * 10, "{nodes:?}");
    let sum: std::time::Duration = nodes.iter().map(|n| n.1.took).sum();
    assert!(sum <= whole, "{sum:?} of a run of {whole:?}");
}

/// A shot taking a run with the times measured: its parts outside the functions are named and
/// timed, and they with the functions' times fit in the shot's own; off, none of them.
#[test]
fn the_parts_of_a_shot_are_measured_when_asked_and_only_then() {
    let graph = Graph::parse("node x = source\nnode h = slow\nedge x.out -> h.in\n").unwrap();
    let mut off = Program::compile(&graph, &lib()).unwrap();
    crate::renderer::shoot(&mut off, vec![], vec![], true);
    assert!(off.parts().is_empty() && off.shot_time().is_none());
    let on = Options { time_functions: true, ..Options::default() };
    let mut p = Program::compile_with(&graph, &lib(), on).unwrap();
    crate::renderer::shoot(&mut p, vec![], vec![], true);
    let parts = p.parts();
    let names: Vec<&str> = parts.iter().map(|t| t.0.as_str()).collect();
    for part in ["set knobs and inputs", "feed the producers", "read the outputs back"] {
        assert!(names.contains(&part), "{names:?}");
    }
    let shot = p.shot_time().unwrap();
    let functions: std::time::Duration = p.times().iter().filter_map(|t| t.1).sum();
    let outside: std::time::Duration = parts.iter().map(|t| t.1).sum();
    assert!(functions + outside <= shot, "{functions:?} + {outside:?} of a shot of {shot:?}");
}

/// An output nothing wrote since it was last read is not read back again: a run in which no
/// function ran reads none and hands the reader the very words it got before (the same shared
/// buffer, no word copied); a run whose writers ran reads them, copying each word once, and
/// with skipping off every run does.
#[test]
fn an_output_nothing_wrote_since_it_was_read_is_not_read_again() {
    let graph = Graph::parse("node s = seeds\noutput o = s.out\n").unwrap();
    let mut p = Program::compile(&graph, &lib()).unwrap();
    let first = p.next_values().unwrap();
    assert_eq!((p.ran().len(), p.outputs_read()), (1, 1));
    assert!(!first[0].words.is_empty());
    assert_eq!(p.words_copied(), first[0].words.len());
    for _ in 0..3 {
        let again = p.next_values().unwrap();
        assert_eq!(again, first);
        assert!(std::sync::Arc::ptr_eq(&again[0].words, &first[0].words));
        assert_eq!((p.ran().len(), p.outputs_read(), p.words_copied()), (0, 0, 0));
        let stored = p.next_stored().unwrap();
        let words: Vec<_> = stored.iter().map(|o| (&o.0, &o.1)).collect();
        assert_eq!(words, vec![(&first[0].name, &first[0].words)]);
        assert!(std::sync::Arc::ptr_eq(&stored[0].1, &first[0].words));
        assert_eq!((p.outputs_read(), p.words_copied()), (0, 0));
    }
    let off = Options { skip_unchanged: false, ..Options::default() };
    let mut p = Program::compile_with(&graph, &lib(), off).unwrap();
    for _ in 0..3 {
        assert_eq!(p.next_values().unwrap(), first);
        assert_eq!((p.ran().len(), p.outputs_read()), (1, 1));
        assert_eq!(p.words_copied(), first[0].words.len());
    }
}

/// An output kept from run to run is handed out shared: two runs in which nothing changed
/// give the very words of the run before (the same allocation, also by
/// [`Program::next_stored`]); a run after a change gives other words, then shared again.
#[test]
fn an_unchanged_output_is_handed_out_as_the_same_words() {
    let graph = Graph::parse("node a = dial\noutput o = a.out\n").unwrap();
    let mut p = Program::compile(&graph, &lib()).unwrap();
    let mut before = p.next_values().unwrap().remove(0).words;
    for v in 2..4 {
        let same = p.next_values().unwrap().remove(0).words;
        assert!(std::sync::Arc::ptr_eq(&same, &before));
        assert!(std::sync::Arc::ptr_eq(&p.next_stored().unwrap().remove(0).1, &before));
        p.set_knob("a", "k", f64::from(v)).unwrap();
        let changed = p.next_values().unwrap().remove(0).words;
        assert!(!std::sync::Arc::ptr_eq(&changed, &before));
        assert_eq!((&*changed, before.as_ref() != changed.as_ref()), (&[1 + v][..], true));
        before = changed;
    }
}

/// An output not asked for is not read back: with two outputs and one asked for, a run
/// changing both reads one; a run changing none reads none; the other asked for later is
/// read once, with the value the last run writing it wrote (not the one read before it was
/// left out), and then not again while nothing writes it. Asking for no output by name is
/// refused.
#[test]
fn an_output_not_asked_for_is_not_read_back() {
    let text = "node a = dial\nnode b = dial\noutput oa = a.out\noutput ob = b.out\n";
    let mut p = Program::compile(&Graph::parse(text).unwrap(), &lib()).unwrap();
    let words =
        |o: &[Output]| o.iter().map(|o| (o.name.clone(), o.words.to_vec())).collect::<Vec<_>>();
    let pair = |n: &str, v: u32| (n.to_string(), vec![v]);
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("oa", 1), pair("ob", 1)]);
    assert_eq!(p.outputs_read(), 2);
    assert!(p.want_outputs(Some(&["oa", "oc"])).unwrap_err().contains("oc"));
    p.want_outputs(Some(&["oa"])).unwrap();
    for v in 2..5 {
        p.set_knob("a", "k", f64::from(v)).unwrap();
        p.set_knob("b", "k", f64::from(10 * v)).unwrap();
        assert_eq!(words(&p.next_values().unwrap()), vec![pair("oa", 1 + v)]);
        assert_eq!((p.ran().len(), p.outputs_read()), (2, 1));
        assert_eq!(words(&p.next_values().unwrap()), vec![pair("oa", 1 + v)]);
        assert_eq!((p.ran().len(), p.outputs_read()), (0, 0));
    }
    p.want_outputs(None).unwrap();
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("oa", 5), pair("ob", 41)]);
    assert_eq!((p.ran().len(), p.outputs_read()), (0, 1));
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("oa", 5), pair("ob", 41)]);
    assert_eq!(p.outputs_read(), 0);
    p.want_outputs(Some(&["ob"])).unwrap();
    p.set_knob("b", "k", 7.0).unwrap();
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("ob", 8)]);
    assert_eq!(p.outputs_read(), 1);
}

/// A component building its state in `built` and read through an open function listing
/// `queried`, with code text in `text`.
fn built_and_queried(built: &[&'static str], queried: &[&'static str]) -> Component {
    Component {
        outputs: vec![Port::of::<u32>("out")],
        functions: vec![
            FnDecl {
                writes: vec![Write::State],
                apis: built.to_vec(),
                ..FnDecl::new("build", crate::Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: queried.to_vec(),
                ..FnDecl::new("query", crate::Domain::Open)
            },
        ],
        code: vec![("text", "")],
        ..Component::new("", crate::node_maker(|_| Box::new(Num(0))))
    }
}

#[test]
fn a_node_has_code_where_it_runs_its_functions_and_its_open_ones_run_where_callers_do() {
    let mut lib = lib();
    let only_open = || built_and_queried(&["native"], &["native", "text"]);
    lib.components_mut().push(("only_open", crate::component_maker(only_open)));
    let (open, half) = (only_open(), built_and_queried(&["native", "text"], &["native"]));
    // Its only code in `text` is its open function: the node cannot be put there whole, callers
    // there may call it, and a check places it there (only the open function running there).
    assert!(lib.has_code(&open, "native") && !lib.has_code(&open, "text"));
    assert!(lib.open_in(&open, "text"));
    let apis =
        |c: &Component| crate::check::placements(&lib, c).iter().map(|p| p.api).collect::<Vec<_>>();
    assert_eq!(apis(&open), ["native", "text"]);
    // The compiler refuses the node put there whole by the same decision.
    let text = "kernel k = dev\nnode a = only_open in k\n";
    let r = Program::compile(&Graph::parse(text).unwrap(), &lib);
    let r: Vec<String> = r.err().expect("refused").iter().map(ToString::to_string).collect();
    assert!(r.contains(&"a.build: runs on `dev` and has no `text` code".to_string()), "{r:?}");
    // Built in `text` but its open function not: the node may be put there, its callers not.
    assert!(lib.has_code(&half, "text") && !lib.open_in(&half, "text"));
    assert_eq!(apis(&half), ["native"]);
}

#[path = "members_tests.rs"]
mod members;
