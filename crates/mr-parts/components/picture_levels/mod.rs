//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::the_world::generators::texture_levels`], which says what it is).

pub fn component() -> mr_core::Component {
    crate::edges::the_world::generators::texture_levels::reference()
}
