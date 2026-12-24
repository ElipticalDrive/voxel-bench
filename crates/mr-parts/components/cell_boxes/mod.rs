//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::blocks::generators::cell_blocks`], which says what it is).

pub fn component() -> mr_core::Component {
    crate::edges::blocks::generators::cell_blocks::reference()
}
