//! The faces whose front the viewpoint (the view's eye) can be on: the faces kept in six lists
//! by normal (`sides`, made every frame), each list with the nearest and farthest of its
//! planes along its axis; per list one test of the eye against those planes drops it at once
//! where it is wholly behind and passes it whole where it is wholly in front, else each face of
//! it is tested against its own plane. The faces given back in the order given. A face is kept
//! where the eye is on its normal's side of its plane, or in it.
use std::sync::Arc;

use crate::edges::{
    camera_data::{self, View},
    faces::{self, Face},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// The plane of `face` along its axis.
#[inline]
fn plane(face: &Face) -> f32 {
    let a = face.axis();
    face.cell[a] as f32 + (face.normal[a] > 0) as i32 as f32
}

/// The faces of `set` whose front `view`'s eye can be on, in order.
#[inline]
pub fn directed(set: &faces::Value, view: &View) -> Vec<Face> {
    // Per side: the indices of its faces, and the least and greatest plane.
    let mut sides: [(Vec<u32>, f32, f32); 6] = std::array::from_fn(|_| (vec![], f32::INFINITY, f32::NEG_INFINITY));
    for (i, f) in set.iter().enumerate() {
        let s = SIDES.iter().position(|&n| n == f.normal).expect("a face has a unit normal");
        let (list, lo, hi) = &mut sides[s];
        list.push(i as u32);
        let p = plane(f);
        (*lo, *hi) = (lo.min(p), hi.max(p));
    }
    // Per face index: whether it is kept.
    let mut kept = vec![false; set.len()];
    for (s, (list, lo, hi)) in sides.iter().enumerate() {
        let (a, e) = (SIDES[s].iter().position(|&n| n != 0).expect("an axis"), view.eye);
        let front = SIDES[s][a] > 0;
        // The eye is in front of a plane `p` where e >= p (towards +) or e <= p (towards -).
        let (all, none) = if front { (e[a] >= *hi, e[a] < *lo) } else { (e[a] <= *lo, e[a] > *hi) };
        if list.is_empty() || none {
            continue;
        }
        for &i in list {
            let p = plane(&set[i as usize]);
            kept[i as usize] = all || if front { e[a] >= p } else { e[a] <= p };
        }
    }
    set.iter().zip(kept).filter(|&(_, k)| k).map(|(f, _)| *f).collect()
}

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: &faces::Value = io.input(0);
        let view: &View = io.input(1);
        let out = directed(set, view);
        io.put::<faces::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![faces::port("faces"), camera_data::port("view")],
        outputs: vec![faces::port("kept")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("kept", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "The faces facing the eye: six lists by normal, a list wholly behind dropped at once.",
            mr_core::node_maker(|_| Box::new(Node)),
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

    /// Over random faces (repeats and ties of planes included) and eyes on and off the grid,
    /// the lists give the faces one by one filtering gives, in the same order.
    #[test]
    fn the_lists_keep_what_filtering_one_by_one_keeps() {
        let mut s = 3u64;
        for round in 0..2000 {
            let mut r = |m: u32| (next(&mut s) % m) as i32;
            let set: faces::Value = Arc::new(
                (0..r(30))
                    .map(|_| Face { cell: [r(6) - 3, r(6) - 3, r(6) - 3], normal: SIDES[r(6) as usize], material: 1 })
                    .collect(),
            );
            let eye = [0, 1, 2].map(|_| r(25) as f32 * 0.5 - 6.0);
            let want: Vec<Face> = set
                .iter()
                .filter(|f| {
                    let a = f.axis();
                    f32::from(f.normal[a]) * (eye[a] - plane(f)) >= 0.0
                })
                .copied()
                .collect();
            assert_eq!(directed(&set, &View { eye, ..View::EMPTY }), want, "round {round}");
        }
    }
}
