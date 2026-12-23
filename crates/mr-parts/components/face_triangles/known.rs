//! Known answers, derived by hand: the face of the cell [1, 2, 3] towards +x (material 5) has
//! its square on the plane x = 2 with y from 2 to 3 and z from 3 to 4. Its axis is x, the
//! steps b = y then c = z (the cycle x, y, z). The corners p00 = (2,2,3), p10 = (2,3,3),
//! p01 = (2,2,4), p11 = (2,3,4). Triangle (p00, p10, p11): (p10 - p00) = (0,1,0), (p11 - p00) =
//! (0,1,1), cross = (1*1 - 0*1, 0*0 - 0*1, 0) = (1,0,0): towards +x, kept. Triangle (p00, p11,
//! p01): (0,1,1) x (0,0,1) = (1*1 - 1*0, 0, 0) = (1,0,0), kept. The face of the same cell towards
//! -x lies on x = 1, the same y and z: (p00, p10, p11) would turn towards +x, so each swaps its
//! last two corners: (1,2,3), (1,3,4), (1,3,3) and (1,2,3), (1,2,4), (1,3,4); material 6.
//! The face of the cell [0, 0, 0] towards +y (material 2): plane y = 1, axis y, b = z, c = x;
//! p00 = (0,1,0), p10 = (0,1,1) (z + 1), p01 = (1,1,0) (x + 1), p11 = (1,1,1). (p00, p10, p11):
//! (0,0,1) x (1,0,1) = (0*1 - 1*0, 1*1 - 0*1, 0) = (0,1,0): towards +y, kept; (p00, p11, p01):
//! (1,0,1) x (1,0,0) = (0*0 - 1*0, 1*1 - 1*0, 0) = (0,1,0), kept.
//! Stated whole, as every known answer is: holding the coordinates, here none (no pictures).
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    triangles::{self, Full, Triangle},
};
use mr_core::known::{Expect, Frame, Known, given};

pub fn answers() -> Vec<Known> {
    let faces: faces::Value = Arc::new(vec![
        Face { cell: [1, 2, 3], normal: [1, 0, 0], material: 5 },
        Face { cell: [1, 2, 3], normal: [-1, 0, 0], material: 6 },
    ]);
    let want: Vec<Triangle<Full>> = vec![
        Triangle { corners: [[2.0, 2.0, 3.0], [2.0, 3.0, 3.0], [2.0, 3.0, 4.0]], material: 5, parts: crate::edges::triangles::none() },
        Triangle { corners: [[2.0, 2.0, 3.0], [2.0, 3.0, 4.0], [2.0, 2.0, 4.0]], material: 5, parts: crate::edges::triangles::none() },
        Triangle { corners: [[1.0, 2.0, 3.0], [1.0, 3.0, 4.0], [1.0, 3.0, 3.0]], material: 6, parts: crate::edges::triangles::none() },
        Triangle { corners: [[1.0, 2.0, 3.0], [1.0, 2.0, 4.0], [1.0, 3.0, 4.0]], material: 6, parts: crate::edges::triangles::none() },
    ];
    let expect = Expect::asked(move |got: &triangles::Value<Full>| {
        if **got == want { vec![] } else { vec![format!("{got:?}, expected {want:?}")] }
    });
    let up: faces::Value = Arc::new(vec![Face { cell: [0, 0, 0], normal: [0, 1, 0], material: 2 }]);
    let want_up: Vec<Triangle<Full>> = vec![
        Triangle { corners: [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0]], material: 2, parts: crate::edges::triangles::none() },
        Triangle { corners: [[0.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]], material: 2, parts: crate::edges::triangles::none() },
    ];
    let expect_up = Expect::asked(move |got: &triangles::Value<Full>| {
        if **got == want_up { vec![] } else { vec![format!("{got:?}, expected {want_up:?}")] }
    });
    vec![Known {
        name: "a face towards +y of the origin cell: two triangles",
        frames: vec![Frame { inputs: vec![given(up), None, None], expect: vec![Some(expect_up)] }],
    }, Known {
        name: "a face towards +x and one towards -x of one cell: two triangles each, in order",
        frames: vec![Frame { inputs: vec![given(faces), None, None], expect: vec![Some(expect)] }],
    }]
}
