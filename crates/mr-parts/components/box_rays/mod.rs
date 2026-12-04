//! The reference of boxes seen through a camera: each pixel's camera ray met with every box of
//! the set from outside by the slab method (the ray's span inside each pair of parallel planes
//! of the box, their overlap the span inside the box), up to 1000 along it; the nearest entry
//! kept; a miss where none is met. A hit is the one `face_rays` gives for the same cells: the
//! face the ray enters the box through, of the cell of the box that face belongs to; a ray
//! through the line between two cells of that face takes the lesser cell (by z, y, x) as the
//! faces' shared order does, and of equal entries the first by that order wins, the face's
//! cell then its normal ([`faces::tie_key`]). A ray starting inside a box does not meet it.
//! It agrees with the faces of the same world only where the boxes leave no gap or overlap
//! between them (no entry through a side another solid cell hides is nearer than the exposed
//! one: true of every cut of the solid cells) and the ray is not within rounding of an edge.
mod known;

use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    camera::{self, Camera},
    camera_data,
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The parts its hits hold.
pub struct Node(u32);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

/// Where the ray from `o` along `d` enters `b` from outside, within `tmax`: the distance and
/// the face entered, as a face of the cell of the box it belongs to.
pub fn enter(b: &Block, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, Face)> {
    let lo = b.cell.map(|c| c as f32);
    let hi: [f32; 3] = [0, 1, 2].map(|a| lo[a] + b.extent[a] as f32);
    let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut entries = [f32::NEG_INFINITY; 3];
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < lo[a] || o[a] > hi[a] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((lo[a] - o[a]) / d[a], (hi[a] - o[a]) / d[a]);
        entries[a] = t1.min(t2);
        near = near.max(entries[a]);
        far = far.min(t1.max(t2));
    }
    if near > far || !(0.0..=tmax).contains(&near) {
        return None;
    }
    // Of the axes entered at the nearest t (an edge or corner), the face of least order.
    (0..3)
        .filter(|&a| entries[a] == near)
        .map(|a| {
            let mut cell = b.cell;
            let mut normal = [0i8; 3];
            if d[a] > 0.0 {
                normal[a] = -1;
            } else {
                normal[a] = 1;
                cell[a] += b.extent[a] as i32 - 1;
            }
            for c in (0..3).filter(|&c| c != a) {
                let v = if d[c] == 0.0 { o[c] } else { o[c] + near * d[c] };
                let mut i = v.floor() as i32;
                if v == i as f32 {
                    i -= 1;
                }
                cell[c] = i.clamp(b.cell[c], b.cell[c] + b.extent[c] as i32 - 1);
            }
            (near, Face { cell, normal, material: b.material })
        })
        .min_by_key(|(_, f)| faces::tie_key(f))
}

/// The nearest box along pixel `px`'s ray, for scalar code built together (the camera compiled
/// in where the build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(_: &Node, px: [u32; 2], screen: [u32; 2], cam: &C, set: &blocks::Value) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let mut best: Option<(f32, Face)> = None;
    for b in set.iter() {
        let Some((t, f)) = enter(b, ray.origin, ray.dir, 1000.0) else { continue };
        if best.is_none_or(|(bt, bf)| t < bt || (t == bt && faces::tie_key(&f) < faces::tie_key(&bf))) {
            best = Some((t, f));
        }
    }
    best.map_or(Hit::MISS, |(t, f)| Hit::new(t, f.cell, f.material).orientation(|| f.normal.map(f32::from)))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &blocks::Value) -> Hit<O>);

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &blocks::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, &**cam, set));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), blocks::port("blocks"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the nearest box entered along each pixel's camera ray, by the slab method.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// Over random single cells (the boxes one cell each) and random rays, the slab entry is the
    /// hit of the faces' reference: the nearest face `faces::meet` finds of the cell's six.
    #[test]
    fn a_cells_entry_is_the_nearest_face_met() {
        let mut s = 9u64;
        let unit = |s: &mut u64| next(s) as f32 / (1u64 << 31) as f32;
        let mut met = 0;
        for round in 0..20000 {
            let cell = [0, 1, 2].map(|_| (next(&mut s) % 5) as i32 - 2);
            // Aimed at a point of the cell (on the grid half the time, so on an edge or a face);
            // a zero component of the direction keeps the origin in line with the point.
            let at: [f32; 3] = [0, 1, 2].map(|a| {
                let u = unit(&mut s);
                cell[a] as f32 + if next(&mut s).is_multiple_of(2) { (u * 4.0).floor() / 4.0 } else { u }
            });
            let mut o: [f32; 3] = [0, 1, 2].map(|_| unit(&mut s) * 12.0 - 6.0);
            let mut d: [f32; 3] = [0, 1, 2].map(|a| at[a] - o[a]);
            for a in 0..3 {
                if next(&mut s).is_multiple_of(4) {
                    (d[a], o[a]) = (0.0, at[a]);
                }
            }
            if d == [0.0; 3] {
                continue;
            }
            let b = Block { cell, extent: [1, 1, 1], material: 1 };
            let mut want: Option<(f32, Face)> = None;
            for a in 0..3 {
                for n in [-1i8, 1] {
                    let mut normal = [0i8; 3];
                    normal[a] = n;
                    let f = Face { cell, normal, material: 1 };
                    let Some(t) = faces::meet(&f, o, d).filter(|&t| t <= 1000.0) else { continue };
                    if want.is_none_or(|(bt, bf)| t < bt || (t == bt && faces::tie_key(&f) < faces::tie_key(&bf))) {
                        want = Some((t, f));
                    }
                }
            }
            let got = enter(&b, o, d, 1000.0);
            // Only a ray starting inside the cell differs (its faces are all behind it).
            match (got, want) {
                (Some((t, f)), Some((wt, wf))) => {
                    met += 1;
                    assert!((t - wt).abs() <= 1e-3 * wt.max(1.0) && f == wf, "round {round}: {got:?} vs {want:?}");
                }
                (None, None) => {}
                _ => {
                    let inside = (0..3).all(|a| o[a] >= cell[a] as f32 && o[a] <= cell[a] as f32 + 1.0);
                    let rim = (0..3).any(|a| d[a] == 0.0 && (o[a] == cell[a] as f32 || o[a] == cell[a] as f32 + 1.0));
                    assert!(inside || rim, "round {round}: {got:?} vs {want:?} for {o:?} {d:?}");
                }
            }
        }
        assert!(met > 500, "only {met} rays met");
    }
}
