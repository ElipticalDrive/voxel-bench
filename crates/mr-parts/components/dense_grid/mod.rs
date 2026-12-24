//! The technique whose declaration and code stand in the type's own directory, as its
//! generator shares them ([`crate::edges::voxel_volume::generators::dense_volume`], which says what it is).

pub fn component() -> mr_core::Component {
    crate::edges::voxel_volume::generators::dense_volume::technique()
}
