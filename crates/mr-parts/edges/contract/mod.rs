//! Breaches of an edge type's contract, found by its contract's test (which lives with the
//! edge type): one element per value probed, 0 where the contract is kept, else the code of
//! the breach. One generic type: each edge type names its own kinds of breach ([`Kinds`]), and
//! the checks of components score a source by them (`mr_core::check`: every element 0).
use std::marker::PhantomData;
use std::sync::Arc;

use mr_core::{ApiType, Difference, Element, Port, Screen, Stored};

/// The kinds of breach of one edge type's contract: code `k` (from 1) is named `NAMES[k - 1]`.
pub trait Kinds: Send + Sync + 'static {
    const NAMES: &'static [&'static str];
}

/// One value probed: 0 kept, else the code of its breach.
pub struct Breach<K>(pub u32, PhantomData<K>);

impl<K> Breach<K> {
    pub const KEPT: Breach<K> = Breach(0, PhantomData);
    pub fn of(code: u32) -> Breach<K> {
        Breach(code, PhantomData)
    }
}

impl<K> Clone for Breach<K> {
    fn clone(&self) -> Breach<K> {
        *self
    }
}

impl<K> Copy for Breach<K> {}

impl<K> std::fmt::Debug for Breach<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Breach({})", self.0)
    }
}

impl<K> PartialEq for Breach<K> {
    fn eq(&self, other: &Breach<K>) -> bool {
        self.0 == other.0
    }
}

impl<K: Kinds> Breach<K> {
    /// The name of its breach, `None` when kept.
    pub fn name(&self) -> Option<&'static str> {
        (self.0 != 0).then(|| K::NAMES.get(self.0 as usize - 1).copied().unwrap_or("an unknown breach"))
    }
    fn differ(a: &Breach<K>, b: &Breach<K>) -> Vec<Difference> {
        if a == b {
            return vec![];
        }
        vec![Difference { kind: a.name().or(b.name()).expect("they differ"), steps: None }]
    }
}

const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "u32", decls: "" }];

impl<K: Kinds> Element for Breach<K> {
    const WORDS: usize = 1;
    const TYPES: &'static [ApiType] = TYPES;
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.0);
    }
    #[inline]
    fn read(words: &[u32]) -> Breach<K> {
        Breach::of(words[0])
    }
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(Breach::<K>::differ);
}

/// What a list of breaches carries: one per item probed, in the items' order.
pub type Value<K> = Arc<Vec<Breach<K>>>;

/// A port carrying a list of breaches of kinds `K`; stored, one word per item.
pub fn port<K: Kinds>(name: &'static str) -> Port {
    Port::of::<Value<K>>(name).stored(Stored {
        words: 1,
        types: TYPES,
        shared: None,
        upload: upload::<K>,
        download: download::<K>,
        grid: None,
        measure: mr_core::measure_of::<Breach<K>>(),
    })
}

fn upload<K: Kinds>(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<Value<K>>().expect("breaches of its kinds").iter().map(|b| b.0).collect()
}

fn download<K: Kinds>(words: &[u32], _: Screen, _: Option<mr_core::Value>) -> mr_core::Value {
    Box::new(Arc::new(words.iter().map(|&w| Breach::<K>::of(w)).collect::<Vec<_>>()) as Value<K>)
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
