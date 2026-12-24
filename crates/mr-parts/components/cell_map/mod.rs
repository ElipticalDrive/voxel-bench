//! The reference whose declaration and code stand in the type's own directory, as its generator
//! shares them ([`crate::edges::voxel_volume::generators::cells_volume`], which says what it is).

pub type Is<'s> = crate::nodes::changes_volume::ChangesVolume<'s>;

pub fn component() -> mr_core::Component {
    crate::edges::voxel_volume::generators::cells_volume::reference()
}
