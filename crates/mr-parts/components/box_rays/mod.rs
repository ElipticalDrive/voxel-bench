//! The reference of boxes seen through a camera: each pixel's camera ray met with every box of
//! the set from outside by the slab method (the ray's span inside each pair of parallel planes
//! of the box, their overlap the span inside the box), up to `view_reach` along it; the nearest entry
//! kept; a miss where none is met. A hit is the one `face_rays` gives for the same cells: the
//! face the ray enters the box through, of the cell of the box that face belongs to; a ray
//! through the line between two cells of that face takes the lesser cell (by z, y, x) as the
//! faces' shared order does. A ray starting inside a box does not meet it. It covers its type's
//! corner cases by knobs of their names: of boxes entered at equal t ([`blocks_hits::TIE`]) by
//! default the first by the shared order wins, the face's cell then its normal
//! ([`faces::tie_key`]); a ray meeting an edge exactly ([`EDGE`]) falls by default on the side it
//! is cast.
//!
//! It agrees with the faces of the same world only where the boxes leave no gap or overlap
//! between them (no entry through a side another solid cell hides is nearer than the exposed
//! one: true of every cut of the solid cells) and the ray is not within rounding of an edge.
mod known;

use crate::nodes::blocks_hits;
use crate::sides::Turned;

use crate::edges::{
    blocks,
    camera::{self, Camera, EDGE},
    camera_data,
    faces::{self, Face},
    field,
    ray_query::{self, Equal, Hit, Members, laid},
};
use mr_core::{Access, Component, Covers, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// How a tie is decided.
    tie: Equal,
    /// Whether a ray meeting an edge exactly is answered on any side of it, else as it is cast.
    any_side: bool,
    rank: usize,
    /// The parts its hits hold.
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam = io.input::<camera::Value>(0).clone();
        let set = io.input::<blocks::Value>(1).clone();
        laid::run(io, self.held, |px, screen, held| hits(self, px, screen, &*cam, &set, (held, held)));
    }
}

/// The nearest box along pixel `px`'s ray, for scalar code built together (the camera compiled
/// in where the build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C, set: &blocks::Value, (_, gives): (I, O)) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let answers = |near: Vec<(f32, Face)>| {
        let near = node.tie.nearest(near.into_iter(), faces::tie_key).into_iter();
        ray_query::or_miss(near.map(|(t, f)| Hit::of(gives, t, f.cell, f.material).orientation(|| f.normal.map(f32::from)).placed(&ray)).collect())
    };
    let cast = set.iter().filter_map(|b| b.enter(ray.origin, ray.dir, node.tmax).map(|(t, cell, normal)| (t, Face { cell, normal, material: b.material })));
    let through = cam.exact(px, screen).filter(|t| node.any_side && t.meets_an_edge(node.tmax));
    let sides = through.iter().flat_map(Turned::each).map(|side| {
        let met = set.iter().filter_map(|b| side.enters(b.cell, b.extent).map(|e| (Face { cell: e.cell, normal: e.normal, material: b.material }, e.plane)));
        answers(side.nearest(met, &ray, node.tmax))
    });
    let all = ray_query::allowed(answers(cast.collect()), sides);
    ray_query::ranked(&all, node.rank).flatten().unwrap_or(Hit::miss(gives))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &blocks::Value) -> Hit<O>; sets);

pub type Is<'s> = blocks_hits::BlocksHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), blocks::port("blocks"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        knobs: vec![blocks_hits::TIE.knob(), EDGE.knob(), ray_query::rank_knob()],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases {
            covers: vec![Covers::of(blocks_hits::TIE), Covers::of(EDGE)],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest box entered along each pixel's camera ray, by the slab method.",
            mr_core::node_maker(|k| {
                let (tie, any_side) = (Equal::of(&blocks_hits::TIE, k.get("tie")), k.get("edge") > 0.0);
                Box::new(Node { tmax: camera_data::far(k), tie, any_side, rank: k.get("rank") as usize, held: ray_query::held_out(k, 0) })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use mr_seeded::next;
    use super::*;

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
            let b = blocks::Block { cell, extent: [1, 1, 1], material: 1 };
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
            let got = b.enter(o, d, 1000.0).map(|(t, cell, normal)| (t, Face { cell, normal, material: b.material }));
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
