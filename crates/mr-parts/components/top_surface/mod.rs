//! The technique whose declaration and code stand in the type's own directory, as its
//! generator shares them ([`crate::edges::heightfield::generators::top_heights`], which says what it is).

pub fn component() -> mr_core::Component {
    crate::edges::heightfield::generators::top_heights::technique()
}
