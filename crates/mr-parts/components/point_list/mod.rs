//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::points::generators::cell_points`], which says what it is).

pub type Is<'s> = crate::nodes::changes_points::ChangesPoints<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::points::generators::cell_points::reference()
}
