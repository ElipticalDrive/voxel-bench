//! This API's extension: its code of the forms shared types state ([`mr_core::Element::FORM`]),
//! by the name this API knows each type by (declared in its prelude, as `alias Rgb = Vec3`). To
//! the rest of the code it is part of the API.
use mr_core::FormCode;

/// The forms' code: `fn $form(e: T) -> T`, the knobs as `$knob.NAME`.
pub(crate) const FORMS: &[(&str, FormCode)] = &[(
    "Rgb",
    // Light as written: each channel saturated at 2^headroom, below zero kept.
    FormCode::Text(
        "fn $form(e: Rgb) -> Rgb {\n    let t = exp2(f32(u32($knob.headroom)));\n    \
         return Rgb(min(e.x, t), min(e.y, t), min(e.z, t));\n}\n",
    ),
)];
