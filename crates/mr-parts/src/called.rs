//! The dynamic form of a node of one function, stated by naming that function's element code:
//! [`called`], for a function whose loop is one several components share (a map over a field,
//! a window's, a history's: `field::map::run` and its like).

/// The dynamic form of `$node`, whose one function runs by `$run` (a loop taking the node, its
/// call and the element function) over `$f`, an element function as code built together takes it.
macro_rules! called {
    ($node:ty, $run:path, $f:expr) => {
        impl ::mr_core::DynNode for $node {
            fn call(&mut self, _: usize, io: &mut ::mr_core::Io) {
                $run(self, io, $f);
            }
        }
    };
}
pub(crate) use called;
