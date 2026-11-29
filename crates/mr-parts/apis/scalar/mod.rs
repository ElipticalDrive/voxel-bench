//! Scalar Rust on the host's processor: the component's own Rust object is its code, values
//! are Rust values, open functions are trait objects called at run time.
use mr_core::{ApiDecl, ApiFacts, Backend, DynNode, Io, Reach};

struct Scalar;

impl Backend for Scalar {
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        node.call(f, io);
    }
}

pub fn api() -> ApiDecl {
    ApiDecl {
        facts: ApiFacts {
            native: true,
            allocates: true,
            // Its code is each node's own Rust object, called whole: nothing compiles two together.
            fuses: false,
        },
        reaches: || {
            vec![Reach {
                device: "cpu",
                host: true,
            }]
        },
        open: |_| Ok(Box::new(Scalar)),
    }
}
