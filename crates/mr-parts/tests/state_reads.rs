//! A function states what it reads, its own state included: one that writes its state without
//! declaring the read sets it from its declared reads alone, and the checker runs it twice on
//! equal reads from different starting states to show one that does not: on its known
//! answers' inputs, else on values the library's generators give; comparing its stored
//! outputs, its state words and the outputs of the frames after. What it cannot compare it
//! names as not covered.
use mr_core::known::StateReads;
use mr_core::{Component, Domain, DynNode, FnDecl, Io, Out, Port, Read, Stored, Write, check, known};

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
        words: 1,
        types: &[],
        shared: None,
        upload: |v| v.downcast_ref::<Vec<u32>>().expect("numbers").clone(),
        download: |w, _| Box::new(w.to_vec()),
        measure: None,
        fields: &[],
    })
}

fn counter(declares: bool, reads_it: bool) -> Component {
    let reads = if declares { vec![Read::State] } else { vec![] };
    let native = mr_parts::library().apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    let new_reading: fn(&mr_core::Knobs) -> Box<dyn DynNode> = |_| Box::new(Counter { ran: 0, reads_it: true });
    let new_setting: fn(&mr_core::Knobs) -> Box<dyn DynNode> = |_| Box::new(Counter { ran: 0, reads_it: false });
    Component {
        doc: "A planted node counting its runs.",
        inputs: vec![],
        outputs: vec![numbers()],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "tick",
            domain: Domain::Once,
            reads,
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: native,
        }],
        new: mr_core::node_maker(if reads_it { new_reading } else { new_setting }),
        code: vec![],
        meta: &[],
        known: mr_core::known_maker(known::none),
        cases: Default::default(),
    }
}

/// [`known::undeclared_state_reads`] on the reads of `c`'s known answers.
fn on_known(c: &Component) -> Result<StateReads, String> {
    known::undeclared_state_reads(c, &known::known_reads(c))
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

/// Planted: a component with inputs and no known answers is run on what a generator of the
/// library gives and caught; one whose input no generator gives is named not covered.
#[test]
fn a_component_without_known_answers_is_run_on_generated_inputs() {
    let lib = mr_parts::library();
    let made = lib.made();
    let generator = made.parts.iter().find(|p| p.meaning == Some(mr_core::Meaning::Generator)).expect("a generator");
    let c = with_input(&generator.component);
    assert_eq!(on_known(&c), Ok(StateReads::NotCovered("`tick` write its state without declaring the read, and no reads are given to run it on".into())));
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

/// Components of the library the check cannot cover yet, each with its reason.
const LEFT_OUT: &[(&str, &str)] = &[];

#[test]
fn every_component_of_the_library_declares_the_state_it_reads() {
    let lib = mr_parts::library();
    assert!(lib.components.len() > 10);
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
