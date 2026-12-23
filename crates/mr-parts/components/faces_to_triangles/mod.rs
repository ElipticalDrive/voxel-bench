//! Faces made into triangles: two for each face, in the faces' order (face `i` gives triangles
//! `2i` and `2i + 1`), their corners the corners of the face's square (the cell's corners),
//! wound so that [`triangles::orientation`] of either gives the face's normal; the face's
//! material kept. Scalar only: the triangles go into a list in the faces' order, which WGSL here
//! (items emitting in no order) cannot keep.
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    the_world::{self, materials::pictures::{self, Textures}},
    ray_query,
    triangles::{self, Coordinates, Triangle},
};
use crate::side::side;
use mr_core::{PickParts, Ray, Set, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The two triangles of `face`: the square's corners p00, p10, p01, p11 (steps along the axes
/// after the normal's, `b` then `c`, in the cell's own order), (p00, p10, p11) and (p00, p11,
/// p01) turn from `b` to `c`, which is towards +a; a face towards -a takes the other turn.
#[inline]
fn triangles_of(face: &Face) -> [Triangle; 2] {
    let a = face.axis();
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let corner = |u: f32, v: f32| {
        let mut p = face.cell.map(|v| v as f32);
        p[a] += (face.normal[a] > 0) as i32 as f32;
        p[b] += u;
        p[c] += v;
        p
    };
    let [p00, p10, p01, p11] = [corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0)];
    let m = face.material;
    if face.normal[a] > 0 {
        [Triangle { corners: [p00, p10, p11], material: m, parts: crate::edges::triangles::none() }, Triangle { corners: [p00, p11, p01], material: m, parts: crate::edges::triangles::none() }]
    } else {
        [Triangle { corners: [p00, p11, p10], material: m, parts: crate::edges::triangles::none() }, Triangle { corners: [p00, p01, p11], material: m, parts: crate::edges::triangles::none() }]
    }
}

/// The triangles of `face` ([`triangles_of`]) holding the parts `S`: with the coordinates, each
/// corner's place on the face ([`ray_query::place`], the same as a hit there) taken into the
/// rectangle of the face's mapping in `textures` (`at + place * size`, in texels); none where
/// the face has no mapping.
fn triangles_mapped<S: Set>(face: &Face, textures: &Textures) -> [Triangle<S>; 2] {
    let n = face.normal.map(f32::from);
    let mapping = (face.material as usize).checked_sub(1).and_then(|k| textures.faces.get(k)).and_then(|f| f[side(n)]);
    triangles_of(face).map(|t| {
        let tri = Triangle { corners: t.corners, material: t.material, parts: S::NONE };
        let Some(f) = mapping else { return tri };
        tri.with::<Coordinates>(|| {
            t.corners.map(|p| {
                let at = ray_query::place(&Ray { origin: p, dir: [0.0; 3] }, 0.0, face.cell, n);
                [0, 1].map(|i| f.at[i] as f32 + at[i] * f.size[i] as f32)
            })
        })
    })
}

/// The triangles of the faces, as the node's own `call` and scalar code built together alike.
#[inline]
pub fn triangles(set: &faces::Value) -> Vec<Triangle> {
    set.iter().flat_map(triangles_of).collect()
}

/// The triangles of the faces holding the parts set in `held` ([`triangles_mapped`]).
struct Mapped<'a, 'b>(&'a faces::Value, &'a Textures, &'a mut Io<'b>);

impl PickParts for Mapped<'_, '_> {
    type Out = ();
    fn make<S: Set>(self) {
        let out: Vec<Triangle<S>> = self.0.iter().flat_map(|f| triangles_mapped::<S>(f, self.1)).collect();
        self.2.put::<triangles::Value<S>>(0, Arc::new(out));
    }
}

/// `held`: the parts its triangles hold; `textured`: made with textures (the input `pictures`).
struct Node {
    held: u32,
    textured: bool,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: faces::Value = io.input::<faces::Value>(0).clone();
        if self.held == 0 {
            io.put::<triangles::Value>(0, Arc::new(triangles(&set)));
            return;
        }
        let pics = if self.textured { io.input::<pictures::Value>(1).clone() } else { Default::default() };
        triangles::pick(self.held, Mapped(&set, &pics, io));
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            faces::port("faces"),
            the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
            crate::edges::camera_data::port("view"),
        ],
        outputs: vec![triangles::port("triangles").gives(triangles::COORDINATES)],
        functions: vec![FnDecl {
            // The view is read for the features it requests alone, when the node is made: no
            // function reads it, so a view that changes runs nothing again.
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("triangles", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "Two triangles to each face, wound to face as it does.",
            mr_core::node_maker(|k| Box::new(Node { held: triangles::held_out(k, 0), textured: k.with(crate::featured::TEXTURES.name) })),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face of every orientation: the triangles' normal by the cross product points as
    /// the face's normal, the corners are corners of the cell, the area is 1/2 each.
    #[test]
    fn the_winding_gives_the_faces_normal() {
        for axis in 0..3 {
            for sign in [1i8, -1] {
                let mut normal = [0i8; 3];
                normal[axis] = sign;
                let f = Face { cell: [2, -3, 5], normal, material: 9 };
                for t in triangles_of(&f) {
                    let [a, b, c] = t.corners.map(|p| p.map(f64::from));
                    let (u, v) = ([0, 1, 2].map(|i| b[i] - a[i]), [0, 1, 2].map(|i| c[i] - a[i]));
                    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                    assert_eq!(n, normal.map(|s| f64::from(s) * 1.0), "{f:?}");
                    assert_eq!(triangles::orientation(n, true), normal.map(f32::from));
                    assert_eq!(t.material, 9);
                }
            }
        }
    }

    /// A planted map of six rectangles, one per side of material 2: every face's triangles hold
    /// at their corners the corners of their face's rectangle, each where a hit at that corner
    /// would read it; a material without a mapping holds none; without the part the stored
    /// words are those of the triangles as declared.
    #[test]
    fn a_mesh_from_faces_holds_its_faces_rectangles_at_its_corners() {
        use crate::edges::the_world::materials::pictures::{Face as Mapping, Picture};
        use mr_core::Element;
        let rect = |s: u32| Mapping { id: s, at: [10 * s, s], size: [4 + s, 8] };
        let textures = Textures {
            map: Picture { size: [64, 16], texels: vec![[0.0; 3]; 64 * 16] },
            faces: vec![[None; 6], std::array::from_fn(|s| Some(rect(s as u32)))],
            data: vec![],
        };
        for axis in 0..3 {
            for sign in [1i8, -1] {
                let mut normal = [0i8; 3];
                normal[axis] = sign;
                let s = side(normal.map(f32::from)) as u32;
                let f = Face { cell: [2, -3, 5], normal, material: 2 };
                let r = rect(s);
                let (lo, hi) = (r.at.map(|v| v as f32), [r.at[0] + r.size[0], r.at[1] + r.size[1]].map(|v| v as f32));
                let mut seen = vec![];
                for (t, plain) in triangles_mapped::<triangles::Full>(&f, &textures).iter().zip(triangles_of(&f)) {
                    assert_eq!((t.corners, t.material), (plain.corners, plain.material));
                    for (p, uv) in t.corners.iter().zip(t.part::<Coordinates>()) {
                        assert!([lo[0], hi[0]].contains(&uv[0]) && [lo[1], hi[1]].contains(&uv[1]), "{f:?} {p:?} {uv:?}");
                        let at = ray_query::place(&Ray { origin: *p, dir: [0.0; 3] }, 0.0, f.cell, normal.map(f32::from));
                        assert_eq!(uv, [lo[0] + at[0] * r.size[0] as f32, lo[1] + at[1] * r.size[1] as f32]);
                        seen.push(uv.map(f32::to_bits));
                    }
                    let mut words = vec![];
                    t.write(&mut words);
                    let mut plain_words = vec![];
                    plain.write(&mut plain_words);
                    assert_eq!(words[..10], plain_words[..], "the part follows the words as declared");
                    assert_eq!(words.len(), 16);
                }
                seen.sort();
                seen.dedup();
                assert_eq!(seen.len(), 4, "the four corners of the rectangle: {f:?}");
                let none = Face { material: 1, ..f };
                for t in triangles_mapped::<triangles::Full>(&none, &textures) {
                    assert_eq!(t.part::<Coordinates>(), [[0.0; 2]; 3]);
                }
                for t in triangles_mapped::<triangles::Plain>(&f, &textures) {
                    let mut words = vec![];
                    t.write(&mut words);
                    let mut plain_words = vec![];
                    triangles_of(&f)[0].write(&mut plain_words);
                    assert_eq!(words.len(), plain_words.len());
                }
            }
        }
    }
}
