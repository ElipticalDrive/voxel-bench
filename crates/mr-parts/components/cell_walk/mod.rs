//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::ray_query::generators::cells_query`], which says what it is).

pub type Is<'s> = crate::nodes::changes_query::ChangesQuery<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::ray_query::generators::cells_query::reference()
}
