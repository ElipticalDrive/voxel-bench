//! The probe of sets a ray can meet, written once: one ray per sample from outside the box of
//! the whole set (where all is empty), aimed at a random point inside it; the nearest element
//! the ray meets, ties broken by the elements' tie keys, gives the sample. An edge type whose
//! elements a ray can meet implements [`Meet`] (in Rust; probes run on the CPU), and its probe
//! is [`component`] given its ports, how a value becomes the elements met and how the samples,
//! row by row, become the output's value.
use std::any::Any;

use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Port, Read};
use mr_core::Write;

use crate::random::{hash, unit};

/// An element a ray can meet.
pub trait Meet: Send + Sync {
    /// Orders two elements met at the same t: the lesser is the one seen.
    type Key: PartialOrd;
    /// What a probe shows of the element met, and (by default) of none.
    type Hit: Default;
    /// Where a ray from `o` along `d` meets the element, as a multiple of `d`, if it does.
    fn meet(&self, o: [f32; 3], d: [f32; 3]) -> Option<f32>;
    fn tie_key(&self) -> Self::Key;
    /// The box the element lies in: (lowest, highest corner).
    fn bounds(&self) -> ([f32; 3], [f32; 3]);
    /// The sample of the element met at `t`.
    fn hit(&self, t: f32) -> Self::Hit;
}

/// Where the ray from `o` along `d` meets the unit square that is the side of `cell` facing
/// `normal` (one axis, plus or minus one), from its front, if it does: t >= 0, edges included.
/// Whether the point met is within the square is decided by products of distances
/// ([`within`]), so of two squares sharing an edge one is met by every ray through it.
pub fn meet(cell: [i32; 3], normal: [i8; 3], o: [f32; 3], d: [f32; 3]) -> Option<f32> {
    let a = normal.iter().position(|&n| n != 0).expect("a side has a normal");
    let s = normal[a] as f32;
    if d[a] * s >= 0.0 {
        return None;
    }
    let plane = cell[a] as f32 + if s > 0.0 { 1.0 } else { 0.0 };
    let t = (plane - o[a]) / d[a];
    if t < 0.0 {
        return None;
    }
    let lo = cell.map(|c| c as f32);
    let inside = (0..3)
        .filter(|&b| b != a)
        .all(|b| within(plane - o[a], d[a], lo[b] - o[b], lo[b] + 1.0 - o[b], d[b]));
    inside.then_some(t)
}

/// Whether, where the ray has gone `w` along axis a (its direction there `da`), it has gone
/// between `lo` and `hi` (both included) along axis b (`db` there): `lo <= w / da * db <= hi`
/// by products alone, so the squares on either side of an edge (each the other's `w` and bound)
/// compare the same two products, and not both find the ray past it.
#[inline]
pub fn within(w: f32, da: f32, lo: f32, hi: f32, db: f32) -> bool {
    let s = da.signum();
    let p = s * (w * db);
    p >= s * (lo * da) && p <= s * (hi * da)
}

/// Orders sides of cells of equal t for references and probes: by cell (z, y, x), then normal.
pub fn tie_key(cell: [i32; 3], normal: [i8; 3]) -> ([i32; 3], [i8; 3]) {
    ([cell[2], cell[1], cell[0]], normal)
}

/// A side of a cell as a probe meets it, with how many times its set holds it (or its cell).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub cell: [i32; 3],
    pub normal: [i8; 3],
    pub material: u16,
    pub copies: u32,
}

/// What a probe of sides of cells shows along one ray: the nearest one met, at t (all zero for
/// none).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Met {
    pub t: f32,
    pub seen: Seen,
}

impl Meet for Seen {
    type Key = ([i32; 3], [i8; 3]);
    type Hit = Met;
    fn meet(&self, o: [f32; 3], d: [f32; 3]) -> Option<f32> {
        meet(self.cell, self.normal, o, d)
    }
    fn tie_key(&self) -> Self::Key {
        tie_key(self.cell, self.normal)
    }
    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let c = self.cell.map(|v| v as f32);
        (c, c.map(|v| v + 1.0))
    }
    fn hit(&self, t: f32) -> Met {
        Met { t, seen: *self }
    }
}

/// The sides (cell, normal, material) of a set, each with how many times the set holds it.
pub fn seen(sides: impl IntoIterator<Item = ([i32; 3], [i8; 3], u16)>) -> Vec<Seen> {
    let sides: Vec<_> = sides.into_iter().collect();
    let mut copies = std::collections::HashMap::new();
    for &(cell, normal, _) in &sides {
        *copies.entry((cell, normal)).or_insert(0) += 1;
    }
    let held = |(cell, normal, material)| Seen { cell, normal, material, copies: copies[&(cell, normal)] };
    sides.into_iter().map(held).collect()
}

/// The sides of the cells of a set of (cell, material) that face no cell of it, each with how
/// many times the set holds its cell (the material of its first time).
pub fn seen_cells(cells: impl IntoIterator<Item = ([i32; 3], u16)>) -> Vec<Seen> {
    const SIDES: [[i8; 3]; 6] =
        [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
    let mut held: std::collections::HashMap<[i32; 3], (u16, u32)> = Default::default();
    for (cell, material) in cells {
        held.entry(cell).or_insert((material, 0)).1 += 1;
    }
    let mut out = vec![];
    for (&cell, &(material, copies)) in &held {
        for normal in SIDES {
            if !held.contains_key(&[0, 1, 2].map(|a| cell[a] + normal[a] as i32)) {
                out.push(Seen { cell, normal, material, copies });
            }
        }
    }
    out
}

/// The box of every element, the unit box if there are none.
fn bounds<E: Meet>(set: &[E]) -> ([f32; 3], [f32; 3]) {
    if set.is_empty() {
        return ([0.0; 3], [1.0; 3]);
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for e in set {
        let (l, h) = e.bounds();
        for a in 0..3 {
            lo[a] = lo[a].min(l[a]);
            hi[a] = hi[a].max(h[a]);
        }
    }
    (lo, hi)
}

/// Ray `i` of `seed` into the box (`lo`, `hi`): origin and direction.
fn ray(lo: [f32; 3], hi: [f32; 3], i: u32, seed: u32) -> ([f32; 3], [f32; 3]) {
    let s = hash(seed);
    let r = |k: u32| unit(hash(s ^ (6 * i + k)));
    let centre: [f32; 3] = [0, 1, 2].map(|a| (lo[a] + hi[a]) / 2.0);
    let radius = (0..3).map(|a| (hi[a] - lo[a]).powi(2)).sum::<f32>().sqrt() / 2.0 + 1.0;
    // A direction uniform on the sphere, the origin that far out from the centre.
    let (z, phi) = (2.0 * r(0) - 1.0, std::f32::consts::TAU * r(1));
    let ring = (1.0 - z * z).max(0.0).sqrt();
    let out = [ring * phi.cos(), ring * phi.sin(), z];
    let o: [f32; 3] = [0, 1, 2].map(|a| centre[a] + radius * out[a]);
    let target: [f32; 3] = [0, 1, 2].map(|a| lo[a] + (hi[a] - lo[a]) * r(2 + a as u32));
    (o, [0, 1, 2].map(|a| target[a] - o[a]))
}

/// The sample of the nearest element a ray from `o` along `d` meets.
pub fn nearest<E: Meet>(set: &[E], o: [f32; 3], d: [f32; 3]) -> E::Hit {
    let mut best: Option<(f32, &E)> = None;
    for e in set {
        let Some(t) = e.meet(o, d) else { continue };
        if best.is_none_or(|(bt, be)| t < bt || (t == bt && e.tie_key() < be.tie_key())) {
            best = Some((t, e));
        }
    }
    best.map_or_else(Default::default, |(t, e)| e.hit(t))
}

/// The samples of `set` over the rows `rows` (first, one past the last) of a grid `extent`
/// wide, row by row, rays chosen by `seed`.
pub fn samples<E: Meet>(set: &[E], extent: [u32; 2], rows: [u32; 2], seed: u32) -> Vec<E::Hit> {
    let (lo, hi) = bounds(set);
    let pixels = (rows[0]..rows[1]).flat_map(|y| (0..extent[0]).map(move |x| y * extent[0] + x));
    pixels.map(|i| {
        let (o, d) = ray(lo, hi, i, seed);
        nearest(set, o, d)
    })
    .collect()
}

/// The grid of a value's words, as [`Extent::shape`].
type Shape = fn(&[u32]) -> [u32; 2];

struct Node<V, E: Meet, W> {
    seed: u32,
    elements: fn(&V) -> Vec<E>,
    value: fn(Vec<E::Hit>) -> W,
}

impl<V: Any, E: Meet + 'static, W: Any + Send + Sync> DynNode for Node<V, E, W> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set = (self.elements)(io.input::<V>(0));
        let out = (self.value)(samples(&set, io.extent, io.rows, self.seed));
        io.put::<W>(0, out);
    }
}

/// A probe of values `V` of the port `set`, its code for the API `api`: `elements` gives what
/// a ray meets of a value; one sample per sample of `view` (`shape` gives the grid of its
/// words), `value` makes them the value `W` of the port `samples`; knob `seed` chooses the rays.
pub fn component<V: Any, E: Meet + 'static, W: Any + Send + Sync>(
    doc: &'static str,
    [set, view, samples]: [Port; 3],
    (shape, api): (Shape, &'static str),
    elements: fn(&V) -> Vec<E>,
    value: fn(Vec<E::Hit>) -> W,
) -> Component {
    Component {
        inputs: vec![set, view],
        outputs: vec![samples],
        knobs: vec![KnobDecl { name: "seed", default: 1.0, doc: "which rays", kind: mr_core::Numbers::Whole, ..KnobDecl::NONE }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec![api],
            ..FnDecl::new("samples", Domain::Grid(Extent { input: 1, shape }))
        }],
        meta: &[("is", "probe")],
        ..Component::new(
            doc,
            mr_core::node_maker(move |k| {
                Box::new(Node { seed: k.get("seed") as u32, elements, value })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A planted set a ray can meet, known to nothing else: balls of radius 1/2 at cells'
    /// centres. Its probe is the shared one, given only its [`Meet`].
    struct Ball([f32; 3]);

    impl Meet for Ball {
        type Key = [u32; 3];
        type Hit = u32;
        fn meet(&self, o: [f32; 3], d: [f32; 3]) -> Option<f32> {
            let oc: [f32; 3] = [0, 1, 2].map(|a| o[a] - self.0[a]);
            let dot = |x: [f32; 3], y: [f32; 3]| (0..3).map(|a| x[a] * y[a]).sum::<f32>();
            let (a, b, c) = (dot(d, d), dot(oc, d), dot(oc, oc) - 0.25);
            let disc = b * b - a * c;
            (disc >= 0.0).then(|| (-b - disc.sqrt()) / a).filter(|t| *t >= 0.0)
        }
        fn tie_key(&self) -> [u32; 3] {
            self.0.map(f32::to_bits)
        }
        fn bounds(&self) -> ([f32; 3], [f32; 3]) {
            (self.0.map(|v| v - 0.5), self.0.map(|v| v + 0.5))
        }
        fn hit(&self, _: f32) -> u32 {
            self.0[0] as u32 + 1
        }
    }

    #[test]
    fn a_planted_set_a_ray_can_meet_is_probed_by_the_shared_loop() {
        let one = samples(&[Ball([0.5; 3])], [8, 8], [0, 8], 1);
        assert_eq!(one.len(), 64);
        // Every ray aims at a point inside the box of the one ball; those its sphere meets
        // show it, the others nothing.
        assert!(one.iter().all(|&h| h <= 1) && one.contains(&1) && one.contains(&0), "{one:?}");
        // The nearest of two shows: the far ball is hidden where the near one is met.
        let two = samples(&[Ball([0.5; 3]), Ball([5.5, 0.5, 0.5])], [16, 16], [0, 16], 2);
        assert!(two.contains(&1) && two.contains(&6));
        // The rows asked for are those of the whole grid.
        assert_eq!(samples(&[Ball([0.5; 3])], [8, 8], [2, 4], 1), one[16..32]);
        // Its probe is a component with the ports given and a knob for the rays.
        let c = component(
            "planted",
            [Port::of::<Vec<[f32; 3]>>("balls"), Port::of::<u32>("view"), Port::of::<Vec<u32>>("hits")],
            (|_| [8, 8], "planted_api"),
            |v: &Vec<[f32; 3]>| v.iter().map(|&c| Ball(c)).collect(),
            |values: Vec<u32>| values,
        );
        assert_eq!((c.inputs.len(), c.outputs.len(), c.knobs[0].name), (2, 1, "seed"));
        assert_eq!(c.functions[0].apis, ["planted_api"]);
    }
}
