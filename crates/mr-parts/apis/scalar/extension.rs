//! This API's extension: its code of the forms shared types state ([`mr_core::Element::FORM`]),
//! by the name every API knows each type by. To the rest of the code it is part of the API.
use mr_core::FormCode;

use crate::image::Rgb;

/// The forms' code: a function putting one element in the form, the knobs' values given in the
/// order the type states them.
pub(crate) const FORMS: &[(&str, FormCode)] = &[("Rgb", FormCode::Native(|e, k| {
    let c = e.downcast_mut::<Rgb>().expect("an Rgb");
    *c = rgb(*c, k);
}))];

/// Light as written: each channel saturated at 2^headroom (the knob `headroom`, whole bits),
/// below zero kept.
#[inline]
fn rgb(c: Rgb, k: &[f64]) -> Rgb {
    let top = (k[0] as u32 as f32).exp2();
    Rgb(c.0.map(|x| x.min(top)))
}

/// `e` in the form [`FORMS`] holds at `at`, the knobs' values `knobs`: what built code calls.
#[inline]
pub fn formed<T: 'static>(mut e: T, at: usize, knobs: &[f64]) -> T {
    match FORMS[at].1 {
        FormCode::Native(f) => f(&mut e, knobs),
        FormCode::Text(_) => unreachable!("this API's forms are native"),
    }
    e
}
