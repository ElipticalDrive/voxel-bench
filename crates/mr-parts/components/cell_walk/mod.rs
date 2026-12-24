//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::ray_query::generators::cells_query`], which says what it is).

pub fn component() -> mr_core::Component {
    crate::edges::ray_query::generators::cells_query::reference()
}
