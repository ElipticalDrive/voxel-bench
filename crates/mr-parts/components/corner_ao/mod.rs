//! How open the sky is by the voxel corner occlusion of the face a point lies off (Mikola Lysenko,
//! "Ambient occlusion for Minecraft-like worlds", 0fps 2013). The face looks into the cell F = the
//! cell behind it + n; each corner (su, sv) of the face (u, v the other two axes in increasing
//! order) is darkened by the solid cells F + su e_u, F + sv e_v (s1, s2) and F + su e_u + sv e_v
//! (c): ao = 0 where both s1 and s2, else (3 - s1 - s2 - c) / 3; the four values interpolated
//! bilinearly at the point's place on the face. The cell behind the face holds the point half a
//! cell back against the orientation. A cell is solid where the query, cast from its centre along n
//! to 0.25, hits it. A surface with no orientation is unoccluded. Lossy by design (lossy: the
//! reference's occlusion rays estimate another thing).

use crate::edges::{
    ray_query::{Finds, Plain, RayQuery},
    sky_openness::{self, Openness},
};
use crate::nodes::sky_opennesses;
use mr_core::{Component, DynNode, Io, Ray};

/// Whether cell `c` is solid, asked of the query from its centre along the orientation `n`.
fn solid<Q: Finds>(query: &Q, c: [i32; 3], n: [f32; 3]) -> bool {
    RayQuery::<Plain>::cast(query, &Ray { origin: c.map(|x| x as f32 + 0.5), dir: n }, 0.25).is_some()
}

/// The occlusion share of the face of `cell` looking along `n`, at the point `p`: the
/// four corners' values (0 to 1) interpolated bilinearly.
fn corner_share<Q: Finds>(query: &Q, cell: [i32; 3], n: [f32; 3], p: [f32; 3]) -> f32 {
    let mut axis = 0;
    for a in 1..3 {
        if n[a].abs() > n[axis].abs() {
            axis = a;
        }
    }
    let (u, v) = (usize::from(axis == 0), 2 - usize::from(axis == 2));
    let f = n.map(|x| x.round() as i32);
    let f = [0, 1, 2].map(|k| cell[k] + f[k]);
    let at = |su: i32, sv: i32| {
        let mut c = f;
        c[u] += su;
        c[v] += sv;
        c
    };
    let (fu, fv) = ((p[u] - cell[u] as f32).clamp(0.0, 1.0), (p[v] - cell[v] as f32).clamp(0.0, 1.0));
    let corner = |su: i32, sv: i32| {
        let (s1, s2) = (solid(query, at(su, 0), n), solid(query, at(0, sv), n));
        if s1 && s2 {
            return 0.0;
        }
        let c = solid(query, at(su, sv), n);
        (3 - i32::from(s1) - i32::from(s2) - i32::from(c)) as f32 / 3.0
    };
    let (m, p) = ((1.0 - fu), fu);
    (1.0 - fv) * (m * corner(-1, -1) + p * corner(1, -1)) + fv * (m * corner(-1, 1) + p * corner(1, 1))
}

/// The cell behind the face oriented `n` the point `p` lies off.
fn behind(p: [f32; 3], n: [f32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|k| (p[k] - 0.5 * n[k]).floor() as i32)
}

/// The same in WGSL.
const WGSL: &str = "
fn $self.solid(c: vec3<i32>, n: vec3<f32>) -> bool {
    let q = $query.cast(Ray(vec3<f32>(c) + vec3<f32>(0.5), n), 0.25);
    return q.material != 0u;
}
fn $self.corner(f: vec3<i32>, n: vec3<f32>, u: u32, v: u32, su: i32, sv: i32) -> f32 {
    var cu = vec3<i32>(0);
    var cv = vec3<i32>(0);
    cu[u] = su;
    cv[v] = sv;
    let s1 = $self.solid(f + cu, n);
    let s2 = $self.solid(f + cv, n);
    if (s1 && s2) { return 0.0; }
    let c = $self.solid(f + cu + cv, n);
    return f32(3 - i32(s1) - i32(s2) - i32(c)) / 3.0;
}
fn $self.openness.open(p: vec3<f32>, n: vec3<f32>, px: vec2<u32>) -> f32 {
    if (all(n == vec3<f32>(0.0))) { return 1.0; }
    let a = abs(n);
    var axis = 0;
    if (a.y > a.x) { axis = 1; }
    if (a.z > a[axis]) { axis = 2; }
    var u = 0u;
    if (axis == 0) { u = 1u; }
    var v = 2u;
    if (axis == 2) { v = 1u; }
    let cell = vec3<i32>(floor(p - 0.5 * n));
    let f = cell + vec3<i32>(round(n));
    let fu = clamp(p[u] - f32(cell[u]), 0.0, 1.0);
    let fv = clamp(p[v] - f32(cell[v]), 0.0, 1.0);
    let lo = (1.0 - fv) * ((1.0 - fu) * $self.corner(f, n, u, v, -1, -1) + fu * $self.corner(f, n, u, v, 1, -1));
    let hi = fv * ((1.0 - fu) * $self.corner(f, n, u, v, -1, 1) + fu * $self.corner(f, n, u, v, 1, 1));
    return lo + hi;
}
";

pub struct Node;

/// Its openness, asked at any point.
pub struct Corners<Q>(Q);

impl<Q: Finds> Openness for Corners<Q> {
    #[inline]
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] { 1.0 } else { corner_share(&self.0, behind(p, n), n, p) }
    }
}

/// Its openness, for scalar code built together (the query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn openness<Q: Finds>(_: &Node, query: Q) -> Corners<Q> {
    Corners(query)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        sky_opennesses::run(io, 0, |q| openness(self, q));
    }
}

pub type Is<'s> = crate::nodes::sky_opennesses::SkyOpennesses<'s>;

pub fn component() -> Component {
    Component {
        inputs: sky_opennesses::ports(),
        outputs: vec![sky_openness::port("openness")],
        functions: vec![sky_opennesses::function(vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{openness}"))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The voxel corner occlusion of the face a point lies off (lossy: not the reference's occlusion rays).",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Hit, Members, Rules, nearest_cell_in};

    /// A query over a list of solid cells (material 1), by the reference's walk.
    struct Cells(Vec<([i32; 3], u16)>);

    impl Finds for Cells {
        fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
            nearest_cell_in(&self.0, ray, tmax, Rules::default(), none)
        }
    }

    fn cells(list: &[[i32; 3]]) -> Cells {
        Cells(list.iter().map(|&c| (c, 1)).collect())
    }

    /// The share over the floor cell [0, 0, 0] (looking along +y) at (fu, fv) of its face.
    fn floor_share(q: &Cells, fu: f32, fv: f32) -> f32 {
        corner_share(q, [0, 0, 0], [0.0, 1.0, 0.0], [fu, 1.0, fv])
    }

    #[test]
    fn nothing_around_is_free() {
        let q = cells(&[[0, 0, 0]]);
        assert!(solid(&q, [0, 0, 0], [0.0, 1.0, 0.0]));
        assert!(!solid(&q, [0, 1, 0], [0.0, 1.0, 0.0]));
        for (fu, fv) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.3, 0.9)] {
            assert_eq!(floor_share(&q, fu, fv), 1.0);
        }
    }

    #[test]
    fn two_neighbours_close_a_corner() {
        let q = cells(&[[0, 0, 0], [1, 1, 0], [0, 1, 1]]);
        assert_eq!(floor_share(&q, 1.0, 1.0), 0.0);
        assert_eq!(floor_share(&q, 0.0, 0.0), 1.0);
    }

    #[test]
    fn one_neighbour_darkens_its_side() {
        let q = cells(&[[0, 0, 0], [1, 1, 0]]);
        // u = x, v = z: corners (+1, *) are 2/3 each.
        for fv in [0.0, 0.5, 1.0] {
            assert!((floor_share(&q, 1.0, fv) - 2.0 / 3.0).abs() < 1e-6);
        }
        assert_eq!(floor_share(&q, 0.0, 0.5), 1.0);
    }

    /// The cell is found from the point off its face, whichever way the face looks, also where the
    /// point's place along the orientation is rounded to either side of the face.
    #[test]
    fn the_cell_is_the_one_behind_the_face() {
        let off = 1.0 / 1024.0;
        for (p, n, cell) in [
            ([0.5, 1.0 + off, 0.5], [0.0, 1.0, 0.0], [0, 0, 0]),
            ([0.5, 0.99999 + off, 0.5], [0.0, 1.0, 0.0], [0, 0, 0]),
            ([-0.5, -3.0 - off, 7.25], [0.0, -1.0, 0.0], [-1, -3, 7]),
            ([-0.5, -2.99999 - off, 7.25], [0.0, -1.0, 0.0], [-1, -3, 7]),
            ([4.0 - off, 2.5, -0.25], [-1.0, 0.0, 0.0], [4, 2, -1]),
        ] {
            assert_eq!(behind(p, n), cell, "{p:?} facing {n:?}");
        }
    }
}
