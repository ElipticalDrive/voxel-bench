//! The shares the types holding one value per cell of a grid choose, stated once.
use std::marker::PhantomData;

use mr_core::{Across, Cells, Split};

/// The name of the split into [`bands`].
pub(crate) const BANDS: &str = "bands";

/// Whole rows, as equal as whole rows are, so that the cells beside a cell lie mostly in its own
/// share. The choice of the types naming it: their pieces join whatever cells they hold.
pub(crate) fn bands([w, h]: [u32; 2], members: usize) -> Vec<Cells> {
    let rows = Cells::even([1, h], members).into_iter();
    rows.map(|share| Cells::new(share.runs().iter().map(|r| r.start * w..r.end * w))).collect()
}

/// The split `S` of a type holding one value per cell of a grid, its rows dealt out in turn: of n
/// members, member k holds every n-th row from row k on, so work lying in one part of the grid is
/// spread over all of them. A piece and the join are `S`'s own.
pub(crate) struct Interleaved<S>(PhantomData<S>);

impl<S: Split> Split for Interleaved<S> {
    const NAME: &'static str = "interleaved";
    type Value = S::Value;
    type Piece = S::Piece;
    const REACH: Across = S::REACH;
    fn count(v: &S::Value) -> usize {
        S::count(v)
    }
    fn shares([w, h]: [u32; 2], members: usize) -> Vec<Cells> {
        let rows = |k: usize| (k as u32..h).step_by(members).map(|y| y * w..(y + 1) * w);
        (0..members).map(|k| Cells::new(rows(k))).collect()
    }
    fn piece(v: &S::Value, cells: &Cells) -> S::Piece {
        S::piece(v, cells)
    }
    fn join(pieces: Vec<(Cells, S::Piece)>, reuse: Option<S::Value>) -> S::Value {
        S::join(pieces, reuse)
    }
}
