//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::light_share::generators::sampled_shares`], which says what it is).

pub type Is<'s> = crate::nodes::light_shares::LightShares<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::light_share::generators::sampled_shares::reference()
}
