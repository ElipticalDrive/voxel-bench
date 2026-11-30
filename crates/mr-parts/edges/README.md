One directory per edge type, named by the type (lower snake case), holding a `mod.rs`. Only
the type itself and the components using it name it.

`mod.rs` defines the carried value (an `Arc` of a trait object for a type of open functions; a
stored form for a grid or a set of items) and `pub fn observers() -> Vec<mr_core::Observer>`,
the ways its values can be shown as an image (often none).

A stored form may state the type's own measure of difference between two elements
(`Stored::measure`, for an element type `Element::MEASURE`): the kinds it tells apart (a wrong
cell, rounding steps of a float) by which checks score techniques against references. Without
one, elements are compared for equality only.
