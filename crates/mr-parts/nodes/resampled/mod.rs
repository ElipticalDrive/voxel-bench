//! Brings a picture from the size of one view to that of another. What its components share:
//! their ports ([`inputs`]), their function ([`function`]) and the sizes each is checked at
//! ([`sizes`]).
use crate::edges::{camera_data::{self, View}, field};
use crate::image::Rgb;
use mr_core::picked::{OwnCases, give};
use mr_core::{Access, Domain, Extent, FnDecl, MetaField, Out, Port, Read, Write};

mr_core::node_type! {
    Resampled: "Brings the colours of one view's pixels to the size of another view.";
    takes { colour: field::Value<Rgb>, from: camera_data::View, to: camera_data::View }
    same { [colour, from] }
    gives { colour: field::Value<Rgb> }
    of { colour: [to] }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of the type: the colours, the view whose pixels they are, and the
/// view whose size they are brought to.
pub fn inputs() -> Vec<Port> {
    vec![field::port::<Rgb>("colour"), camera_data::port("from"), camera_data::port("to")]
}

/// The function `name` of such a component, in `apis`: per pixel of the view `to` one colour, of
/// the colours at any index and the view `from`.
pub fn function(name: &'static str, apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis,
        ..FnDecl::new(name, Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
    }
}

/// The sizes a technique of the type is checked at beside the one its inputs' type gives both
/// views, 33 by 31: stated by each as cases of its own ([`mr_core::Cases::own`]), made in the native
/// API `api`.
pub fn sizes(api: &'static str) -> OwnCases {
    let cases = [
        ("the same size: the picture itself", 33, 31),
        ("twice as large: every pixel four times", 66, 62),
        ("a whole number of pixels to one along, one down", 11, 31),
        ("one pixel: the mean of all", 1, 1),
        ("smaller, no whole number of times", 20, 17),
        ("larger, no whole number of times", 50, 45),
        ("smaller along, larger down", 14, 70),
        ("larger along, smaller down", 80, 9),
    ];
    let views = cases.map(|(why, w, h)| (why, View { w, h, ..View::EMPTY }));
    OwnCases::of("to", camera_data::port("to"), FnDecl { apis: vec![api], ..give(Out::One) }, views.to_vec())
}
