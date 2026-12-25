//! A function states what it reads, its own state included: one of a node with state that
//! declares no read of it (one writing the state, or a pure one, which is not run again while its
//! declared reads are unchanged) gives what its declared reads alone give, and the checker runs
//! it on equal reads from different starting states to show one that does not: on its known
//! answers' inputs, else on values the library's generators give; comparing its stored
//! outputs, its open ones through a probe of their type, its state words and the outputs of the
//! frames after. What it cannot compare it names as not covered. An open function reading the
//! state its node builds unsaid leaves that state not kept up, as nothing says it reads it, so the
//! world is never shown: a planted one does, and is refused naming its component and function.
use mr_core::known::StateReads;
use mr_core::{Component, Domain, DynNode, FnDecl, BuiltStructure, Io, Library, Out, Port, Read, Stored, Write, check, known};
use mr_parts::image::Image;
use mr_parts::planted::changing;

/// Gives how many times it ran (its state), or the same every run.
struct Counter {
    ran: u32,
    reads_it: bool,
}

impl DynNode for Counter {
    fn call(&mut self, _: usize, io: &mut Io) {
        let before = self.ran;
        self.ran += 1;
        io.put(0, vec![if self.reads_it { before } else { 7 }]);
    }
}

fn numbers() -> Port {
    Port::of::<Vec<u32>>("out").stored(Stored {
        ..Stored::new(
            1,
            |v| v.downcast_ref::<Vec<u32>>().expect("numbers").clone(),
            |w, _, _| Box::new(w.to_vec()),
        )
    })
}

fn counter(declares: bool, reads_it: bool) -> Component {
    let reads = if declares { vec![Read::State] } else { vec![] };
    let native = mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    let new_reading: fn(&mr_core::Knobs) -> Box<dyn DynNode> = |_| Box::new(Counter { ran: 0, reads_it: true });
    let new_setting: fn(&mr_core::Knobs) -> Box<dyn DynNode> = |_| Box::new(Counter { ran: 0, reads_it: false });
    Component {
        outputs: vec![numbers()],
        functions: vec![FnDecl {
            reads,
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            apis: native,
            ..FnDecl::new("tick", Domain::Once)
        }],
        ..Component::new(
            "A planted node counting its runs.",
            mr_core::node_maker(if reads_it { new_reading } else { new_setting }),
        )
    }
}

/// [`known::undeclared_state_reads`] on the reads of `c`'s known answers.
fn on_known(c: &Component) -> Result<StateReads, String> {
    known::undeclared_state_reads(&mr_parts::library(), c, &known::known_reads(c), &|_, _| None)
}

#[test]
fn a_function_reading_its_state_without_declaring_it_is_caught() {
    let why = on_known(&counter(false, true)).expect_err("caught");
    assert!(why.contains("`tick`") && why.contains("Read::State"), "{why}");
}

#[test]
fn a_function_declaring_the_read_or_not_reading_it_passes() {
    assert_eq!(on_known(&counter(true, true)), Ok(StateReads::Declared));
    assert!(matches!(on_known(&counter(false, false)), Ok(StateReads::Compared { runs: 1 })));
}

/// The counter taking an input of the type of `generator`'s first output (which it does not
/// read), with no known answers.
fn with_input(generator: &Component) -> Component {
    let mut c = counter(false, true);
    let mut input = generator.outputs[0].clone();
    input.name = "given";
    c.inputs = vec![input];
    c
}

/// Planted: a component with inputs and no known answers is run on what the generator its type
/// lists gives and caught; one whose input no generator gives is named not covered.
#[test]
fn a_component_without_known_answers_is_run_on_generated_inputs() {
    let lib = changing::library();
    let c = with_input(&changing::source());
    assert_eq!(on_known(&c), Ok(StateReads::NotCovered("`tick` declare no read of its state, and no reads are given to run them on".into())));
    let why = check::state_reads(&lib, &c).expect_err("caught on generated inputs");
    assert!(why.contains("`tick`"), "{why}");
    let mut alone = counter(false, true);
    alone.inputs = vec![numbers()];
    let not = check::state_reads(&lib, &alone);
    assert!(matches!(&not, Ok(StateReads::NotCovered(why)) if why.contains("no generator")), "{not:?}");
}

/// Counts its runs in `tick` (no output, state native), which `show` gives (declaring the read).
struct Hidden {
    ran: u32,
}

impl DynNode for Hidden {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.ran += 1;
        } else {
            io.put(0, vec![self.ran]);
        }
    }
}

/// Planted: a function reading its native state without declaring it, its state shown only by
/// another function a frame later, is caught; one giving nothing that can be compared is named
/// not covered.
#[test]
fn native_state_is_compared_through_the_frames_after() {
    let mut c = counter(false, true);
    let tick = FnDecl { writes: vec![Write::State], ..c.functions[0].clone() };
    let show = FnDecl { name: "show", reads: vec![Read::State], writes: vec![Write::Output { port: 0, how: Out::One }], ..c.functions[0].clone() };
    c.functions = vec![tick, show];
    c.new = mr_core::node_maker(|_| Box::new(Hidden { ran: 0 }));
    let why = on_known(&c).expect_err("caught");
    assert!(why.contains("`tick`") && why.contains("frame(s) later"), "{why}");
    let mut open = counter(false, true);
    open.outputs[0].stored = None;
    let not = on_known(&open);
    assert!(matches!(&not, Ok(StateReads::NotCovered(why)) if why.contains("nothing it gives can be compared")), "{not:?}");
}

/// Counts its runs in `tick`; `asked` has code for the device alone, and called on the host panics.
struct Elsewhere(u32);

impl DynNode for Elsewhere {
    fn call(&mut self, f: usize, io: &mut Io) {
        assert_eq!(f, 0, "code for the device alone");
        self.0 += 1;
        io.put(0, vec![7u32]);
    }
}

/// Planted: a function with code for no native API is never called, so a node whose call of it
/// panics is compared by its others, in the run and in the frames after; one whose every
/// function in question is such is named not covered.
#[test]
fn a_function_without_native_code_is_passed_over() {
    let lib = mr_parts::library();
    let device = lib.apis().iter().find(|(_, a)| !a.facts.native).expect("an API of text").0;
    let mut c = counter(false, false);
    c.outputs.push(Port { name: "asked", ..numbers() });
    c.functions.push(FnDecl {
        reads: vec![Read::State],
        writes: vec![Write::Output { port: 1, how: Out::One }],
        apis: vec![device],
        ..FnDecl::new("asked", Domain::Once)
    });
    c.new = mr_core::node_maker(|_| Box::new(Elsewhere(0)));
    assert_eq!(check::state_reads(&lib, &c), Ok(StateReads::Compared { runs: 1 }));
    c.functions[1].reads.clear();
    assert_eq!(check::state_reads(&lib, &c), Ok(StateReads::Compared { runs: 1 }), "one in question passed over");
    c.functions[0].apis = vec![device];
    let not = check::state_reads(&lib, &c);
    assert!(matches!(&not, Ok(StateReads::NotCovered(why)) if why.contains("no native API")), "{not:?}");
}

/// A node of `g` fed by its world whose component has a pure open function declaring the read
/// of the state another of its functions writes: the component's name and the function.
fn open_reader(lib: &Library, g: &BuiltStructure) -> (&'static str, usize) {
    let fed = |n: &str| g.edges.iter().any(|e| e.from.node == mr_testing::world(g) && e.to.node == n);
    g.nodes
        .iter()
        .filter(|n| fed(&n.id))
        .find_map(|n| {
            let (name, make) = lib.components().iter().find(|(c, _)| *c == n.component)?;
            let c = make();
            let writes = c.functions.iter().any(|f| f.writes_state());
            let f = c.functions.iter().position(|f| f.domain == Domain::Open && f.pure && f.reads.contains(&Read::State))?;
            writes.then_some((*name, f))
        })
        .expect("a node reading its state in an open function")
}

/// `lib` with function `f` of component `name` declaring no read of its state.
fn unsaid(lib: &Library, name: &'static str, f: usize) -> Library {
    let mut lib = lib.clone();
    for (_, make) in lib.components_mut().iter_mut().filter(|(n, _)| *n == name) {
        let original = make.clone();
        *make = mr_core::component_maker(move || {
            let mut c = original();
            c.functions[f].reads.retain(|r| *r != Read::State);
            c
        });
    }
    lib
}

const FRAMES: usize = 4;

/// `FRAMES` frames of the image of `g` compiled with `lib`, the world edited every frame, the
/// camera still.
fn edited(lib: &Library, g: &BuiltStructure) -> Vec<Image> {
    let mut p = mr_testing::fed(mr_core::Program::compile(g, lib).unwrap_or_else(|e| panic!("{e:?}")));
    p.feeder.set(mr_testing::world(g), "edits", 24.0).unwrap();
    (0..FRAMES).map(|_| mr_testing::frame(&mut p, [80, 50]).unwrap().into_iter().find(|(n, _)| n == "image").unwrap().1).collect()
}

/// Planted: an open function reading what its node built, declaring no read of the state:
/// a state nothing says it reads is not kept up, so neither the world nor its edits are ever
/// shown; the check of state reads refuses it, naming the component and the function.
#[test]
fn an_open_function_reading_its_state_unsaid_shows_no_world_and_is_refused() {
    let lib = mr_parts::library();
    let g = mr_testing::structure("spine walk=brute_walk");
    let (name, f) = open_reader(&lib, &g);
    let planted = unsaid(&lib, name, f);
    let (good, bad) = (edited(&lib, &g), edited(&planted, &g));
    // As the edits test: the second frame on, the edits change the image.
    assert!(good[1].matching(&good[FRAMES - 1]) < 0.99, "the edits left the image as it was");
    for (i, (b, g)) in bad.iter().zip(&good).enumerate() {
        assert_eq!(b.matching(&bad[0]), 1.0, "frame {i}: the planted {name} shows what it did first");
        assert!(b.matching(g) < 0.9, "frame {i}: the planted {name} shows the world");
    }
    let function = lib.component(name).unwrap().functions[f].name;
    let declared = check::state_reads(&lib, &lib.component(name).unwrap());
    assert!(declared.is_ok(), "{name} as it is: {declared:?}");
    let all = check::undeclared_state_reads(&planted);
    let (_, why) = all.iter().find(|(n, _)| *n == name).expect("checked");
    let why = why.clone().expect_err("caught");
    assert!(why.contains(&format!("`{function}`")) && why.contains("Read::State"), "{name}: {why}");
}

/// Components of the library the check cannot cover yet, each with its reason.
const LEFT_OUT: &[(&str, &str)] = &[];

#[test]
fn every_component_of_the_library_declares_the_state_it_reads() {
    let lib = mr_parts::library();
    assert!(lib.components().len() > 10);
    let all = check::undeclared_state_reads(&lib);
    for (name, r) in &all {
        println!("{name}: {r:?}");
    }
    let found: Vec<_> = all.iter().filter(|(_, r)| r.is_err()).collect();
    assert!(found.is_empty(), "{found:#?}");
    let not: Vec<_> = all.iter().filter(|(n, r)| matches!(r, Ok(StateReads::NotCovered(_))) && !LEFT_OUT.iter().any(|(l, _)| l == n)).collect();
    assert!(not.is_empty(), "not covered by the check of state reads: {not:#?}");
    let stale: Vec<_> = LEFT_OUT.iter().filter(|(l, _)| !all.iter().any(|(n, r)| n == l && matches!(r, Ok(StateReads::NotCovered(_))))).collect();
    assert!(stale.is_empty(), "left out, but covered now: {stale:?}");
}
