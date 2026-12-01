//! A list of breaches of an edge type's contract (`mr_core::check::Breach`, one per item
//! probed, in the items' order), for a contract component probing a type that is a set of
//! items.
use std::sync::Arc;

use mr_core::check::Breach;
use mr_core::{Element, Port, Screen, Stored};

/// What a list of breaches carries: one per item probed, in the items' order.
pub type Value = Arc<Vec<Breach>>;

/// A port carrying a list of breaches; stored, one word per item.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).stored(Stored {
        words: 1,
        types: Breach::TYPES,
        shared: Breach::SHARED,
        upload,
        download,
        grid: None,
        measure: mr_core::measure_of::<Breach>(),
        fields: &[],
    })
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<Value>().expect("breaches").iter().map(|b| b.0).collect()
}

fn download(words: &[u32], _: Screen, _: Option<mr_core::Value>) -> mr_core::Value {
    Box::new(Arc::new(words.iter().map(|&w| Breach(w)).collect::<Vec<_>>()) as Value)
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
