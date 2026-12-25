//! A batch of rays: a set to ask a query together, each ray for itself, in the order its writer
//! gives.
use std::sync::Arc;

use mr_core::{Across, Category, Cells, Field, Number, Port, Ray, Split, Stored, split::joined};

/// What an edge of rays carries.
pub type Value = Arc<Vec<Ray>>;

/// A ray: where it starts (`ox oy oz`), its direction (`dx dy dz`).
const FIELDS: &[Field] = &[
    Field { name: "ox", word: 0, number: Number::F32 },
    Field { name: "oy", word: 1, number: Number::F32 },
    Field { name: "oz", word: 2, number: Number::F32 },
    Field { name: "dx", word: 3, number: Number::F32 },
    Field { name: "dy", word: 4, number: Number::F32 },
    Field { name: "dz", word: 5, number: Number::F32 },
];

/// How a batch divides: evenly, each share a batch. No ray's answer depends
/// on another ray, so a piece reads nothing of its neighbours and no query crosses pieces.
struct Batch;

impl Split for Batch {
    const NAME: &'static str = "runs";
    type Value = Value;
    type Piece = Value;
    const REACH: Across = Across::Never;
    fn count(v: &Value) -> usize {
        v.len()
    }
    fn piece(v: &Value, cells: &Cells) -> Value {
        Arc::new(cells.of(v, 1).collect::<Vec<_>>().concat())
    }
    fn join(pieces: Vec<(Cells, Value)>, _: Option<Value>) -> Value {
        Arc::new(joined(pieces.into_iter().map(|(cells, p)| (cells, Arc::unwrap_or_clone(p))).collect(), 1))
    }
}

/// A port carrying rays; stored, six words a ray.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .category(Category::new("rays", "Rays asked together, each an origin and a direction."))
        .stored(Stored { fields: FIELDS, ..Stored::new(6, upload, download) })
        .splits::<Batch>()
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let rays = v.downcast_ref::<Value>().expect("rays");
    rays.iter().flat_map(|r| r.origin.into_iter().chain(r.dir)).map(f32::to_bits).collect()
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let rays = words.as_chunks::<6>().0.iter().map(|w| w.map(f32::from_bits));
    let rays = rays.map(|[ox, oy, oz, dx, dy, dz]| Ray { origin: [ox, oy, oz], dir: [dx, dy, dz] });
    Box::new(Arc::new(rays.collect::<Vec<Ray>>()) as Value)
}
