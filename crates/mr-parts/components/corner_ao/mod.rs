//! Shading with sunlight, one shadow ray and the voxel corner occlusion of the face per hit
//! (subtype `light` `occluded`; Mikola Lysenko, "Ambient occlusion for Minecraft-like worlds",
//! 0fps 2013): a miss shows the sky; a hit's colour is the material's colour times the light on
//! the face's side times the share, plus the material's colour times the sun's strength times
//! n . toward where that is above 0 and a ray from the hit point towards the sun meets nothing
//! up to t = 1000. The share: the face looks into the cell F = hit cell + n; each corner (su,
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
//! there.
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{self, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Plain, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, PickParts, Ray, Read, Write};
use crate::image::Rgb;

/// How far the hit point is moved off the face, along its orientation.
const OFFSET: f32 = 1.0 / 1024.0;
/// How far a shadow ray goes.
const TMAX: f32 = 1000.0;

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
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, pics: Option<&Textures>,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>()));
    let side = l.side(n);
    let d = sun.toward;
    let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
    let origin = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * h.t + n[k] * OFFSET);
    let mut direct = 0.0;
    if facing > 0.0 && query.cast(&Ray { origin, dir: d }, TMAX).is_none() {
        direct = facing;
    }
    let share = if n != [0.0; 3] { corner_share(query, h.cell, n, origin) } else { 1.0 };
    Rgb([0, 1, 2].map(|k| c[k] * side * share + c[k] * sun.strength[k] * direct))
}

/// The same per pixel, in WGSL.
// NEW(corner_ao): code an API reads (WGSL text, or the path of the scalar function): rewrite
const WGSL: &str = concat!("
$with textures
", pictures::texel_wgsl!(), "$end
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
    let l = $any.lights(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
    let count = $count.materials;
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.materials(min(h.material - 1u, count - 1u));
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let side = lights_side(l, n);
    let s = $any.sun(0u);
    let d = vec3<f32>(s.dx, s.dy, s.dz);
    let facing = n.x * d.x + n.y * d.y + n.z * d.z;
    let r = $camera.ray(px, screen);
    let origin = r.origin + r.dir * h.t + n * (1.0 / 1024.0);
    var direct = 0.0;
    if (facing > 0.0) {
        let q = $query.cast(Ray(origin, d), 1000.0);
        if (q.material == 0u) { direct = facing; }
    }
    var share = 1.0;
    if (any(n != vec3<f32>(0.0))) { share = $self.corner_share(h, n, origin); }
$with textures
    let c = $self.texel(h.material, ray_query_side(n), vec2<f32>(h.u, h.v), vec3<f32>(m.r, m.g, m.b));
    return Rgb(c.x * side * share + c.x * s.r * direct, c.y * side * share + c.y * s.g * direct, c.z * side * share + c.z * s.b * direct);
$else
    return Rgb(m.r * side * share + m.r * s.r * direct, m.g * side * share + m.g * s.g * direct, m.b * side * share + m.b * s.b * direct);
$end
}
");

/// The node; its field: the parts its hits hold.
pub struct Node<F>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
// NEW(corner_ao): the pattern's code: rewrite, or keep where it is the same
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set>(
    _: &Node<F>,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    shade(h, &cam.ray(px, extent), list, l, ls, query, pics.map(|p| &**p))
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]);

impl<F: Set> DynNode for Node<F> {
    // NEW(corner_ao): the pattern's code: rewrite, or keep where it is the same
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    // NEW(corner_ao): the pattern's code: rewrite, or keep where it is the same
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let l: Lights = *io.input::<Lights>(3);
        let ls: &lights::Value = io.input(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let pics = mr_core::holds::<F, Textured>().then(|| &**io.input::<pictures::Value>(7));
        let (extent, rows) = (io.extent, io.rows);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), list, &l, ls, &*query, pics));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, PhantomData))
    }
}

// NEW(corner_ao): the component's ports, knobs, functions and facts: state this technique's (cases, regions, knobs, apis)
pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits")
                .reads(ray_query::ORIENTATION)
                .reads_with(ray_query::PLACE, pictures::TEXTURES),
            camera_data::port("view"),
            crate::edges::the_world::port("materials").reads("materials.colours"),
            sky::lit::port("sky"),
            crate::edges::the_world::port("lights").reads("lighting.lights").code("wgsl", lights::WGSL),
            camera::port("camera"),
            ray_query::port("query"),
            crate::edges::the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
                Read::Input { input: 4, how: Access::AtAny },
                Read::Input { input: 5, how: Access::Calls },
                Read::Input { input: 6, how: Access::Calls },
                Read::Input { input: 7, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures])),
        ],
        meta: &[("is", "technique"), ("light", "occluded")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The material's colour times the side's light times the voxel corner occlusion of the face (lossy: not the reference's occlusion rays), plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Full, Rules, nearest_cell_in};

    /// A query over a list of solid cells (material 1), by the reference's walk.
    struct Cells(Vec<([i32; 3], u16)>);

    impl RayQuery<Plain> for Cells {
        fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
            nearest_cell_in::<Plain>(&self.0, ray, tmax, Rules::default())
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
        let hit = nearest_cell_in::<Full>(&q.0, &ray, 1000.0, Rules::default()).unwrap();
        let list = [materials::Material { colour: [0.5, 0.25, 1.0] }];
        let l = Lights { sky: [0.1; 3], sides: [0.5; 6] };
        let sun = Sunlight { toward: [0.0, 1.0, 0.0], strength: [1.0, 1.0, 1.0] };
        let got = shade(&hit, &ray, &list, &l, ls, &q, None);
        assert_eq!(got, Rgb([0.5 * 0.5 + 0.5, 0.25 * 0.5 + 0.25, 0.5 + 1.0]));
    }
}
