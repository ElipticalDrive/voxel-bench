//! The shares the types holding one value per cell of a grid choose, stated once.
use mr_core::Cells;

/// Whole rows, as equal as whole rows are, so that the cells beside a cell lie mostly in its own
/// share. The choice of the types naming it: their pieces join whatever cells they hold.
pub(crate) fn bands([w, h]: [u32; 2], members: usize) -> Vec<Cells> {
    let rows = Cells::even([1, h], members).into_iter();
    rows.map(|share| Cells::new(share.runs().iter().map(|r| r.start * w..r.end * w))).collect()
}
