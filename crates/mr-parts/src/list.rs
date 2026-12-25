//! A list of one element: a set or sequence of items, any number of them. An edge type that is
//! one states its element ([`Element`]: words, fields, code and category) and what is its own;
//! what every such type does alike is written here once, for any element.
use std::sync::Arc;

use mr_core::{Across, Element, Port, Stored, measure_of};

/// What an edge carrying a list of `T` carries.
pub type Value<T> = Arc<Vec<T>>;

/// A port carrying a list of `T`, of the element's category and generators; stored, one element
/// per item. Each element stands alone, saying nothing of another, so a list divides into runs of
/// whole elements by its stored form; a piece reads any distance into its neighbours. A type whose
/// lists native code built together reads or writes adds [`CODE`] under that API.
pub fn port<T: Element>(name: &'static str) -> Port {
    Port::of::<Value<T>>(name)
        .category(T::CATEGORY)
        .stored(stored::<T>())
        .splits_as_stored(Across::Anywhere)
        .generators(T::GENERATORS)
}

/// What native code built together calls: it reads a list with [`at`] and [`len`] and writes it
/// with [`collect`].
pub const CODE: &str = concat!(module_path!(), "::{at, len, collect}");

/// The stored form of a list of `T`.
pub fn stored<T: Element>() -> Stored {
    Stored {
        types: T::TYPES,
        shared: T::SHARED,
        measure: measure_of::<T>(),
        fields: T::FIELDS,
        ..Stored::new(T::WORDS, upload::<T>, download::<T>)
    }
}

/// The item at index `i`.
#[inline]
pub fn at<T>(v: &Value<T>, i: usize) -> &T {
    &v[i]
}

/// Its number of items.
#[inline]
pub fn len<T>(v: &Value<T>) -> usize {
    v.len()
}

/// The list of the items emitted, in order.
#[inline]
pub fn collect<T>(items: Vec<T>) -> Value<T> {
    Arc::new(items)
}

fn upload<T: Element>(v: &mr_core::Value) -> Vec<u32> {
    let list = v.downcast_ref::<Value<T>>().expect("a list of its type");
    let mut out = Vec::with_capacity(list.len() * T::WORDS);
    list.iter().for_each(|e| e.write(&mut out));
    out
}

fn download<T: Element>(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    Box::new(collect(words.chunks_exact(T::WORDS).map(T::read).collect::<Vec<T>>()))
}
