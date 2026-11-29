One directory per edge type, named by the type (lower snake case), holding a `mod.rs`. Only
the type itself and the components using it name it.

`mod.rs` defines the carried value (an `Arc` of a trait object for a type of open functions; a
stored form for a grid or a set of items) and `pub fn observers() -> Vec<mr_core::Observer>`,
the ways its values can be shown as an image (often none).
