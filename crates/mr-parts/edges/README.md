One directory per edge type, named by the type (lower snake case), holding a `mod.rs`. Only
the type itself and the components using it name it.

`mod.rs` defines the carried value (an `Arc` of a trait object for a type of open functions; a
stored form for a grid or a set of items) and `pub fn observers() -> Vec<crate::Observer>`,
the ways its values can be shown as an image (often none); one may also state an element's colour in
the language of an API that makes pictures on a window's device (`Observer::code`), which shows the
same without reading the values back.

A stored form may state the type's own measure of difference between two elements
(`Stored::measure`, for an element type `Element::MEASURE`): the kinds it tells apart (a wrong
cell, rounding steps of a float) by which checks score techniques against references. Without
one, elements are compared for equality only.

A stored form may name fields (`Stored::fields`): the numbers a one-element value is given by in
text, as an input node's value in a program (`s.input("TYPE").field("x", 1)`) or on the command line. An
edge type may also offer `pub fn viewpoints() -> Vec<crate::Viewpoint>`: how a fly window steers
its values as an eye and a point looked at.

An edge type may state regions of its values (`mr_core::Region`: a name and a test of a value,
such as `camera::BETWEEN`), which techniques accept and generators stay inside (`Port::within`);
and its contract's test (a breach code per value, `mr_core::check::Breach`), which a reference of the source type (`mr_core::Meaning::Reference`, a component taking what
the sources give) runs to check them.

A query that only makes a structure faster is an optional function of its type
(`mr_core::TypeFn`, stated on its ports by `Port::type_fn`, such as `voxel_volume::EMPTY`): a
default that is always right, and perhaps an adapter giving it from the type's other functions
(slower). A provider offers it (`Port::offers`); a reader has code with it and code without
(`Port::chooses`, chosen at compile time from what its input offers) or requires it
(`Port::requires`: the provider's own, else the adapter). `show` says per edge which came.

A type whose values can be worked on in pieces states how, once (`mr_core::Split`, on its port by
`Port::splits`): how a value divides among the members of a work group, how the pieces join back,
and how far a piece reads into its neighbours. It may state several ways, each a `Split` of a
name of its own (`Split::NAME`) and one more `Port::splits` in the type's directory: a `split`
in a program names one (`.by("NAME")`), and the first stated is the type's default. The generic
parts `split` and `join` then work on it, as does splitting a node across devices; a type stating
none is not split.

A type whose values can be written as a raw stream and read back states how: each way a
`mr_core::Way` (a name, `write`, `read`, its knobs, what it loses, what it makes of missing
pieces) and one more `Port::streams` in the type's directory, nothing elsewhere. A type with a
stored form has the way `stored` without stating it. The generic nodes `write` and `read` then
work on it, the ways the modes of their knob `way` and the ways' knobs their own.
