//! Faces made into triangles: two for each face, in the faces' order (face `i` gives triangles
//! `2i` and `2i + 1`), their corners the corners of the face's square (the cell's corners),
//! wound so that [`triangles::orientation`] of either gives the face's normal; the face's
//! material kept. Scalar only: the triangles go into a list in the faces' order, which WGSL here
//! (items emitting in no order) cannot keep.
use crate::edges::{
    faces::{self, Face},
    the_world::materials::{self, pictures::{self, Shown}},
    ray_query,
    triangles::{self, Triangle},
};
use crate::side::side;
use mr_core::{Ray, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The two triangles of `face`: its square's, one cell each way ([`triangles::rectangle`]).
#[inline]
fn triangles_of(face: &Face) -> [Triangle; 2] {
    triangles::rectangle(face.cell, face.normal, [1, 1], face.material)
}

/// The coordinates of `t`, one of the triangles of `face` ([`triangles_of`]): each corner's place
/// on the face ([`ray_query::place`], the same as a hit there) taken by the face's mapping in
/// `shown` to its texture's coordinates ([`Shown::corner`]) and into its rectangle (`at +
/// coordinates * size`, in texels, the sum in `f64`; with fractional coordinates past the picture's
/// edge, past its rectangle's); none where the face has no mapping.
fn coordinates(face: &Face, t: &Triangle, shown: Shown) -> Option<[[f32; 2]; 3]> {
    let n = face.normal.map(f32::from);
    let mut out = [[0.0; 2]; 3];
    for (o, &p) in out.iter_mut().zip(&t.corners) {
        let place = ray_query::place(&Ray { origin: p, dir: [0.0; 3] }, 0.0, face.cell, n);
        let (at, r) = shown.corner(face.material, side(n), place)?;
        *o = [0, 1].map(|i| (f64::from(at[i]) * f64::from(r.size[i]) + f64::from(r.at[i])) as f32);
    }
    Some(out)
}

/// The triangles of the faces, as the node's own `call` and scalar code built together alike.
#[inline]
pub fn triangles(set: &faces::Value) -> Vec<Triangle> {
    set.iter().flat_map(triangles_of).collect()
}

/// `held`: the parts its triangles hold; `textured`: made with textures (the input `pictures`);
/// `fractional`: with fractional coordinates.
struct Node {
    held: u32,
    textured: bool,
    fractional: bool,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: faces::Value = io.input::<faces::Value>(0).clone();
        let pics = if self.textured { io.input::<pictures::Value>(1).clone() } else { Default::default() };
        triangles::give(io, 0, self.held, triangles(&set), |k, t| coordinates(&set[k / 2], t, Shown::of(&pics, self.fractional)));
    }
}

pub type Is<'s> = crate::nodes::faces_triangles::FacesTriangles<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            faces::port("faces"),
            materials::pictures_port(),
            crate::edges::camera_data::port("view"),
        ],
        outputs: vec![triangles::port("triangles").gives(triangles::COORDINATES)],
        functions: vec![FnDecl {
            // The view is read for the features it requests alone, when the node is made: no
            // function reads it, so a view that changes runs nothing again.
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("triangles", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "Two triangles to each face, wound to face as it does.",
            mr_core::node_maker(|k| {
                let (textured, fractional) = (k.with(pictures::TEXTURES.name), k.with(pictures::FRACTIONAL_COORDINATES.name));
                Box::new(Node { held: triangles::held_out(k, 0), textured, fractional })
            }),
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

    /// A planted map of six rectangles, one per side of material 2, each side's picture lying
    /// another way: every face's triangles hold at their corners the corners of their face's
    /// rectangle, each where a hit at that corner would read it; a material without a mapping
    /// holds none.
    #[test]
    fn a_mesh_from_faces_holds_its_faces_rectangles_at_its_corners() {
        use crate::edges::the_world::materials::pictures::{Face as Mapping, Picture, Rect, SQUARE, Textures, turned};
        let rect = |s: u32| Rect { at: [10 * s, s], size: [4 + s, 8] };
        let mapping = |s: u32| Mapping::of(s, SQUARE.map(|p| turned(s + 1, p)));
        let textures = Textures {
            map: Picture { size: [64, 16], texels: vec![[0.0; 3]; 64 * 16] },
            rects: (0..6).map(rect).collect(),
            faces: vec![[None; 6], std::array::from_fn(|s| Some(mapping(s as u32)))],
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
                for t in triangles_of(&f) {
                    for (p, uv) in t.corners.iter().zip(coordinates(&f, &t, textures.whole()).unwrap()) {
                        assert!([lo[0], hi[0]].contains(&uv[0]) && [lo[1], hi[1]].contains(&uv[1]), "{f:?} {p:?} {uv:?}");
                        let at = ray_query::place(&Ray { origin: *p, dir: [0.0; 3] }, 0.0, f.cell, normal.map(f32::from));
                        let at = turned(s + 1, at);
                        assert_eq!(uv, [lo[0] + at[0] * r.size[0] as f32, lo[1] + at[1] * r.size[1] as f32]);
                        seen.push(uv.map(f32::to_bits));
                    }
                }
                seen.sort();
                seen.dedup();
                assert_eq!(seen.len(), 4, "the four corners of the rectangle: {f:?}");
                let none = Face { material: 1, ..f };
                assert_eq!(coordinates(&none, &triangles_of(&none)[0], textures.whole()), None);
            }
        }
    }

    /// With fractional coordinates a face whose corners lie as a trapezoid shows the same as its
    /// mesh, on every side: at places across it the coordinates its two triangles bring there by
    /// the weights of the point met are the face's own; its corners are held as stated, also past
    /// the picture's edge.
    #[test]
    fn a_trapezoid_face_shows_what_its_mesh_does() {
        use crate::edges::the_world::materials::pictures::{Face as Mapping, Picture, Rect, SQUARE, Textures};
        let corners = [[0.1, 0.0], [1.0, 0.2], [0.6, 0.9], [0.3, 1.0]];
        let mapped = |corners| Some(Mapping::of(0, corners));
        let textures = Textures {
            map: Picture { size: [16, 16], texels: vec![[0.0; 3]; 256] },
            rects: vec![Rect { at: [3, 5], size: [8, 4] }],
            faces: vec![[mapped(corners); 6], [mapped(SQUARE.map(|c| c.map(|x| 2.0 * x))); 6]],
            data: vec![],
        };
        let shown = Shown::of(&textures, true);
        let mut met = 0;
        for (s, mapping) in textures.faces[0].iter().enumerate() {
            let (axis, up) = (s / 2, s % 2 == 0);
            let mut normal = [0i8; 3];
            normal[axis] = if up { 1 } else { -1 };
            let f = Face { cell: [2, -3, 5], normal, material: 1 };
            let n = normal.map(f32::from);
            for (i, j) in (0..64).map(|k| (k % 8, k / 8)) {
                let mut origin = f.cell.map(|c| c as f32);
                origin[axis] += if up { 3.0 } else { -2.0 };
                origin[(axis + 1) % 3] += (i as f32 + 0.4) / 8.0;
                origin[(axis + 2) % 3] += (j as f32 + 0.7) / 8.0;
                let ray = Ray { origin, dir: n.map(|c| -c) };
                let place = ray_query::place(&ray, 2.0, f.cell, n);
                let want = shown.coordinates(&mapping.unwrap(), s, place);
                let want = [3.0 + 8.0 * want[0], 5.0 + 4.0 * want[1]];
                for t in triangles_of(&f) {
                    let w = triangles::weights(t.corners, ray.origin, ray.dir);
                    if w[0] < 0.0 || w[1] < 0.0 || w[0] + w[1] > 1.0 {
                        continue;
                    }
                    let got = triangles::mapped(coordinates(&f, &t, shown).unwrap(), w);
                    assert!((0..2).all(|i| (got[i] - want[i]).abs() < 1e-4), "side {s} at {place:?}: {got:?}, the face {want:?}");
                    met += 1;
                }
            }
            let past = Face { material: 2, ..f };
            let held = triangles_of(&past).map(|t| coordinates(&past, &t, shown).unwrap());
            let holds = |corner| held.as_flattened().contains(&corner);
            assert!(holds([19.0, 13.0]) && holds([3.0, 5.0]), "side {s}: {held:?}");
        }
        assert_eq!(met, 6 * 64, "each place lies in one triangle");
    }
}
