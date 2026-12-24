//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::quads::generators::cell_quads`], which says what it is).

pub type Is<'s> = crate::nodes::changes_quads::ChangesQuads<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::quads::generators::cell_quads::reference()
}
