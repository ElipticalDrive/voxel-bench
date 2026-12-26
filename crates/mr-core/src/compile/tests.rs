//! Validity from declarations alone, with stand-in components (a number source, a doubler,
//! and a sink of another type) and stand-in APIs: `native` on the host's device `host`, and
//! `text` (holding words) on a device `dev`.
use super::{nodes::check_declaration, *};
use crate::{Io, Knobs, backend::{ApiFacts, Backend}, structure::{End, BuiltStructure}, model::{Read, Write}};
use crate::structure::{Gate, Node, Structure};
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
                    shader: false,
                    allocates: true,
                    fuses: false,
                    ties: &[],
                    repeats: &[],
                    band: u32::MAX,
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
                combines: &[],
            },
        ),
        (
            "text",
            ApiDecl {
                facts: ApiFacts {
                    native: false,
                    shader: false,
                    allocates: false,
                    fuses: true,
                    ties: &[],
                    repeats: &[],
                    band: u32::MAX,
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
                combines: &[],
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
    Port::of::<u32>(name).stored(crate::Stored::new(1, upload, |w, _, _| Box::new(w.first().copied().unwrap_or(0))))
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
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(|_| Box::new(Num(0))))
    }
}

const PLANTED: crate::Feature = crate::Feature { name: "planted_feature", doc: "", concerns: &[] };

/// A component whose node object asks whether it is made with `PLANTED`, which a port of it
/// declares if `declared`.
fn asking(declared: bool) -> Component {
    let extra = Port::of::<u32>("extra").optional();
    Component {
        inputs: vec![Port::of::<u32>("in"), if declared { extra.only_with(PLANTED) } else { extra }],
        new: crate::node_maker(|k| {
            k.with("planted_feature");
            Box::new(Num(0))
        }),
        ..component(true, num("out"))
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
    fn download(w: &[u32], _: Option<Value>, _: u32) -> Value {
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
        inputs: vec![set_port("in").starts_as("first"), set_port("first").optional()],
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
            apis: vec!["native"],
            ..FnDecl::new("f", crate::Domain::Once)
        }],
        ..Component::new("", crate::node_maker(new))
    }
}

/// A planted view: one word, stating the feature `lit`.
struct Look;

/// A port of the planted view.
fn look() -> Port {
    const PARTS: &[crate::TypePart] = &[crate::TypePart { name: "lit", doc: "", needs: &[] }];
    let view = |_| Port::of::<Look>("view").stored(crate::Stored::new(1, |_| vec![0], |_, _, _| Box::new(Look)));
    let port = view(0).parts(crate::Parts { parts: PARTS, variant: crate::variant(view), stated: &["lit"], members: false, input_knobs: &[] });
    Port { name: "view", ..port }
}

/// A component reading a planted view: what makes its type one of the library's.
fn viewed() -> Component {
    Component { inputs: vec![look()], ..component(true, num("out")) }
}

/// The view `v`, read by nothing, requesting `value` of [`SKIP_UNCHANGED`].
fn asking_view(value: f64) -> crate::structure::InputSpec {
    crate::structure::InputSpec { name: "v".into(), ty: "Look".into(), fields: vec![(SKIP_UNCHANGED.name.into(), value)], knobs: vec![], places: Default::default() }
}

/// `structure` not requesting that what did not change is skipped.
fn running_all(structure: &BuiltStructure) -> BuiltStructure {
    let mut g = structure.clone();
    g.inputs.push(asking_view(0.0));
    g
}

fn lib() -> Library {
    Library::new(
        vec![
            ("viewed", crate::component_maker(viewed)),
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
            ("asks_undeclared", crate::component_maker(|| asking(false))),
            ("asks_declared", crate::component_maker(|| asking(true))),
            ("slow", crate::component_maker(|| Component {
                new: crate::node_maker(|_| Box::new(Slow)),
                ..component(true, num("out"))
            })),
            ("grow", crate::component_maker(|| Component {
                outputs: vec![Port::of::<List>("out")],
                new: crate::node_maker(|_| Box::new(Grow::default())),
                ..set_node(false, |_| Box::new(Seeds))
            })),
            ("reads_list", crate::component_maker(|| Component {
                inputs: vec![Port::of::<List>("in")],
                ..set_node(true, |_| Box::new(Held(false, List::default())))
            })),
            ("keeps_list", crate::component_maker(|| Component {
                inputs: vec![Port::of::<List>("in")],
                ..set_node(true, |_| Box::new(Held(true, List::default())))
            })),
            ("other", crate::component_maker(|| component(false, Port::of::<f32>("out")))),
            ("dial", crate::component_maker(|| Component {
                knobs: vec![crate::KnobDecl {
                    name: "k",
                    default: Some(0.0),
                    doc: "its value",
                    step: 1.0,
                    ..crate::KnobDecl::NONE
                }],
                new: crate::node_maker(|k| Box::new(Dial(k.get("k") as u32))),
                ..set_node(false, |_| Box::new(Seeds))
            })),
        ],
        vec![],
        apis(),
    )
}

/// A list kept from call to call, each call adding to it whether it was held elsewhere.
type List = std::sync::Arc<Vec<u32>>;
#[derive(Default)]
struct Grow(List);
impl DynNode for Grow {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = std::sync::Arc::get_mut(&mut self.0).is_none();
        std::sync::Arc::make_mut(&mut self.0).push(u32::from(held));
        io.put(0, self.0.clone());
    }
}

/// How often the list was held elsewhere; keeps it itself with its field set.
struct Held(bool, List);
impl DynNode for Held {
    fn call(&mut self, _: usize, io: &mut Io) {
        let list: &List = io.input(0);
        if self.0 {
            self.1 = list.clone();
        }
        io.put(0, list.iter().sum::<u32>());
    }
}

/// The structure `program` builds.
fn built(program: impl FnOnce(&Structure)) -> BuiltStructure {
    let s = Structure::default();
    program(&s);
    s.built().unwrap_or_else(|e| panic!("{e}"))
}

fn compile(program: impl FnOnce(&Structure)) -> Result<Program, Vec<Invalid>> {
    Program::compile(&built(program), &lib())
}

fn reasons(program: impl FnOnce(&Structure)) -> Vec<String> {
    compile(program)
        .err()
        .expect("expected invalid")
        .into_iter()
        .map(|e| e.to_string())
        .collect()
}

/// The value of node `id`'s first output, shown, after one run (what nothing reads does not
/// run).
fn run(program: impl FnOnce(&Structure), id: &str) -> u32 {
    let mut structure = built(program);
    let node = structure.nodes.iter().find(|n| n.id == id).expect("the node");
    let first = lib().component(&node.component).expect("known").outputs[0].name;
    structure.outputs.push(("shown".into(), End { node: id.into(), port: first.into() }));
    let mut p = Program::compile(&structure, &lib()).unwrap_or_else(|e| panic!("{e:?}"));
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

/// A source `x` feeding the ports `ports` of a sum `s`.
fn fed_sum<'s>(s: &'s Structure, ports: &[&str]) -> (Node<'s>, Node<'s>) {
    let (x, sum) = (s.node("source").named("x"), s.node("sum").named("s"));
    for port in ports {
        sum.read(port, x.out("out"));
    }
    (x, sum)
}

#[test]
fn a_node_needs_only_the_inputs_it_says_it_needs() {
    assert_eq!(run(|s| { fed_sum(s, &["a"]); }, "s"), 1);
    assert_eq!(run(|s| { fed_sum(s, &["b"]); }, "s"), 1);
    let both = |s: &Structure| {
        let (_, sum) = fed_sum(s, &["a"]);
        let y = s.node("source").named("y");
        sum.read("b", y.out("out"));
        sum.read("bias", y.out("out"));
    };
    assert_eq!(run(both, "s"), 3);
    assert_eq!(
        reasons(|s| { fed_sum(s, &["bias"]); }),
        ["s: needs one of its inputs `a`, `b` connected (operand)"]
    );
}

#[test]
fn a_chain_runs_in_dependency_order_whatever_the_file_order() {
    let p = compile(|s: &Structure| {
        let b = s.node("double").named("b");
        let a = s.node("source").named("a");
        b.read("in", a.out("out"));
        s.output(b.out("out")).named("o");
    }).unwrap();
    assert_eq!(p.schedule, vec![(1, 0), (0, 0)]);
}

/// Seeds `s`, halved by `h`, whose done are counted by `c`.
fn halved(s: &Structure) -> (Node<'_>, Node<'_>, Node<'_>) {
    halved_at(s, "in")
}

/// [`halved`], the seeds being what `h`'s input starts as: it is still to be bound.
fn begun(s: &Structure) -> (Node<'_>, Node<'_>, Node<'_>) {
    halved_at(s, "first")
}

fn halved_at<'s>(s: &'s Structure, port: &str) -> (Node<'s>, Node<'s>, Node<'s>) {
    let (seeds, h, c) = (s.node("seeds").named("s"), s.node("halve").named("h"), s.node("count").named("c"));
    h.read(port, seeds.out("out"));
    c.read("in", h.out("done"));
    (seeds, h, c)
}

#[test]
fn an_iterated_edge_runs_its_cycle_in_rounds_until_it_carries_nothing() {
    let rounds = |s: &Structure| {
        let (_, h, _) = begun(s);
        h.read("in", h.out("next")).iterated();
    };
    // 5 and 3 split down to ones: eight, gathered over the rounds.
    assert_eq!(run(rounds, "c"), 8);
    // Without the iterated edge, one round: nothing is done yet.
    assert_eq!(run(|s| { halved(s); }, "c"), 0);
    // Read after the rounds, the fed value joins them too (the last round's is empty).
    let fed = |s: &Structure| {
        let (_, h, _) = begun(s);
        h.read("in", h.out("next")).iterated();
        s.node("count").named("d").read("in", h.out("next"));
    };
    assert_eq!(run(fed, "d"), 4 + 6 + 2);
    assert_eq!(
        reasons(|s: &Structure| {
            let h = s.node("halve").named("h");
            let c = s.node("count").named("c");
            c.read("in", h.out("done"));
            h.read("in", h.out("next")).iterated();
        }),
        ["h.next -> h.in: `h.in` is fed back, and `h.first`, which it starts as, is not connected: the rounds have nothing to begin with"]
    );
    let r = reasons(|s| {
        let h = begun(s).1;
        h.read("in", s.node("seeds").named("t").out("out")).iterated();
    });
    assert_eq!(r, ["t.out -> h.in: mismatched types: an iterated edge closes a cycle of the run, and `f` reads the input without leading to `t.f`, which writes the value"]);
    // The only way back is a late edge: the iterated edge closes no cycle of the run.
    let late = |s: &Structure| {
        let s_2 = s.node("seeds").named("s");
        let t = s.node("halve").named("t");
        let h = s.node("halve").named("h");
        t.read("first", s_2.out("out"));
        h.read("in", t.out("next")).late();
        t.read("in", h.out("next")).iterated();
    };
    let r = reasons(late);
    assert_eq!(r.len(), 1, "{r:?}");
    assert!(r[0].starts_with("h.next -> t.in: mismatched types: an iterated edge closes a cycle of the run"), "{r:?}");
    // (That an iterated edge carries items is refused of a planted type that states a start:
    // `an_iterated_edge_of_other_than_items_is_a_type_mismatch`.)
    let r = reasons(|s: &Structure| {
        let b = s.node("double").named("b");
        b.read("in", b.out("out")).iterated();
    });
    assert_eq!(r, ["b.out -> b.in: `b.in` is fed back by an iterated edge and its type states no input it starts as"]);
}

/// Whatever the timings of the two, a second edge into an input is refused, naming the first.
#[test]
fn a_second_edge_into_an_input_is_refused_naming_both() {
    let marks: [fn(crate::structure::Edge<'_>); 3] = [|_| {}, |e| _ = e.late(), |e| _ = e.iterated()];
    for first in marks {
        for second in marks {
            let r = reasons(|s| {
                let (seeds, h, _) = begun(s);
                first(h.read("in", seeds.out("out")));
                second(h.read("in", h.out("next")));
            });
            let said = "h.next -> h.in: `h.in` takes one edge and `s.out -> h.in` binds it already; several edges enter a node only as members of a list input (`in.0`, `in.1`) where its type declares one";
            assert_eq!(r, [said]);
        }
    }
}

/// That nothing reads an output is found by the compiler, of the program: no component states it.
#[test]
fn a_component_stating_an_output_unread_is_refused() {
    let mut c = component(false, num("out"));
    c.functions[0].writes.push(Write::Unread { port: 0, how: Out::One });
    let e = check_declaration(&c, &lib()).expect_err("refused");
    assert_eq!(e, "`f` states an output unread, which the compiler alone finds");
}

#[test]
fn a_scatter_its_api_runs_several_times_per_call_writes_nothing_but_scatters() {
    static FOUR: crate::Shape = crate::Shape::new(|_| [4, 1]);
    // A planted API running a unique scatter's function several times per call.
    let mut lib = lib();
    let mut twice = lib.apis().iter().find(|(n, _)| *n == "text").expect("text").1.clone();
    twice.facts.repeats = &[crate::Combine::Unique];
    lib.apis_mut().push(("twice", twice));
    let node = |apis: Vec<&'static str>, beside: Option<Write>| {
        let mut writes = vec![Write::Output { port: 0, how: Out::Scatter(crate::Combine::Unique, crate::Extent { input: 0, shape: &FOUR }) }];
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
            pure: false,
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

/// A node whose code asks for a feature none of its component's ports declares is refused,
/// naming the node and the feature; one whose component declares it is made.
#[test]
fn a_feature_no_port_declares_is_refused_by_name() {
    let with = |component: &'static str| {
        compile(|s: &Structure| {
            let a = s.node("source").named("a");
            s.node(component).named("b").read("in", a.out("out"));
        })
    };
    let why = with("asks_undeclared").err().expect("refused").iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n");
    assert!(why.contains("b:") && why.contains("`planted_feature`") && why.contains("only_with"), "{why}");
    with("asks_declared").unwrap_or_else(|e| panic!("{e:?}"));
}

/// The features used by what is shown, by view: one on for a node the value shown is made
/// through, though its output carries nothing on and says so of no feature; one read as a part of
/// the view; one held by the view itself, shown as it enters or passed on. Not used: one no node
/// on the way declares, one of a view that does not feed what is shown, one not requested. A
/// structure whose features are refused, a component not known and an output there is none of
/// tell nothing.
#[test]
fn the_features_used_are_those_on_for_what_feeds_the_values_shown() {
    const LIT: crate::Feature = crate::Feature { name: "lit", doc: "", concerns: &[] };
    let mut lib = lib();
    let declares = || Component { inputs: vec![look(), Port::of::<u32>("extra").optional().only_with(LIT)], ..component(true, num("out")) };
    let reads = || Component { inputs: vec![look().reads("lit")], ..component(true, num("out")) };
    let passes = || component(true, look().carries("view"));
    let passes = move || Component { inputs: vec![look()], ..passes() };
    let gives = || Component { inputs: vec![look()], ..component(true, num("out").only_with(LIT)) };
    lib.components_mut().push(("declares", crate::component_maker(declares)));
    lib.components_mut().push(("reads", crate::component_maker(reads)));
    lib.components_mut().push(("passes", crate::component_maker(passes)));
    lib.components_mut().push(("gives", crate::component_maker(gives)));
    let of = |lit: f64, more: &dyn Fn(&Structure)| {
        built(|s| {
            let v = s.input("Look").named("v").field("lit", lit);
            let w = s.input("Look").named("w").field("lit", 1.0);
            let on = |component: &str, name: &str, view| {
                let n = s.node(component).named(name);
                n.read("view", view);
                n
            };
            let through = s.node("double").named("through");
            through.read("in", on("declares", "a", v).out("out"));
            on("viewed", "beside", v);
            on("declares", "other", w);
            on("reads", "part", v);
            on("passes", "passed", v);
            more(s);
        })
    };
    let used = |g: &BuiltStructure, shown: &[(&str, &str)]| {
        let shown: Vec<End> = shown.iter().map(|&(node, port)| End { node: node.into(), port: port.into() }).collect();
        crate::features::used(g, &lib, &shown)
    };
    let (v, w) = (("v".to_string(), "lit"), ("w".to_string(), "lit"));
    let g = of(1.0, &|_| {});
    let supported = crate::features::apply(&{
        let mut g = g.clone();
        g.outputs.push(("o".into(), End { node: "through".into(), port: "out".into() }));
        g
    }, &lib).unwrap().1;
    assert!(supported[0].supported.is_empty(), "the output says it supports it: {supported:?}");
    for (shown, uses) in [
        (&[][..], vec![]),
        (&[("through", "out")], vec![v.clone()]),
        (&[("beside", "out")], vec![]),
        (&[("other", "out")], vec![w.clone()]),
        (&[("other", "out"), ("beside", "out"), ("through", "out")], vec![v.clone(), w.clone()]),
        (&[("part", "out")], vec![v.clone()]),
        (&[("passed", "view")], vec![v.clone()]),
        (&[("v", crate::structure::INPUT_PORT)], vec![v.clone()]),
    ] {
        assert_eq!(used(&g, shown), Some(uses), "{shown:?}");
    }
    let off = of(0.0, &|_| {});
    assert_eq!(used(&off, &[("through", "out"), ("part", "out"), ("passed", "view")]), Some(vec![]), "not requested");
    assert_eq!(used(&g, &[("through", "nothing")]), None);
    let unknown = of(1.0, &|s| {
        s.node("nothing").named("unknown");
    });
    assert_eq!(used(&unknown, &[("unknown", "out")]), None);
    let refused = of(0.0, &|s| {
        let gives = s.node("gives").named("gives");
        gives.read("view", s.input("Look").named("x"));
        s.node("double").named("reader").read("in", gives.out("out"));
    });
    assert_eq!(used(&refused, &[("beside", "out")]), None);
}

#[test]
fn invalid_structures_say_why_where() {
    let r = reasons(|s: &Structure| {
        let a = s.node("other").named("a");
        let b = s.node("double").named("b");
        b.read("in", a.out("out"));
    });
    assert!(r[0].starts_with("a.out -> b.in: mismatched types"), "{r:?}");
    assert_eq!(
        reasons(|s: &Structure| {
            s.node("double").named("b");
        }),
        ["b: needs input `in`, which is not connected"]
    );
    assert_eq!(
        reasons(|s: &Structure| {
            s.node("source").named("a").knob("k", 1);
        }),
        ["a: `source` has no knob `k`"]
    );
    assert_eq!(
        reasons(|s: &Structure| {
            s.node("nothing").named("a");
        }),
        ["a: no component `nothing` in the library"]
    );
    let r =
        reasons(|s: &Structure| {
            let a = s.node("double").named("a");
            let b = s.node("double").named("b");
            b.read("in", a.out("out"));
            a.read("in", b.out("out"));
        });
    assert_eq!(r, ["a.f, b.f: a cycle with no timing to break it"]);
    let r = reasons(|s: &Structure| {
        let a = s.node("bare").named("a");
        let b = s.node("double").named("b");
        b.read("in", a.out("out")).gate(Gate::default().knob("latency", 0));
    });
    assert_eq!(
        r,
        ["a.out -> b.in: mismatched types: a gate on an edge carrying u32, which has no stored form to send: a gate sends what crosses as bytes, and a value is bytes only in its type's stored form"]
    );
    let r = reasons(|s: &Structure| {
        let a = s.node("bare").named("a");
        s.output(a.out("out")).named("shown");
    });
    assert!(
        r[0].starts_with("a.out: mismatched types: output `shown` carries u32, which has no stored form"),
        "{r:?}"
    );
    // So too where the API holds words: one reason for one fault.
    let r = reasons(|s: &Structure| {
        let k = s.unit(&["dev"]).named("k");
        let a = s.node("text_source").named("a").within(k);
        s.output(a.out("out")).named("shown");
    });
    assert_eq!(r, ["a.out: mismatched types: output `shown` carries u32, which has no stored form"]);
}

#[test]
fn devices_apis_and_units_are_chosen_or_refused_generically() {
    // The default unit lives on the host's device, whose only API is `native`.
    assert_eq!(run(|s: &Structure| {
        s.node("source").named("a").api("native");
    }, "a"), 1);
    // An API is refused only for want of a device of the unit supporting it.
    assert_eq!(
        reasons(|s: &Structure| {
            s.node("source").named("a").api("text");
        }),
        ["a: no device of its unit supports API `text` (`host` supports native)"]
    );
    // On a device supporting it, what is missing is the component's code.
    assert_eq!(
        reasons(|s: &Structure| {
            let k = s.unit(&["dev"]).named("k");
            s.output(s.node("source").named("a").within(k).out("out")).named("shown");
        }),
        ["a.f: runs on `dev` and has no `text` code"]
    );
    // A unit of two devices: the API decides the device where only one supports it.
    let both = |on: &'static [&'static str]| {
        move |s: &Structure| {
            let k = s.unit(&["host", "dev"]).named("k");
            s.output(s.node("source").named("a").within(k).on(on).out("out")).named("read");
        }
    };
    assert_eq!(run(both(&[]), "a"), 1);
    assert_eq!(run(both(&["host"]), "a"), 1);
    assert_eq!(
        reasons(both(&["dev"])),
        ["a.f: runs on `dev` and has no `text` code"]
    );
    // Splitting across devices: only per-index work over a grid without state splits.
    assert_eq!(
        reasons(both(&["host", "dev"])),
        [
            "a: is split across devices, and `f` is not a function over a grid writing one value per index or scattering, and no state"
        ]
    );
    assert_eq!(
        reasons(both(&["host", "host"])),
        ["a: device `host` given twice"]
    );
    assert_eq!(
        reasons(|s: &Structure| {
            s.unit(&["elsewhere"]).named("k");
        }),
        ["k: no device `elsewhere` in this run (there are: host, dev)"]
    );
}

/// What nothing reads is not asked whether it can run where it stands: a node with no code there, or
/// split where it cannot be, is refused once an output takes what it makes, itself or through
/// another node, also while that output is not asked for.
#[test]
fn what_nothing_reads_is_not_refused_for_where_it_stands() {
    let mut lib = lib();
    let apart = crate::ApiDecl { reaches: || vec![crate::Reach { device: "dev", host: false }], ..lib.apis()[1].1.clone() };
    lib.apis_mut().push(("apart", apart));
    // Per way to stand: the node's devices, those it names, and why it cannot.
    let ways: [(&[&str], &[&str], &str); 2] = [
        (&["dev"], &[], "`source` has code in none of the APIs of its unit's devices"),
        (&["host", "dev"], &["host", "dev"], "is split across devices, and `f` is not a function over a grid"),
    ];
    for (devices, on, why) in ways {
        let made = |shown: Option<&str>| {
            let g = built(|s: &Structure| {
                let k = s.unit(devices).named("k");
                let here = s.node("source").named("here");
                let there = s.node("source").named("there").within(k).on(on);
                let after = s.node("double").named("after");
                after.read("in", there.out("out"));
                s.output(here.out("out")).named("here");
                match shown {
                    Some("there") => s.output(there.out("out")).named("shown"),
                    Some(_) => s.output(after.out("out")).named("shown"),
                    None => return,
                };
            });
            Program::compile(&g, &lib)
        };
        let mut p = made(None).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(p.next_values().unwrap()[0].words[..], [1], "{why}");
        for shown in ["there", "after"] {
            let e = made(Some(shown)).err().expect("refused");
            assert!(e.iter().any(|e| e.at == "there" && e.reason.contains(why)), "{shown}: {e:?}");
        }
    }
}

#[test]
fn the_time_of_each_function_is_measured_when_asked_and_only_then() {
    let structure = built(|s| {
        let x = s.node("source").named("x");
        let (h, l) = (s.node("slow").named("h"), s.node("double").named("l"));
        h.read("in", x.out("out"));
        l.read("in", x.out("out"));
        s.output(h.out("out")).named("h");
        s.output(l.out("out")).named("l");
    });
    let mut off = Program::compile(&structure, &lib()).unwrap();
    off.next_values().unwrap();
    assert!(off.times().is_empty() && crate::Status::of(&off).node_times().is_empty());
    let on = Options { time_functions: true, ..Options::default() };
    let mut p = Program::compile_with(&structure, &lib(), on).unwrap();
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
    let structure = built(|s| {
        let x = s.node("source").named("x");
        let h = s.node("slow").named("h");
        h.read("in", x.out("out"));
    });
    let mut off = Program::compile(&structure, &lib()).unwrap();
    crate::renderer::shoot(&mut off, vec![], vec![], true);
    assert!(off.parts().is_empty() && off.shot_time().is_none());
    let on = Options { time_functions: true, ..Options::default() };
    let mut p = Program::compile_with(&structure, &lib(), on).unwrap();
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

/// A node keeping the value it gave owns it alone when it is called again, unless a reader
/// keeps it too.
#[test]
fn a_value_given_is_let_go_before_its_writer_is_called_again() {
    for (reader, held) in [("reads_list", 0), ("keeps_list", 3)] {
        let structure = built(|s| {
            let list = s.node("grow").named("g");
            let read = s.node(reader).named("r");
            read.read("in", list.out("out"));
            s.output(read.out("out")).named("o");
        });
        let mut p = Program::compile(&running_all(&structure), &lib()).unwrap();
        let last = (0..4).map(|_| p.next_values().unwrap().remove(0).words).last();
        assert_eq!(last.unwrap()[..], [held], "{reader}");
    }
}

/// An output nothing wrote since it was last read is not read back again: a run in which no
/// function ran reads none and hands the reader the very words it got before (the same shared
/// buffer, no word copied); a run whose writers ran reads them, copying each word once, and
/// with the feature not requested every run does.
#[test]
fn an_output_nothing_wrote_since_it_was_read_is_not_read_again() {
    let structure = built(|s| {
        let s_2 = s.node("seeds").named("s");
        s.output(s_2.out("out")).named("o");
    });
    let mut p = Program::compile(&structure, &lib()).unwrap();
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
    let mut p = Program::compile(&running_all(&structure), &lib()).unwrap();
    for _ in 0..3 {
        assert_eq!(p.next_values().unwrap(), first);
        assert_eq!((p.ran().len(), p.outputs_read()), (1, 1));
        assert_eq!(p.words_copied(), first[0].words.len());
    }
}

/// The feature not requested, nothing is counted or marked for it, from the next run on; what
/// was read before counts begun anew is not taken for a run's of theirs. Any view requesting it
/// is enough; a value but 0 and 1 is refused, set and stated, and so is a knob of its name at no
/// view.
#[test]
fn what_did_not_change_is_skipped_while_a_view_requests_it() {
    let structure = built(|s| {
        s.output(s.node("dial").named("a").out("out")).named("o");
    });
    let run = |p: &mut Program| (p.next_values().unwrap().remove(0).words[0], p.ran().len(), p.unchanged.counts());
    let mut p = Program::compile(&running_all(&structure), &lib()).unwrap();
    for _ in 0..3 {
        assert_eq!(run(&mut p), (1, 1, false));
    }
    p.set_knob("v", SKIP_UNCHANGED.name, 1.0).unwrap();
    assert_eq!(run(&mut p), (1, 1, true), "the first run runs everything");
    assert_eq!(run(&mut p), (1, 0, true));
    p.set_knob("v", SKIP_UNCHANGED.name, 0.0).unwrap();
    assert_eq!(run(&mut p), (1, 1, false));
    // Read at the first count of the one before; not asked for while a run changes it.
    p.set_knob("v", SKIP_UNCHANGED.name, 1.0).unwrap();
    assert_eq!(run(&mut p), (1, 1, true));
    p.set_knob("v", SKIP_UNCHANGED.name, 0.0).unwrap();
    p.want_outputs(Some(&[])).unwrap();
    p.next_values().unwrap();
    p.set_knob("a", "k", 4.0).unwrap();
    p.set_knob("v", SKIP_UNCHANGED.name, 1.0).unwrap();
    p.next_values().unwrap();
    p.want_outputs(None).unwrap();
    assert_eq!(run(&mut p), (5, 0, true), "the words the last run left");
    let mut two = running_all(&structure);
    two.inputs.push(crate::structure::InputSpec { name: "w".into(), ..asking_view(1.0) });
    let mut p = Program::compile(&two, &lib()).unwrap();
    assert!(run(&mut p).2);
    p.set_knob("w", SKIP_UNCHANGED.name, 0.0).unwrap();
    assert!(!run(&mut p).2);
    assert!(p.set_knob("w", SKIP_UNCHANGED.name, 0.5).unwrap_err().contains("not 0.5"));
    assert!(p.set_knob("a", SKIP_UNCHANGED.name, 0.0).is_err());
    let mut wrong = structure.clone();
    wrong.inputs.push(asking_view(2.0));
    let e = said(&Program::compile(&wrong, &lib()).err().expect("refused"));
    assert!(e.contains("`skip_unchanged` requests a feature") && e.contains("not 2"), "{e}");
}

/// A planted set of changes, each a number to add.
struct Steps(Vec<u32>);

fn steps(name: &'static str) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Steps>().expect("steps").0.clone();
    let stored = crate::Stored::new(1, upload, |w, _, _| Box::new(Steps(w.to_vec())));
    Port::of::<Steps>(name).stored(stored).changes(crate::end_to_end)
}

/// The changes a test tells a source to give.
type Told = std::sync::Arc<std::sync::Mutex<Vec<u32>>>;

/// Gives the changes it is told, at each of its runs.
struct Tells(Told);
impl DynNode for Tells {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Steps(self.0.lock().unwrap().clone()));
    }
}

/// Adds the changes it reads to its state and gives the sum, its input `base` added where it has
/// one; its second function adds 100.
struct Folds(u32);
impl DynNode for Folds {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 1 {
            self.0 += 100;
            return;
        }
        self.0 += io.input::<Steps>(0).0.iter().sum::<u32>();
        let base = if io.inputs.len() > 1 { *io.input::<u32>(1) } else { 0 };
        io.put(0, self.0 + base);
    }
}

/// Counts the changes it reads and hands them on.
struct HandsOn(u32);
impl DynNode for HandsOn {
    fn call(&mut self, _: usize, io: &mut Io) {
        let all = io.input::<Steps>(0).0.clone();
        self.0 += all.len() as u32;
        io.put(0, Steps(all));
    }
}

/// The sources `a` and `b`, telling what is told, and the functions folding changes.
fn folding(a: &Told, b: &Told) -> Library {
    let once = |name, reads: Vec<Read>, writes: Vec<Write>| FnDecl { reads, writes, apis: vec!["native"], ..FnDecl::new(name, crate::Domain::Once) };
    let read = |input| Read::Input { input, how: Access::AtAny };
    let one = Write::Output { port: 0, how: Out::One };
    let tells = |told: &Told| {
        let told = told.clone();
        Component {
            outputs: vec![steps("out")],
            functions: vec![FnDecl { pure: false, ..once("tell", vec![], vec![one]) }],
            ..Component::new("", crate::node_maker(move |_| Box::new(Tells(told.clone()))))
        }
    };
    let folds = Component {
        inputs: vec![steps("changes")],
        outputs: vec![num("out")],
        functions: vec![once("fold", vec![read(0), Read::State], vec![Write::State, one])],
        ..Component::new("", crate::node_maker(|_| Box::new(Folds(0))))
    };
    let mut beside = folds.clone();
    beside.inputs.push(Port::of::<u32>("base"));
    beside.functions[0].reads.push(read(1));
    let mut poked = folds.clone();
    poked.functions.push(FnDecl { pure: false, ..once("poke", vec![], vec![Write::State]) });
    let mut regardless = folds.clone();
    regardless.functions[0].pure = false;
    let hands_on = Component { outputs: vec![steps("out")], new: crate::node_maker(|_| Box::new(HandsOn(0))), ..folds.clone() };
    let all = [("a", tells(a)), ("b", tells(b)), ("folds", folds), ("beside", beside), ("poked", poked), ("regardless", regardless), ("hands_on", hands_on), ("viewed", viewed())];
    let made = all.into_iter().map(|(name, c)| (name, crate::component_maker(move || c.clone()))).collect();
    Library::new(made, vec![], apis())
}

/// A change set at an input node is received by one run: left standing, it is folded by no
/// second, whether what did not change is skipped or every function runs each time.
#[test]
fn a_change_set_once_is_received_once() {
    let structure = built(|s| {
        let folds = s.node("folds").named("folds");
        folds.read("changes", s.input("Steps").named("k"));
        s.output(folds.out("out")).named("sum");
    });
    let lib = folding(&Told::default(), &Told::default());
    let element = crate::InputElement::of("Steps", &[]);
    for g in [structure.clone(), running_all(&structure)] {
        let mut p = Program::compile(&g, &lib).unwrap();
        p.set_input("k", &element, vec![1, 2]).unwrap();
        let sums: Vec<u32> = (0..3).map(|_| p.next_values().unwrap()[0].words[0]).collect();
        assert_eq!(sums, [3, 3, 3]);
        p.set_input("k", &element, vec![4]).unwrap();
        assert_eq!(p.next_values().unwrap()[0].words[0], 7);
    }
}

/// Changes set one after another before a run are all received by it, oldest first and each
/// once, a field set between them of the one before; the value given whole once the input was
/// named as filling a state begun again replaces what waits, and those set after it join it.
#[test]
fn changes_set_before_a_run_are_all_received_by_it() {
    let structure = built(|s| {
        let folds = s.node("hands_on").named("folds");
        folds.read("changes", s.input("Steps").named("k"));
        s.output(folds.out("out")).named("steps");
    });
    let lib = folding(&Told::default(), &Told::default());
    let element = crate::InputElement::of("Steps", &[]);
    for g in [structure.clone(), running_all(&structure)] {
        let mut p = Program::compile(&g, &lib).unwrap();
        let received = |p: &mut Program, set: &[&[u32]]| {
            set.iter().for_each(|v| p.set_input("k", &element, v.to_vec()).unwrap());
            p.next_values().unwrap()[0].words.to_vec()
        };
        assert_eq!(received(&mut p, &[&[1], &[2, 3], &[], &[4]]), [1, 2, 3, 4]);
        assert_eq!(received(&mut p, &[]), []);
        assert_eq!(received(&mut p, &[&[5]]), [5]);
        // More than are kept apart.
        let many: Vec<Vec<u32>> = (0..5).map(|k| vec![k; crate::PILE_FLOOR]).collect();
        assert_eq!(received(&mut p, &many.iter().map(|v| &v[..]).collect::<Vec<_>>()), many.concat());
        p.set_input("k", &element, vec![6]).unwrap();
        p.start_over("folds").unwrap();
        p.set_input("k", &element, vec![7]).unwrap();
        assert_eq!(p.restarted(), ["k"]);
        assert_eq!(received(&mut p, &[&[6, 7], &[8]]), [6, 7, 8]);
        // What is kept for a program made anew is what this one received last.
        assert_eq!(p.inputs_set()[0].words.as_ref().unwrap().1.one()[..], [6, 7, 8]);
    }
}

/// A pure function folding changes into its state runs in no run in which every change it reads
/// is empty and nothing else it reads differs, its output kept: its changes' source runs each
/// time all the same. It runs where another input was written or another function wrote its
/// state, each time where it states itself not pure or gives changes itself (none is given
/// twice), and at the next change.
#[test]
fn an_empty_change_runs_no_function_folding_changes() {
    let (a, b) = (Told::default(), Told::default());
    let structure = built(|s| {
        let (a, b) = (s.node("a").named("a"), s.node("b").named("b"));
        let fold = |name: &str, id: &str, from: &Node| {
            let n = s.node(name).named(id);
            n.read("changes", from.out("out"));
            s.output(n.out("out")).named(id);
            n
        };
        let base = fold("folds", "base", &b);
        fold("folds", "folds", &a);
        fold("beside", "beside", &a).read("base", base.out("out"));
        fold("poked", "poked", &a);
        fold("regardless", "regardless", &a);
        fold("folds", "after", &fold("hands_on", "hands_on", &a));
    });
    let tell = |p: &mut Program, to_a: &[u32], to_b: &[u32]| {
        (*a.lock().unwrap(), *b.lock().unwrap()) = (to_a.to_vec(), to_b.to_vec());
        let out = p.next_values().unwrap();
        let of = |name: &str| out.iter().find(|o| o.name == name).expect("an output").words.to_vec();
        let sums = ["folds", "base", "beside", "after"].map(|name| of(name)[0]);
        let mut ran: Vec<String> = p.ran().into_iter().filter(|f| !f.ends_with(".tell")).collect();
        ran.sort();
        (sums, of("hands_on"), ran)
    };
    let always = ["hands_on.fold", "poked.fold", "poked.poke", "regardless.fold"];
    let and = |more: &[&str]| {
        let mut all: Vec<String> = always.iter().chain(more).map(|f| f.to_string()).collect();
        all.sort();
        all
    };
    let every = and(&["after.fold", "base.fold", "beside.fold", "folds.fold"]);
    let lib = folding(&a, &b);
    let mut p = Program::compile(&structure, &lib).unwrap();
    assert_eq!(tell(&mut p, &[1, 2], &[5]), ([3, 5, 8, 3], vec![1, 2], every.clone()));
    for _ in 0..3 {
        assert_eq!(tell(&mut p, &[], &[]), ([3, 5, 8, 3], vec![], and(&[])));
    }
    assert_eq!(tell(&mut p, &[], &[7]), ([3, 12, 15, 3], vec![], and(&["base.fold", "beside.fold"])));
    assert_eq!(tell(&mut p, &[], &[]), ([3, 12, 15, 3], vec![], and(&[])));
    assert_eq!(tell(&mut p, &[3], &[]), ([6, 12, 18, 6], vec![3], and(&["after.fold", "beside.fold", "folds.fold"])));
    assert_eq!(tell(&mut p, &[], &[]), ([6, 12, 18, 6], vec![], and(&[])));
    let mut p = Program::compile(&running_all(&structure), &lib).unwrap();
    assert_eq!(tell(&mut p, &[1, 2], &[5]).2, every);
    assert_eq!(tell(&mut p, &[], &[]), ([3, 5, 8, 3], vec![], every));
}

/// An output kept from run to run is handed out shared: two runs in which nothing changed
/// give the very words of the run before (the same allocation, also by
/// [`Program::next_stored`]); a run after a change gives other words, then shared again.
#[test]
fn an_unchanged_output_is_handed_out_as_the_same_words() {
    let structure = built(|s| {
        let a = s.node("dial").named("a");
        s.output(a.out("out")).named("o");
    });
    let mut p = Program::compile(&structure, &lib()).unwrap();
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

/// A value between a knob's steps is read as its nearest step, compiled and set live alike, and
/// never refused: `k` (step 1) at 2.4 reads 2, set live to 6.6 reads 7, then to 7.2 the same 7.
#[test]
fn a_value_between_steps_reads_as_its_nearest_step() {
    let structure = built(|s| {
        s.output(s.node("dial").named("a").knob("k", 2.4).out("out")).named("o");
    });
    let mut p = Program::compile(&structure, &lib()).unwrap();
    assert_eq!(&*p.next_values().unwrap().remove(0).words, &[3][..]);
    p.set_knob("a", "k", 6.6).unwrap();
    assert_eq!(&*p.next_values().unwrap().remove(0).words, &[8][..]);
    p.set_knob("a", "k", 7.2).unwrap();
    assert_eq!(&*p.next_values().unwrap().remove(0).words, &[8][..]);
    assert_eq!(p.plan.nodes.iter().find(|n| n.id == "a").unwrap().knobs.get("k"), 7.0);
}

/// An output not asked for is not read back: with two outputs and one asked for, a run
/// changing both reads one; a run changing none reads none; the other asked for later is
/// read once, with the value the last run writing it wrote (not the one read before it was
/// left out), and then not again while nothing writes it. Asking for no output by name is
/// refused.
#[test]
fn an_output_not_asked_for_is_not_read_back() {
    // The two outputs arrive together, one group's: one part, the caller's.
    let text = |s: &Structure| {
        let a = s.node("dial").named("a");
        let b = s.node("dial").named("b");
        s.output(s.group("two numbers").member("a", a.out("out")).member("b", b.out("out"))).named("o");
    };
    let mut lib = lib();
    lib.components_mut().push(("two", crate::component_maker(|| Component { inputs: vec![two_numbers()], ..component(false, num("out")) })));
    let mut p = Program::compile(&built(text), &lib).unwrap();
    let words =
        |o: &[Output]| o.iter().map(|o| (o.name.clone(), o.words.to_vec())).collect::<Vec<_>>();
    let pair = |n: &str, v: u32| (n.to_string(), vec![v]);
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 1), pair("o.b", 1)]);
    assert_eq!(p.outputs_read(), 2);
    assert!(p.want_outputs(Some(&["o.a", "oc"])).unwrap_err().contains("oc"));
    p.want_outputs(Some(&["o.a"])).unwrap();
    for v in 2..5 {
        p.set_knob("a", "k", f64::from(v)).unwrap();
        p.set_knob("b", "k", f64::from(10 * v)).unwrap();
        assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 1 + v)]);
        assert_eq!((p.ran().len(), p.outputs_read()), (2, 1));
        assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 1 + v)]);
        assert_eq!((p.ran().len(), p.outputs_read()), (0, 0));
    }
    p.want_outputs(None).unwrap();
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 5), pair("o.b", 41)]);
    assert_eq!((p.ran().len(), p.outputs_read()), (0, 1));
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 5), pair("o.b", 41)]);
    assert_eq!(p.outputs_read(), 0);
    p.want_outputs(Some(&["o.b"])).unwrap();
    p.set_knob("b", "k", 7.0).unwrap();
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.b", 8)]);
    assert_eq!(p.outputs_read(), 1);
}

/// An output not asked for is not computed: two outputs from two nodes, one asked for, the
/// program compiled anew holds no call of the other's node; the other asked for again, it is
/// compiled for once more and gives its value with the knob set on its node while it was left
/// out. One compile per switch. Asked for fewer outputs a moment only (fewer runs than
/// `narrow_after`), nothing is compiled; built in the background, the program running gives
/// the outputs it computes until the one compiled takes over between two runs.
#[test]
fn an_output_not_asked_for_is_not_computed() {
    // The two outputs arrive together, one group's: one part, the caller's.
    let structure = built(|s| {
        let a = s.node("dial").named("a");
        let b = s.node("dial").named("b");
        s.output(s.group("two numbers").member("a", a.out("out")).member("b", b.out("out"))).named("o");
    });
    let mut lib = lib();
    lib.components_mut().push(("two", crate::component_maker(|| Component { inputs: vec![two_numbers()], ..component(false, num("out")) })));
    let at_once = Options { narrow_after: 0, builds: Builds::Wait, ..Options::default() };
    let mut p = Program::compile_with(&structure, &lib, at_once).unwrap();
    let words =
        |o: &[Output]| o.iter().map(|o| (o.name.clone(), o.words.to_vec())).collect::<Vec<_>>();
    let pair = |n: &str, v: u32| (n.to_string(), vec![v]);
    let of = |p: &Program, node: &str| {
        p.calls().iter().filter(|c| c.starts_with(&format!("{node}."))).count()
    };
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 1), pair("o.b", 1)]);
    assert_eq!((of(&p, "a"), of(&p, "b"), p.asking().computes), (1, 1, None));
    p.want_outputs(Some(&["o.a"])).unwrap();
    let asking = p.asking();
    let counts = (asking.computes, asking.switches, asking.compiles.len());
    assert_eq!(counts, (Some(vec!["o.a".into()]), 1, 1));
    assert_eq!((of(&p, "a"), of(&p, "b")), (1, 0), "{:?}", p.calls());
    p.set_knob("a", "k", 3.0).unwrap();
    p.set_knob("b", "k", 6.0).unwrap();
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 4)]);
    p.want_outputs(Some(&["o.a", "o.b"])).unwrap();
    assert_eq!((p.asking().switches, p.asking().compiles.len()), (2, 2));
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.a", 4), pair("o.b", 7)]);
    assert_eq!((of(&p, "a"), of(&p, "b")), (1, 1));

    // Built in the background and asked for fewer a moment only: nothing compiled.
    let later = Options { narrow_after: 3, ..Options::default() };
    let mut p = Program::compile_with(&structure, &lib, later).unwrap();
    p.next_values().unwrap();
    p.want_outputs(Some(&["o.b"])).unwrap();
    p.next_values().unwrap();
    p.want_outputs(None).unwrap();
    (0..5).for_each(|_| drop(p.next_values().unwrap()));
    assert!(p.asking().compiles.is_empty());
    // Asked for long enough: compiled once, the outputs asked for given all the while.
    p.want_outputs(Some(&["o.b"])).unwrap();
    let mut runs = 0;
    while p.asking().switches == 0 {
        assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.b", 1)]);
        runs += 1;
        assert!(runs < 10_000, "never taken over");
        std::thread::yield_now();
    }
    assert_eq!((of(&p, "a"), p.asking().compiles.len()), (0, 1));
    assert_eq!(words(&p.next_values().unwrap()), vec![pair("o.b", 1)]);
}

/// A type of members, two sets of numbers `a` and `b`: what must arrive together of two outputs.
struct TwoNumbers;

/// The library with `knobbed` (a number, its knob `k` plus one), `taking` (`double` taking
/// an asynchronous edge) and the group `two counts`, two numbers arriving together: one part.
fn knobbed() -> Library {
    let mut lib = lib();
    let make = || Component {
        knobs: vec![crate::KnobDecl { name: "k", default: Some(0.0), doc: "its value", ..crate::KnobDecl::NONE }],
        new: crate::node_maker(|k| Box::new(Num(k.get("k") as u32))),
        ..component(false, num("out"))
    };
    lib.components_mut().push(("knobbed", crate::component_maker(make)));
    let taking = || Component { inputs: vec![Port::of::<u32>("in").asynchronous()], ..component(true, num("out")) };
    lib.components_mut().push(("taking", crate::component_maker(taking)));
    let two = || Component { inputs: vec![two_counts()], ..component(false, num("out")) };
    lib.components_mut().push(("two counts", crate::component_maker(two)));
    lib
}

/// Narrowed at once, compiled before the first run, producers run after each run of the
/// caller's part, no parts merged.
fn narrowed_at_once() -> Options {
    Options { narrow_after: 0, builds: Builds::Wait, deterministic: true, merge: Merge::Off, ..Options::default() }
}

/// What the caller's part gives its producers is computed whatever outputs are asked for: a
/// pure node of the caller's part (`plan`) read asynchronously by a producer (`load`) whose value
/// the output asked for reads asynchronously in turn still runs with the other output left out,
/// so the knob set on its source after the narrowing reaches the output asked for.
#[test]
fn what_the_callers_part_gives_a_producer_is_computed_whatever_is_asked() {
    let structure = built(|s| {
        let a = s.node("knobbed").named("a");
        let plan = s.node("double").named("plan");
        plan.read("in", a.out("out"));
        let load = s.node("taking").named("load");
        load.read("in", plan.out("out")).asynchronous();
        let walk = s.node("taking").named("walk");
        walk.read("in", load.out("out")).asynchronous();
        s.output(s.group("two counts").member("a", walk.out("out")).member("b", a.out("out"))).named("o");
    });
    let mut p = Program::compile_with(&structure, &knobbed(), narrowed_at_once()).unwrap();
    let given = |p: &mut Program| p.next_values().unwrap().iter().find(|o| o.name == "o.a").unwrap().words[0];
    let values: Vec<u32> = (0..4).map(|_| given(&mut p)).collect();
    assert_eq!(values.last(), Some(&8), "{values:?}");
    p.want_outputs(Some(&["o.a"])).unwrap();
    assert_eq!(p.asking().switches, 1);
    p.set_knob("a", "k", 4.0).unwrap();
    let values: Vec<u32> = (0..4).map(|_| given(&mut p)).collect();
    assert_eq!(values.last(), Some(&40), "the plan given the producer as the knob set: {values:?}");
    assert!(p.calls().iter().any(|c| c.starts_with("plan.")), "{:?}", p.calls());
}

/// A late edge whose reader was left out reads, asked for again, the value of the run before
/// or, where its source did not run then, the empty value as at a first run, never an older
/// one: `r` reads `d` late; with `debug` left out neither runs; asked for again, `r` reads
/// nothing (0 doubled) in the first run, then the depth of the knob set while it was out.
#[test]
fn a_late_edge_asked_for_again_reads_no_value_older_than_the_run_before() {
    let structure = built(|s| {
        let a = s.node("knobbed").named("a");
        let d = s.node("double").named("d");
        d.read("in", a.out("out"));
        let r = s.node("double").named("r");
        r.read("in", d.out("out")).late();
        let b = s.node("source").named("b");
        s.output(s.group("two counts").member("a", r.out("out")).member("b", b.out("out"))).named("o");
    });
    let mut p = Program::compile_with(&structure, &knobbed(), narrowed_at_once()).unwrap();
    let debug = |p: &mut Program| p.next_values().unwrap().iter().find(|o| o.name == "o.a").map(|o| o.words[0]);
    assert_eq!([debug(&mut p), debug(&mut p)], [Some(0), Some(4)]);
    p.want_outputs(Some(&["o.b"])).unwrap();
    p.set_knob("a", "k", 2.0).unwrap();
    for _ in 0..3 {
        assert_eq!(debug(&mut p), None);
        assert!(!p.calls().iter().any(|c| c.starts_with("d.") || c.starts_with("r.")), "{:?}", p.calls());
    }
    p.want_outputs(None).unwrap();
    assert_eq!(p.asking().switches, 2);
    assert_eq!([debug(&mut p), debug(&mut p)], [Some(0), Some(12)], "the empty value, then the run before's");
}

/// A set of as many sevens as its input says, written whole by one call, and the size of a set
/// read late times 100 plus its sum, read with the number it is as large as.
struct Sevens;
impl DynNode for Sevens {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<Set>(0, vec![7; *io.input::<u32>(0) as usize]);
    }
}
struct Measured;
impl DynNode for Measured {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: &Set = io.input(1);
        io.put(0, 100 * set.len() as u32 + set.iter().sum::<u32>());
    }
}

/// The grid of one row as wide as the number at input 0.
static ROW: crate::Shape = crate::Shape::new(|w| [w[0], 1]);
const WIDE: crate::GridSize = crate::Extent { input: 0, shape: &ROW };

/// `Sevens`, its once-a-run function writing its output as `how`.
fn sevens(how: Out) -> Component {
    let mut c = component(true, set_port("out"));
    c.inputs = vec![num("size")];
    c.functions[0].writes = vec![Write::Output { port: 0, how }];
    Component { new: crate::node_maker(|_| Box::new(Sevens)), ..c }
}

/// `knobbed`, `sevens` over the grid its input states, and `measured`, reading it.
fn grids() -> Library {
    let mut lib = knobbed();
    lib.components_mut().push(("sevens", crate::component_maker(|| sevens(Out::Whole(WIDE)))));
    lib.components_mut().push(("measured", crate::component_maker(|| {
        let mut c = component(true, num("out"));
        c.inputs = vec![num("size"), set_port("in")];
        c.functions[0].reads.push(Read::Input { input: 1, how: Access::AtAny });
        Component { new: crate::node_maker(|_| Box::new(Measured)), ..c }
    })));
    lib
}

/// A grid one call writes whole, read late at any index: the empty grid of the size its
/// writer states now where the size is another than the run before's, as at a first run.
#[test]
fn a_grid_written_whole_by_one_call_is_fitted_where_it_is_read_late() {
    let lib = grids();
    let structure = built(|s| {
        let size = s.node("knobbed").named("size");
        let grid = s.node("sevens").named("grid");
        grid.read("size", size.out("out"));
        let seen = s.node("measured").named("seen");
        seen.read("size", size.out("out"));
        seen.read("in", grid.out("out")).late();
        s.output(seen.out("out")).named("o");
    });
    let mut p = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let mut runs = |k: f64| {
        p.set_knob("size", "k", k).unwrap();
        [0, 1].map(|_| p.next_values().unwrap()[0].words[0])
    };
    assert_eq!([runs(2.0), runs(4.0)], [[300, 321], [500, 535]]);
}

/// How many numbers the set it reads holds.
fn length() -> Component {
    struct Length;
    impl DynNode for Length {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put(0, io.input::<Set>(0).len() as u32);
        }
    }
    let mut c = component(true, num("out"));
    c.inputs = vec![set_port("in")];
    Component { new: crate::node_maker(|_| Box::new(Length)), ..c }
}

/// The order nodes are declared in changes no value of a grid read late by what does not read its
/// size: it is fitted to this run's, made before it, but where the size is made of the reader. So
/// too where of two such readers each makes the size of the grid the other reads.
#[test]
fn the_order_of_declaration_does_not_decide_what_a_late_grid_is_fitted_to() {
    let mut lib = grids();
    lib.components_mut().push(("length", crate::component_maker(length)));
    lib.components_mut().push(("grows", crate::component_maker(|| {
        struct Grows;
        impl DynNode for Grows {
            fn call(&mut self, _: usize, io: &mut Io) {
                io.put(0, (2 * io.input::<Set>(0).len() as u32 + 1) % 11);
            }
        }
        Component { new: crate::node_maker(|_| Box::new(Grows)), ..length() }
    })));
    // Per structure its nodes, and the edges: from, to, whether late.
    type Drawn = (&'static [(&'static str, &'static str)], &'static [(&'static str, &'static str, &'static str, bool)]);
    let stated: Drawn = (
        &[("size", "knobbed"), ("grid", "sevens"), ("seen", "length")],
        &[("size", "grid", "size", false), ("grid", "seen", "in", true)],
    );
    let of_reader: Drawn = (
        &[("grid", "sevens"), ("seen", "grows")],
        &[("seen", "grid", "size", false), ("grid", "seen", "in", true)],
    );
    let crossed: Drawn = (
        &[("a", "sevens"), ("b", "sevens"), ("seen", "grows"), ("other", "grows")],
        &[("other", "a", "size", false), ("a", "seen", "in", true), ("seen", "b", "size", false), ("b", "other", "in", true)],
    );
    let given = |(nodes, edges): Drawn, turned: usize, back: bool| -> Vec<u32> {
        let structure = built(|s| {
            let mut order = nodes.to_vec();
            order.rotate_left(turned);
            if back {
                order.reverse();
            }
            let made: HashMap<&str, _> = order.into_iter().map(|(id, c)| (id, s.node(c).named(id))).collect();
            for (from, to, port, late) in edges {
                let e = made[to].read(port, made[from].out("out"));
                if *late {
                    e.late();
                }
            }
            s.output(made["seen"].out("out")).named("o");
        });
        let mut p = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
        let mut run = |k: u32| {
            if nodes[0].0 == "size" {
                p.set_knob("size", "k", k.into()).unwrap();
            }
            p.next_values().unwrap()[0].words[0]
        };
        [2, 2, 4, 1, 1, 6, 3].map(&mut run).to_vec()
    };
    assert_eq!(given(stated, 0, false), [3, 3, 5, 2, 2, 7, 4]);
    for (name, drawn) in [("stated", stated), ("of its reader", of_reader), ("crossed", crossed)] {
        let first = given(drawn, 0, false);
        for turned in 0..drawn.0.len() {
            for back in [false, true] {
                assert_eq!(given(drawn, turned, back), first, "{name}, turned by {turned}, back: {back}");
            }
        }
    }
}

/// Open functions giving the sum of the set they read, those handed on by open functions
/// calling them, and what open functions give.
type Opened = std::sync::Arc<dyn Fn() -> u32 + Send + Sync>;
struct Opens;
impl DynNode for Opens {
    fn call(&mut self, _: usize, io: &mut Io) {
        let sum = io.input::<Set>(0).iter().sum::<u32>();
        io.put::<Opened>(0, std::sync::Arc::new(move || sum));
    }
}
struct Relays;
impl DynNode for Relays {
    fn call(&mut self, _: usize, io: &mut Io) {
        let called = io.input::<Opened>(0).clone();
        io.put::<Opened>(0, std::sync::Arc::new(move || called()));
    }
}
struct Asks;
impl DynNode for Asks {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, io.input::<Opened>(0)());
    }
}
fn opened(name: &'static str) -> Port {
    let none = || Box::new(std::sync::Arc::new(|| 0u32) as Opened) as Value;
    Port::of::<Opened>(name).empty(crate::Empty { native: none, code: &[], offers: &[] })
}

/// Late readers of one grid as wide as knob `k` of `size` plus one, drawn in `order`, each an
/// output: `m` measures it; any other gives its sum by open functions read late in turn, called
/// by ones that cross a gate, so of the grid two runs before.
fn late_readers(order: &[&str]) -> (Library, BuiltStructure) {
    let mut lib = grids();
    lib.components_mut().push(("opens", crate::component_maker(|| {
        let mut c = component(true, opened("out"));
        c.inputs = vec![set_port("in")];
        c.functions[0].domain = crate::Domain::Open;
        c.functions[0].writes = vec![Write::Output { port: 0, how: Out::Callable }];
        Component { new: crate::node_maker(|_| Box::new(Opens)), ..c }
    })));
    lib.components_mut().push(("relays", crate::component_maker(|| {
        let mut c = component(true, opened("out"));
        c.inputs = vec![opened("in")];
        c.functions[0].domain = crate::Domain::Open;
        c.functions[0].reads = vec![Read::Input { input: 0, how: Access::Calls }];
        c.functions[0].writes = vec![Write::Output { port: 0, how: Out::Callable }];
        Component { new: crate::node_maker(|_| Box::new(Relays)), ..c }
    })));
    lib.components_mut().push(("asks", crate::component_maker(|| {
        let mut c = component(true, num("out"));
        c.inputs = vec![opened("in")];
        c.functions[0].reads = vec![Read::Input { input: 0, how: Access::Calls }];
        Component { new: crate::node_maker(|_| Box::new(Asks)), ..c }
    })));
    let structure = built(|s| {
        let size = s.node("knobbed").named("size");
        let grid = s.node("sevens").named("grid");
        grid.read("size", size.out("out"));
        for &id in order {
            let shown = if id == "m" {
                let m = s.node("measured").named(id);
                m.read("size", size.out("out"));
                m.read("in", grid.out("out")).late();
                m
            } else {
                let opens = s.node("opens").named(id);
                let relays = s.node("relays").named(&format!("relays_{id}"));
                let asks = s.node("asks").named(&format!("asks_{id}"));
                opens.read("in", grid.out("out")).late();
                relays.read("in", opens.out("out")).late();
                asks.read("in", relays.out("out")).gate(Gate::default().knob("latency", 0));
                asks
            };
            s.output(shown.out("out")).named(id);
        }
    });
    (lib, structure)
}

/// Late readers of one output, one read late itself (its open functions, called by ones that
/// cross a gate, run over the value of two runs before), each hold after a takeover what they
/// held before it: every run gives what the program never observed gives, whichever reader is
/// drawn first, as the grid read changes its size from run to run (so one reader holds it
/// fitted, the other as it was written).
#[test]
fn late_readers_of_one_output_each_keep_its_value_as_an_edge_is_observed() {
    let sizes = [1.0, 4.0, 2.0, 2.0, 5.0, 3.0, 7.0, 6.0, 6.0, 6.0];
    for order in [["m", "a", "b"], ["a", "m", "b"], ["b", "a", "m"]] {
        let (lib, structure) = late_readers(&order);
        let runs = |observed: Option<usize>| -> Vec<Vec<(String, u32)>> {
            let mut p = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
            let run = |k: usize| {
                match observed {
                    Some(edge) if k == 3 => p.observe(edge, Some("seen")).unwrap(),
                    Some(edge) if k == 6 => p.observe(edge, None).unwrap(),
                    _ => {}
                }
                p.set_knob("size", "k", sizes[k]).unwrap();
                let given = p.next_values().unwrap().into_iter().filter(|o| o.name != "seen");
                given.map(|o| (o.name.clone(), o.words[0])).collect()
            };
            (0..sizes.len()).map(run).collect()
        };
        let plain = runs(None);
        let a = |k: usize| plain[k].iter().find(|o| o.0 == "a").unwrap().1;
        // The sum of the grid two runs before.
        assert_eq!([2, 3, 4, 5, 6, 7].map(a), [14, 35, 21, 21, 42, 28], "{order:?}");
        for (k, edge) in structure.edges.iter().enumerate().filter(|(_, e)| e.from.node == "grid") {
            assert_eq!(runs(Some(k)), plain, "{order:?}, {} -> {} observed", edge.from, edge.to);
        }
    }
}

/// A reader the running program had not holds, asked for again, what the reader it kept holds:
/// the grid two runs before from the first run on.
#[test]
fn a_late_reader_asked_for_again_takes_the_value_another_kept() {
    for order in [["a", "b"], ["b", "a"]] {
        let (lib, structure) = late_readers(&order);
        let mut p = Program::compile_with(&structure, &lib, narrowed_at_once()).unwrap();
        let mut given = |k: usize, asked: Option<&[&str]>| {
            p.want_outputs(asked).unwrap();
            p.set_knob("size", "k", k as f64).unwrap();
            let given = p.next_values().unwrap().into_iter();
            given.map(|o| (o.name.clone(), o.words[0])).collect::<HashMap<_, _>>()
        };
        for k in 0..6 {
            given(k, Some(&["a"]));
        }
        for k in 6..9 {
            let sum = 7 * (k as u32 - 1);
            let both = HashMap::from([("a".into(), sum), ("b".into(), sum)]);
            assert_eq!(given(k, None), both, "{order:?}, run {k}");
        }
        assert_eq!(p.asking().switches, 2);
    }
}

/// A write of a whole grid stated by a function over a grid, from an input there is not, or in
/// an API that is not native is refused.
#[test]
fn a_whole_grid_is_written_by_a_once_a_run_function_in_a_native_api() {
    let lib = lib();
    let refused = |change: &dyn Fn(&mut FnDecl)| {
        let mut c = sevens(Out::Whole(WIDE));
        change(&mut c.functions[0]);
        check_declaration(&c, &lib).err().unwrap_or_default()
    };
    assert_eq!(refused(&|_| {}), "");
    let over = refused(&|f| f.domain = crate::Domain::Grid(WIDE));
    assert!(over.starts_with("mismatch of facts: `f` writes the whole grid of `out` by one call, and is over Grid"), "{over}");
    let text = refused(&|f| f.apis.push("text"));
    assert!(text.ends_with("lists `text`, which is not native"), "{text}");
    let far = refused(&|f| f.writes = vec![Write::Output { port: 0, how: Out::Whole(crate::Extent { input: 1, shape: &ROW }) }]);
    assert_eq!(far, "`f` states a grid's extent from input 1, which does not exist");
}

/// Two functions of one node writing its state, the second over what the first left: each run gives
/// what every function run gives, though nothing they read changed.
#[test]
fn a_state_writer_runs_again_once_another_function_wrote_its_state() {
    struct Sets(u32);
    impl DynNode for Sets {
        fn call(&mut self, f: usize, io: &mut Io) {
            match f {
                0 => self.0 = *io.input::<u32>(0),
                1 => self.0 += *io.input::<u32>(1),
                _ => io.put(0, self.0),
            }
        }
    }
    let of = |name, reads: Vec<Read>, writes: Vec<Write>| FnDecl { reads, writes, apis: vec!["native"], ..FnDecl::new(name, crate::Domain::Once) };
    let read = |input| Read::Input { input, how: Access::AtAny };
    let sets = Component {
        inputs: vec![Port::of::<u32>("x"), Port::of::<u32>("y")],
        outputs: vec![num("out")],
        functions: vec![
            of("reset", vec![read(0)], vec![Write::State]),
            of("add", vec![read(1), Read::State], vec![Write::State]),
            of("show", vec![Read::State], vec![Write::Output { port: 0, how: Out::One }]),
        ],
        ..Component::new("", crate::node_maker(|_| Box::new(Sets(0))))
    };
    let mut lib = knobbed();
    lib.components_mut().push(("sets", crate::component_maker(move || sets.clone())));
    let structure = built(|s| {
        let n = s.node("sets").named("n");
        n.read("x", s.node("knobbed").named("a").knob("k", 3.0).out("out"));
        n.read("y", s.node("knobbed").named("b").knob("k", 4.0).out("out"));
        s.output(n.out("out")).named("o");
    });
    for g in [running_all(&structure), structure] {
        let mut p = Program::compile(&g, &lib).unwrap();
        let given: Vec<u32> = (0..3).map(|_| p.next_values().unwrap()[0].words[0]).collect();
        assert_eq!(given, [4 + 5; 3]);
    }
}

/// A program replaced while its fused form is being built is let go at once: who observes an edge
/// waits for no build of the program before.
#[test]
fn who_drops_a_program_does_not_wait_for_its_build() {
    static HELD: (std::sync::Mutex<bool>, std::sync::Condvar) = (std::sync::Mutex::new(true), std::sync::Condvar::new());
    struct Slow;
    impl Backend for Slow {
        fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
            node.call(f, io);
        }
        fn build(&self, _: &Plan, _: usize, _: usize) -> Result<(crate::Built, Vec<crate::Bind>), Invalid> {
            drop(HELD.1.wait_while(HELD.0.lock().unwrap(), |held| *held).unwrap());
            Err(Invalid::new("planted", "builds nothing"))
        }
    }
    struct Copies;
    impl DynNode for Copies {
        fn call(&mut self, _: usize, io: &mut Io) {
            let all = io.input::<Set>(1).clone();
            io.put(0, all);
        }
    }
    let mut lib = knobbed();
    let api = &mut lib.apis_mut()[0].1;
    (api.facts.fuses, api.open) = (true, crate::opener(|_| Ok(Box::new(Slow))));
    let over = |c: Component, reads: Vec<Read>| {
        let f = FnDecl { domain: crate::Domain::Grid(WIDE), reads, ..c.functions[0].clone() };
        Component { functions: vec![f], ..c }
    };
    let writes = over(sevens(Out::One), vec![]);
    let copies = Component { inputs: vec![num("size"), set_port("in")], new: crate::node_maker(|_| Box::new(Copies)), ..writes.clone() };
    let copies = over(copies, vec![Read::Input { input: 1, how: Access::AtOwn }]);
    lib.components_mut().push(("writes", crate::component_maker(move || writes.clone())));
    lib.components_mut().push(("copies", crate::component_maker(move || copies.clone())));
    let structure = built(|s| {
        let size = s.node("knobbed").named("size").knob("k", 4.0);
        let [w, c] = ["writes", "copies"].map(|n| s.node(n).named(n));
        w.read("size", size.out("out"));
        c.read("size", size.out("out"));
        c.read("in", w.out("out"));
        s.output(c.out("out")).named("o");
    });
    let mut p = Program::compile(&structure, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let building = p.building();
    let (tell, told) = std::sync::mpsc::channel();
    let observes = std::thread::spawn(move || {
        let observed = p.observe(0, Some("seen"));
        let _ = tell.send(observed);
        p.next_values().map(|o| o.len()).map_err(|e| e.to_string())
    });
    let observed = told.recv_timeout(std::time::Duration::from_secs(20));
    *HELD.0.lock().unwrap() = false;
    HELD.1.notify_all();
    assert_eq!(observes.join().unwrap(), Ok(2));
    assert_eq!(building, ["copies.f"]);
    assert_eq!(observed, Ok(Ok(())), "it waited for the build");
}

/// A knob the system itself gives a node is no component's to declare: its value would never
/// reach the component's code.
#[test]
fn a_component_declaring_a_knob_of_the_system_s_is_refused() {
    let mut c = sevens(Out::Whole(WIDE));
    c.knobs = vec![crate::KnobDecl { name: "limit", ..crate::KnobDecl::NONE }];
    assert_eq!(check_declaration(&c, &lib()), Ok(()));
    c.knobs[0].name = crate::model::NODE_KNOBS[0].name;
    assert!(check_declaration(&c, &lib()).unwrap_err().contains("which the system itself gives a node"));
}

/// What the caller asked for stays asked for as an edge is observed and as it is observed no
/// longer: the outputs named are the ones given, each in the format asked for.
#[test]
fn an_edge_observed_the_outputs_asked_for_stay_asked_for() {
    let structure = built(|s| {
        let d = s.node("double").named("d");
        d.read("in", s.node("knobbed").named("a").out("out"));
        let b = s.node("knobbed").named("b");
        s.output(s.group("two counts").member("a", d.out("out")).member("b", b.out("out"))).named("o");
    });
    let mut p = Program::compile_with(&structure, &knobbed(), narrowed_at_once()).unwrap();
    let edge = structure.edges.iter().position(|e| e.from.node == "a").expect("the edge from `a`");
    let given = |p: &mut Program| p.next_values().unwrap().into_iter().map(|o| o.name).collect::<Vec<_>>();
    p.want_outputs(Some(&["o.b"])).unwrap();
    p.give_as(&[("o.b", Format::Here)]).unwrap();
    assert_eq!(given(&mut p), ["o.b"]);
    for name in [Some("seen"), None] {
        p.observe(edge, name).unwrap();
        assert_eq!((p.format("o.b"), p.format("o.a")), (Format::Here, Format::Words), "observed as {name:?}");
        assert_eq!(given(&mut p), ["o.b"], "observed as {name:?}");
    }
    // An observation is given where it is asked for, as every output is.
    p.observe(edge, Some("seen")).unwrap();
    p.want_outputs(Some(&["o.b", "seen"])).unwrap();
    assert_eq!(given(&mut p), ["o.b", "seen"]);
    p.observe(edge, None).unwrap();
    assert_eq!(given(&mut p), ["o.b"], "a name no output has any more is asked for no more");
}

struct TwoCounts;

/// Two numbers arriving together, `a` and `b`.
fn two_counts() -> Port {
    const PARTS: &[crate::TypePart] = &[
        crate::TypePart { name: "a", doc: "a number", needs: &[] },
        crate::TypePart { name: "b", doc: "a number", needs: &[] },
    ];
    let variant = |held: u32| match held {
        1 | 2 => num(""),
        _ => Port::of::<TwoCounts>("").category(crate::Category::new("two counts", "two numbers")),
    };
    let parts = crate::Parts { parts: PARTS, variant: crate::variant(variant), stated: &[], members: true, input_knobs: &[] };
    Port { name: "in", ..variant(0) }.parts(parts)
}

fn two_numbers() -> Port {
    const PARTS: &[crate::TypePart] = &[
        crate::TypePart { name: "a", doc: "a number", needs: &[] },
        crate::TypePart { name: "b", doc: "a number", needs: &[] },
    ];
    let variant = |held: u32| match held {
        1 | 2 => set_port(""),
        _ => Port::of::<TwoNumbers>("").category(crate::Category::new("two numbers", "two sets of numbers")),
    };
    let parts = crate::Parts { parts: PARTS, variant: crate::variant(variant), stated: &[], members: true, input_knobs: &[] };
    Port { name: "in", ..variant(0) }.parts(parts)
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
                pure: false,
                ..FnDecl::new("build", crate::Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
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
    let text = |s: &Structure| {
        let k = s.unit(&["dev"]).named("k");
        s.node("only_open").named("a").within(k);
    };
    let r = Program::compile(&built(text), &lib);
    let r: Vec<String> = r.err().expect("refused").iter().map(ToString::to_string).collect();
    assert!(r.contains(&"a.build: runs on `dev` and has no `text` code".to_string()), "{r:?}");
    // Built in `text` but its open function not: the node may be put there, its callers not.
    assert!(lib.has_code(&half, "text") && !lib.open_in(&half, "text"));
    assert_eq!(apis(&half), ["native"]);
}

/// A component is checked once per API its code is in, on the first slot the API reaches: a run
/// with more devices of a kind multiplies no check.
#[test]
fn a_check_places_a_component_once_per_api_whatever_slots_it_reaches() {
    let mut lib = lib();
    lib.apis_mut()[1].1.reaches = || ["dev", "dev2"].map(|device| Reach { device, host: false }).into();
    let c = built_and_queried(&["native", "text"], &["native", "text"]);
    let shown: Vec<String> = crate::check::placements(&lib, &c).into_iter().map(|p| p.shown).collect();
    assert_eq!(shown, ["native on host", "text on dev"]);
}

#[path = "members_tests.rs"]
mod members;
