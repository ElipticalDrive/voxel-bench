//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::ray_query::generators::pixel_hits`], which says what it is).

pub type Is<'s> = crate::nodes::query_hits::QueryHits<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::ray_query::generators::pixel_hits::reference()
}
