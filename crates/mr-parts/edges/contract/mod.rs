//! A list of breaches of an edge type's contract (`mr_core::check::Breach`, one per item
//! probed, in the items' order), for a contract component probing a type that is a set of
//! items.
use std::sync::Arc;

use mr_core::check::Breach;
use mr_core::{Category, Element, Port, Stored};

/// What a list of breaches carries: one per item probed, in the items' order.
pub type Value = Arc<Vec<Breach>>;

/// A port carrying a list of breaches; stored, one word per item.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new(
        "contract breaches",
        "One code per item probed of the ways it breaks its type's contract.",
    )).stored(Stored {
        types: Breach::TYPES,
        shared: Breach::SHARED,
        measure: mr_core::measure_of::<Breach>(),
        fields: Breach::FIELDS,
        ..Stored::new(1, upload, download)
    })
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<Value>().expect("breaches").iter().map(|b| b.0).collect()
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    Box::new(Arc::new(words.iter().map(|&w| Breach(w)).collect::<Vec<_>>()) as Value)
}

