//! The dynamic form of a node of one function, stated by naming that function's element code:
//! [`called`], for a function whose loop is one several components share (a map over a field,
//! a window's, a history's: `field::map::run` and its like); and that of a node of two, its
//! contract and its truth (`field::map::run_with_truth`).

/// The dynamic form of `$node`, whose one function runs by `$run` (a loop taking the node, its
/// call and the element function) over `$f`, an element function as code built together takes it;
/// with `$truth`, of a node of two functions, `$run` also taking which one is called.
macro_rules! called {
    ($node:ty, $run:path, $f:expr) => {
        impl ::mr_core::DynNode for $node {
            fn call(&mut self, _: usize, io: &mut ::mr_core::Io) {
                $run(self, io, $f);
            }
        }
    };
    ($node:ty, $run:path, $f:expr, $truth:expr) => {
        impl ::mr_core::DynNode for $node {
            fn call(&mut self, function: usize, io: &mut ::mr_core::Io) {
                $run(self, function, io, $f, $truth);
            }
        }
    };
}
pub(crate) use called;
