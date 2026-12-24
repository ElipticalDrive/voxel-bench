//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::tiles::generators::asked_tiles`], which says what it is).

pub type Is<'s> = crate::nodes::hits_tiles::HitsTiles<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::tiles::generators::asked_tiles::reference()
}
