//! A fixture API: added to a copy of the tree by the binding test, to show that adding an API
//! touches only its own directory.
use mr_core::{ApiDecl, ApiFacts, Backend, Cache, DynNode, Io, Reach};

struct Probe;

impl Backend for Probe {
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        node.call(f, io);
    }
}

pub fn api() -> ApiDecl {
    ApiDecl {
        facts: ApiFacts { native: true, shader: false, allocates: true, fuses: false, ties: &[], repeats: &[], band: u32::MAX },
        reaches: || vec![Reach { device: "probe_device", host: false }],
        open: mr_core::opener(|_| Ok(Box::new(Probe))),
        cache: Cache::None("it builds nothing"),
        forms: &[],
        combines: &[],
    }
}
