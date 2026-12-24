//! Known answers, derived by hand. The quad at [0, 0, 0] towards +y of extent [2, 3]: axis y,
//! b = z (2 cells), c = x (3 cells), on the plane y = 1; p00 = (0,1,0), p10 = (0,1,2), p01 =
//! (3,1,0), p11 = (3,1,2). (p00, p10, p11): (0,0,2) x (3,0,2) = (0, 2*3 - 0*2, 0) = (0,6,0),
//! towards +y, kept; (p00, p11, p01): (3,0,2) x (3,0,0) = (0, 2*3 - 3*0, 0) = (0,6,0), kept.
//! The quad at [1, 2, 3] towards -x of extent [1, 2]: axis x, b = y (1 cell), c = z (2 cells),
//! on the plane x = 1; p00 = (1,2,3), p10 = (1,3,3), p01 = (1,2,5), p11 = (1,3,5). Both orders
//! would turn towards +x, so each swaps its last two corners: (p00, p11, p10), (p00, p01, p11).
//! Stated whole, as every known answer is: holding the coordinates, here their value of none.
use std::sync::Arc;

use crate::edges::{
    quads::{self, Quad},
    triangles::{self, Full, Triangle},
};
use mr_core::known::{Expect, Frame, Known, given};

fn triangle(corners: [[f32; 3]; 3], material: u16) -> Triangle<Full> {
    Triangle { corners, material, parts: triangles::none() }
}

fn known(name: &'static str, quads: Vec<Quad>, want: Vec<Triangle<Full>>) -> Known {
    let expect = Expect::asked(move |got: &triangles::Value<Full>| {
        if **got == want { vec![] } else { vec![format!("{got:?}, expected {want:?}")] }
    });
    let quads: quads::Value = Arc::new(quads);
    Known { name, frames: vec![Frame { inputs: vec![given(quads)], expect: vec![Some(expect)] }] }
}

pub fn answers() -> Vec<Known> {
    let up = Quad { cell: [0, 0, 0], normal: [0, 1, 0], extent: [2, 3], material: 2 };
    let left = Quad { cell: [1, 2, 3], normal: [-1, 0, 0], extent: [1, 2], material: 6 };
    let of_up = vec![
        triangle([[0.0, 1.0, 0.0], [0.0, 1.0, 2.0], [3.0, 1.0, 2.0]], 2),
        triangle([[0.0, 1.0, 0.0], [3.0, 1.0, 2.0], [3.0, 1.0, 0.0]], 2),
    ];
    let of_left = vec![
        triangle([[1.0, 2.0, 3.0], [1.0, 3.0, 5.0], [1.0, 3.0, 3.0]], 6),
        triangle([[1.0, 2.0, 3.0], [1.0, 2.0, 5.0], [1.0, 3.0, 5.0]], 6),
    ];
    vec![
        known("a quad towards +y: two triangles", vec![up], of_up.clone()),
        known("a quad towards -x: two triangles, turned", vec![left], of_left.clone()),
        known("two quads: two triangles each, in order", vec![left, up], [of_left, of_up].concat()),
    ]
}
