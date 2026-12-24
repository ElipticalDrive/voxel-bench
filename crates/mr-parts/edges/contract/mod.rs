//! A list of breaches of an edge type's contract (`mr_core::check::Breach`, one per item
//! probed, in the items' order), for a contract component probing a type that is a set of
//! items.
use mr_core::check::Breach;
use mr_core::{Category, Port};

use crate::list;

/// What a list of breaches carries: one per item probed, in the items' order.
pub type Value = list::Value<Breach>;

/// A port carrying a list of breaches; stored, one word per item.
pub fn port(name: &'static str) -> Port {
    list::port::<Breach>(name).category(Category::new(
        "contract breaches",
        "One code per item probed of the ways it breaks its type's contract.",
    ))
}
