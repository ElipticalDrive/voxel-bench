//! The technique whose declaration and code stand in the type's own directory, as its
//! generator shares them ([`crate::edges::heightfield::generators::top_heights`], which says what it is).

pub type Is<'s> = crate::nodes::changes_surface::ChangesSurface<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::heightfield::generators::top_heights::technique()
}
