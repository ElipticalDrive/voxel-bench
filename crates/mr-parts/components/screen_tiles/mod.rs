//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::tiles::generators::frame_tiles`], which says what it is).

pub fn component() -> mr_core::Component {
    crate::edges::tiles::generators::frame_tiles::reference()
}
