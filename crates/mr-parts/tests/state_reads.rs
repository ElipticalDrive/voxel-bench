//! A function states what it reads, its own state included: one that writes its state without
//! declaring the read sets it from its declared reads alone, and the checker runs it twice on
//! equal reads from different starting states to show one that does not.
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

#[test]
fn a_function_reading_its_state_without_declaring_it_is_caught() {
    let why = known::undeclared_state_reads(&counter(false, true)).expect_err("caught");
    assert!(why.contains("`tick`") && why.contains("Read::State"), "{why}");
}

#[test]
fn a_function_declaring_the_read_or_not_reading_it_passes() {
    assert_eq!(known::undeclared_state_reads(&counter(true, true)), Ok(()));
    assert_eq!(known::undeclared_state_reads(&counter(false, false)), Ok(()));
}

#[test]
fn every_component_of_the_library_declares_the_state_it_reads() {
    let lib = mr_parts::library();
    assert!(lib.components.len() > 10);
    assert_eq!(check::undeclared_state_reads(&lib), vec![]);
}
