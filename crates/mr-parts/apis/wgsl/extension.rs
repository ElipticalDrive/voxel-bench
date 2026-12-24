//! This API's extension: its code of the forms shared types state ([`mr_core::Element::FORM`]),
//! by the name this API knows each type by (declared in its prelude, as `alias Rgb = Vec3`), and
//! of the combines types state ([`mr_core::Element::COMBINE`]), by the combine's name. To the
//! rest of the code it is part of the API.
use mr_core::{CombineCode, FormCode};

/// The forms' code: `fn $form(e: T) -> T`, the knobs as `$knob.NAME`.
pub(crate) const FORMS: &[(&str, FormCode)] = &[(
    "Rgb",
    // Light as written: each channel saturated at 2^headroom, below zero kept.
    FormCode::Text(
        "fn $form(e: Rgb) -> Rgb {\n    let t = exp2(f32(u32($knob.headroom)));\n    \
         return Rgb(min(e.x, t), min(e.y, t), min(e.z, t));\n}\n",
    ),
)];

/// The combines' code: a statement landing the word `$word` (a `u32`) on the word `$at` (a
/// pointer to an `atomic<u32>`) holding what landed before, word by word; values land in any
/// order, so an ordered combine is refused.
pub(crate) const COMBINES: &[(&str, CombineCode)] = &[
    ("u32 sum", CombineCode::Text("atomicAdd($at, $word);")),
    // A compare-exchange loop on the bits: the order of the additions is any.
    ("f32 sum", CombineCode::Text(
        "{\n    var old = atomicLoad($at);\n    loop {\n        \
         let r = atomicCompareExchangeWeak($at, old, bitcast<u32>(bitcast<f32>(old) + bitcast<f32>($word)));\n        \
         if (r.exchanged) { break; }\n        old = r.old_value;\n    }\n}",
    )),
];

/// The text of the combine `name` ([`COMBINES`]) landing `word` on `at`, if this extension
/// holds it.
pub(crate) fn landed(name: &str, at: &str, word: &str) -> Option<String> {
    match COMBINES.iter().find(|c| c.0 == name)?.1 {
        CombineCode::Text(t) => Some(t.replace("$at", at).replace("$word", word)),
        CombineCode::Native(_) => unreachable!("this API's combines are text"),
    }
}
