//! Shading with sunlight, one shadow ray and the voxel corner occlusion of the face per hit
//! (with the feature `occlusion`; Mikola Lysenko, "Ambient occlusion for Minecraft-like worlds",
//! 0fps 2013): a miss shows the sky; a hit's colour is the material's colour times the light on
//! the face's side times the share, plus per light the material's colour times its strength
//! times n . toward where that is above 0 and a ray from the hit point towards it meets nothing
//! before it (`sky::sun::lit`). The share: the face looks into the cell F = hit cell + n; each corner (su,
//! sv) of the face (u, v the other two axes in increasing order) is darkened by the solid cells
//! F + su e_u, F + sv e_v (s1, s2) and F + su e_u + sv e_v (c): ao = 0 where both s1 and s2,
//! else (3 - s1 - s2 - c) / 3; the four values interpolated bilinearly at the hit point's
//! place on the face. A cell is solid where the query, cast from its centre along n to 0.25,
//! hits it. A hit with no orientation has share 1. The hit point: the camera's ray at the hit's
//! `t`, plus the orientation times 1/1024. Lossy by design (lossy: the reference's eight
//! occlusion rays estimate another thing). Scalar by its node object and built together by its
//! element function (per holding of its hits and of its query); WGSL calling the query as
//! primary rays do. With the feature `textures` (pictures fed on the port `pictures`): the
//! material's colour is the texel at the place on the side hit where its material has a picture
//! there. Without the feature `occlusion` the share is 1 and no cell is asked of.

use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials,
    ray_query::{self, Hit, Orientation, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Members, Component, DynNode, Io, Ray};
use crate::featured::OCCLUSION;
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs, Occluded};

/// Whether cell `c` is solid, asked of the query from its centre along the orientation `n`.
fn solid<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, c: [i32; 3], n: [f32; 3]) -> bool {
    query.cast(&Ray { origin: c.map(|x| x as f32 + 0.5), dir: n }, 0.25).is_some()
}

/// The occlusion share of the face of `cell` looking along `n`, at the hit point `p`: the
/// four corners' values (0 to 1) interpolated bilinearly.
fn corner_share<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, cell: [i32; 3], n: [f32; 3], p: [f32; 3]) -> f32 {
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

/// The colour of hit `h`, met along `ray`, of a query of hits holding `I` (none of its parts
/// read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], faintest: f32, query: &Q, occluded: bool, seen: materials::Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = seen.surface(h, list);
    let origin = sun::point(sun::at(ray, h.t), n);
    let share = if occluded && n != [0.0; 3] { corner_share(query, h.cell, n, origin) } else { 1.0 };
    sun::lit(c, n, l, share, ls, origin, faintest, |li, d| [sunlit_shading::shadow(query, origin, li, d); 3])
}

/// The same per pixel, in WGSL.
// NEW(corner_ao): code an API reads (WGSL text, or the path of the scalar function): rewrite
const WGSL: &str = concat!(materials::seen_wgsl!("hits"), lights::counts_wgsl!(), "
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
fn $self.corner_share(h: $type.hits, n: vec3<f32>, p: vec3<f32>) -> f32 {
    let a = abs(n);
    var axis = 0;
    if (a.y > a.x) { axis = 1; }
    if (a.z > a[axis]) { axis = 2; }
    var u = 0u;
    if (axis == 0) { u = 1u; }
    var v = 2u;
    if (axis == 2) { v = 1u; }
    let cell = vec3<i32>(h.cx, h.cy, h.cz);
    let f = cell + vec3<i32>(round(n));
    let fu = clamp(p[u] - f32(cell[u]), 0.0, 1.0);
    let fv = clamp(p[v] - f32(cell[v]), 0.0, 1.0);
    let lo = (1.0 - fv) * ((1.0 - fu) * $self.corner(f, n, u, v, -1, -1) + fu * $self.corner(f, n, u, v, 1, -1));
    let hi = fv * ((1.0 - fu) * $self.corner(f, n, u, v, -1, 1) + fu * $self.corner(f, n, u, v, 1, 1));
    return lo + hi;
}
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
    let l = $any.sky(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
    let count = $count.materials;
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.materials(min(h.material - 1u, count - 1u));
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let side = lights_side(l, n);
    let r = $camera.ray(px, screen);
    let origin = r.origin + r.dir * h.t + n * (1.0 / 1024.0);
    var share = 1.0;
$with occlusion
    if (any(n != vec3<f32>(0.0))) { share = $self.corner_share(h, n, origin); }
$end
$with textures
    let c = $self.surface(h, vec3<f32>(m.r, m.g, m.b));
$else
    let c = vec3<f32>(m.r, m.g, m.b);
$end
    var out = vec3<f32>(c.x * side * share, c.y * side * share, c.z * side * share);
    for (var i = 0u; i < $count.lights; i++) {
        let li = $any.lights(i);
        let d = light_toward(li, origin);
        let facing = n.x * d.x + n.y * d.y + n.z * d.z;
        if (facing > 0.0 && $self.counts(li, origin)) {
            let q = $query.cast(Ray(origin, d), light_reach(li, origin));
            if (q.material == 0u) {
                let s = light_strength(li, origin);
                out = vec3<f32>(out.x + c.x * s.x * facing, out.y + c.y * s.y * facing, out.z + c.z * s.z * facing);
            }
        }
    }
    return Rgb(out.x, out.y, out.z);
}
");

/// The node: how strong a light counts (`lights::faintest`) and the features it is made with.
pub struct Node {
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
// NEW(corner_ao): the pattern's code: rewrite, or keep where it is the same
pub fn colour<O: Members, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Members>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    f: F,
    seen: materials::Seen,
) -> Rgb {
    Rgb(shade(h, &cam.ray(px, extent), list, l, ls, node.faintest, query, f.holds::<Occluded>(), seen).0)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [occlusion: Occluded]);

impl DynNode for Node {
    // NEW(corner_ao): the pattern's code: rewrite, or keep where it is the same
    fn call(&mut self, _: usize, io: &mut Io) {
        let occluded = self.features.holds::<Occluded>();
        sunlit_shading::run(io, self.features, |_, h, ray, i: &Inputs| shade(h, ray, i.list, &i.sky, i.lights, self.faintest, i.query, occluded, i.seen));
    }
}

// NEW(corner_ao): the component's ports, knobs, functions and facts: state this technique's (cases, regions, knobs, apis)
pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports(sunlit_shading::hits(), sunlit_shading::effect(sky::lit::port("sky"), OCCLUSION)),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![sunlit_shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", "hits", "query"); []; [occlusion])),
        ],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The material's colour times the side's light times (with occlusion) the voxel corner occlusion of the face (lossy: not the reference's occlusion rays), plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| Box::new(Node { faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Full, Plain, Rules, Set, nearest_cell_in};

    /// A query over a list of solid cells (material 1), by the reference's walk.
    struct Cells(Vec<([i32; 3], u16)>);

    impl RayQuery<Plain> for Cells {
        fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
            nearest_cell_in(&self.0, ray, tmax, Rules::default(), Plain::NONE)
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

    /// A free face is shaded as the pattern does it (the colour times side plus sun term).
    #[test]
    fn a_free_face_keeps_the_plain_colour() {
        let q = cells(&[[0, 0, 0]]);
        let ray = Ray { origin: [0.5, 3.0, 0.5], dir: [0.0, -1.0, 0.0] };
        let hit = nearest_cell_in(&q.0, &ray, 1000.0, Rules::default(), Full::NONE).unwrap();
        let list = [materials::Material { colour: [0.5, 0.25, 1.0] }];
        let l = Lights { sky: [0.1; 3], sides: [0.5; 6] };
        let ls = [Light::direction([0.0, 1.0, 0.0], [1.0, 1.0, 1.0], 0.0)];
        let got = shade(&hit, &ray, &list, &l, &ls, 0.0, &q, true, materials::Seen::default());
        assert_eq!(got, Rgb([0.5 * 0.5 + 0.5, 0.25 * 0.5 + 0.25, 0.5 + 1.0]));
    }
}
