//! This API's extension: its code of the forms shared types state ([`mr_core::Element::FORM`]),
//! by the name every API knows each type by, and of the combines types state
//! ([`mr_core::Element::COMBINE`]), by the combine's name. To the rest of the code it is part of
//! the API.
use mr_core::{CombineCode, Element, FormCode};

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

/// The combines' code: into the earlier element's words the later one's, word by word.
pub(crate) const COMBINES: &[(&str, CombineCode)] = &[
    ("u32 sum", CombineCode::Native(|a, b| a.iter_mut().zip(b).for_each(|(x, y)| *x = x.wrapping_add(*y)))),
    ("f32 sum", CombineCode::Native(|a, b| {
        a.iter_mut().zip(b).for_each(|(x, y)| *x = (f32::from_bits(*x) + f32::from_bits(*y)).to_bits())
    })),
];

/// `a` and the later `b`, landing on one index, combined by the combine [`COMBINES`] holds at
/// `at`: what built code calls.
#[inline]
pub fn combined<T: Element>(a: T, b: T, at: usize) -> T {
    let CombineCode::Native(f) = COMBINES[at].1 else { unreachable!("this API's combines are native") };
    let (mut x, mut y) = (Vec::with_capacity(T::WORDS), Vec::with_capacity(T::WORDS));
    a.write(&mut x);
    b.write(&mut y);
    f(&mut x, &y);
    T::read(&x)
}

/// The empty element of the combine `T` states ([`mr_core::Combining::empty`]): what an index
/// nothing lands on holds.
#[inline]
pub fn empty<T: Element>() -> T {
    T::read(T::COMBINE.expect("a type stating its combine").empty)
}
