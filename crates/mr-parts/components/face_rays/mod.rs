//! The reference of faces seen through a camera: each pixel's camera ray met with every face
//! of the set from its front, up to `view_reach` along it; the nearest kept; a miss where none is met.
//! Of faces met at equal t (the corner case `tie`, a nearest-wins scatter's): knob `tie` 0 the
//! first by the faces' shared order ([`faces::tie_key`]), 1 the first in the set as given, 2 the
//! last; free mode `any`, each by `rank` in the order of the set.
//! Of a ray that without rounding ([`Camera::exact`]) meets an edge of faces exactly (the corner
//! case `edge`): knob `edge` 0 the side the ray falls on as it is cast (rounded); free mode
//! `any`, by rank that and then what a ray sees that passes the edge on each side of it: the
//! face there, or past an outer edge what lies behind. A ray beside an edge, however little, is no
//! such ray.
mod known;

use crate::edges::{
    camera_data,
    camera::{self, Camera, exact::Through},
    faces::{self, Face},
    field,
    ray_query::{self, Hit, Members, laid},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

pub struct Node {
    tmax: f32,
    /// How a tie is decided: 0 by the shared order, 1 the first given, 2 the last given, else
    /// free: the answer of the rank.
    tie: u8,
    /// Whether a ray meeting an edge exactly is answered on any side of it, else as it is cast.
    any_side: bool,
    rank: usize,
    /// The parts its hits hold.
    held: u32,
}

/// The modes of the knob `tie`.
const TIE: &[mr_core::Mode] = &[mr_core::Mode { value: 0.0, name: "ordered" }, mr_core::Mode { value: 1.0, name: "first" }, mr_core::Mode { value: 2.0, name: "last" }];

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam = io.input::<camera::Value>(0).clone();
        let set = io.input::<faces::Value>(1).clone();
        laid::run(io, self.held, |px, screen, held| hits(self, px, screen, &*cam, &set, (held, held)));
    }
}

/// The nearest of the faces `met`, each with its t: what the knob `tie` says of those equally near,
/// all of them where it is free, none where none is met.
fn nearest<'f>(tie: u8, met: impl Iterator<Item = (f32, &'f Face)>) -> Vec<(f32, &'f Face)> {
    let mut near: Vec<(f32, &Face)> = vec![];
    for (t, f) in met {
        match near.first() {
            Some(&(nt, _)) if t > nt => continue,
            Some(&(nt, nf)) if t == nt => match tie {
                0 if faces::tie_key(f) < faces::tie_key(nf) => near.clear(),
                0 | 1 => continue,
                2 => near.clear(),
                _ => {}
            },
            _ => near.clear(),
        }
        near.push((t, f));
    }
    near
}

/// A side of an edge a ray meets exactly: for each two axes (x and y, y and z, z and x) the sign
/// of `d_a e_b - d_b e_a`, of the ray's direction `d` turned by a little `e`.
type Side = [i8; 3];

/// The sides a ray as `through` can fall on: all signs but those no `e` gives, the three products,
/// each times the direction along the third axis, adding up to 0.
fn sides(through: &Through) -> impl Iterator<Item = Side> {
    let third = [2, 0, 1].map(|a| through.sign(a));
    let all = (0..8).map(|k| [0, 1, 2].map(|i| if k >> i & 1 == 0 { 1 } else { -1 }));
    all.filter(move |s: &Side| {
        let along = |sign| (0..3).any(|i| s[i] * third[i] == sign);
        third.iter().filter(|&&d| d != 0).count() < 2 || along(1) && along(-1)
    })
}

/// Whether a ray that is `through` without rounding passes `f` a cell or more beside it: it meets
/// it neither rounded nor on an edge, which is known of most faces at once.
#[inline]
fn passes(f: &Face, through: &Through) -> bool {
    let a = f.axis();
    let plane = f.cell[a] + i32::from(f.normal[a] > 0);
    [(a + 1) % 3, (a + 2) % 3].into_iter().any(|b| (through.about((a, plane), b) - f64::from(f.cell[b]) - 0.5).abs() > 1.5)
}

/// Of a ray that is `through` without rounding and meets an edge of `f` exactly, from its front:
/// the side it has to fall on to meet `f` (0: either). `None` where it meets no edge of `f`.
fn grazed(f: &Face, through: &Through, ray: &Ray) -> Option<Side> {
    let a = f.axis();
    let front = f.normal[a] > 0;
    if through.sign(a) as i32 * f.normal[a] as i32 >= 0 {
        return None;
    }
    let plane = f.cell[a] + i32::from(front);
    let mut needs = None;
    for b in [(a + 1) % 3, (a + 2) % 3] {
        let edges = [(f.cell[b], 1), (f.cell[b] + 1, -1)];
        if let Some((_, inwards)) = edges.into_iter().find(|&(q, _)| through.meets_line((a, plane), (b, q))) {
            // Where the turned ray meets the plane lies further along `b` by the sign of the
            // product over `d_a`; the products are held of the axes in turn, those of the others
            // with the opposite sign.
            let turn = if b == (a + 1) % 3 { (a, 1) } else { (b, -1) };
            needs.get_or_insert([0; 3])[turn.0] = inwards * through.sign(a) * turn.1;
            continue;
        }
        // Not on an edge along `b`: as the ray cast finds it.
        let from = |at: i32, k: usize| at as f32 - ray.origin[k];
        if !crate::probe::within(from(plane, a), ray.dir[a], from(f.cell[b], b), from(f.cell[b] + 1, b), ray.dir[b]) {
            return None;
        }
    }
    needs
}

/// The nearest face along pixel `px`'s ray, for scalar code built together (the camera
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized>(
    node: &Node,
    px: [u32; 2],
    screen: [u32; 2],
    cam: &C,
    set: &faces::Value,
    (_, gives): (I, O),
) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let hit = |&(t, f): &(f32, &Face)| Hit::of(gives, t, f.cell, f.material).orientation(|| f.normal.map(f32::from)).placed(&ray);
    let mut answers = vec![];
    let mut allow = |near: Vec<(f32, &Face)>| ray_query::allow_all(&mut answers, &near.iter().map(hit).collect::<Vec<_>>());
    let cast = |f: &Face| faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= node.tmax);
    let Some(through) = cam.exact(px, screen).filter(|_| node.any_side) else {
        allow(nearest(node.tie, set.iter().filter_map(|f| Some((cast(f)?, f)))));
        return ray_query::ranked(&answers, node.rank).flatten().unwrap_or(Hit::miss(gives));
    };
    // The faces met as cast, and those some side meets, each with its t and the side it is met
    // from (0: any).
    let (mut own, mut meets, mut edge) = (vec![], vec![], false);
    for f in set.iter().filter(|f| !passes(f, &through)) {
        let t = cast(f);
        own.extend(t.map(|t| (t, f)));
        if let Some(needs) = grazed(f, &through, &ray) {
            let a = f.axis();
            let t = ((f.cell[a] + i32::from(f.normal[a] > 0)) as f32 - ray.origin[a]) / ray.dir[a];
            if (0.0..=node.tmax).contains(&t) {
                meets.push((t, f, needs));
                edge = true;
            }
        } else {
            meets.extend(t.map(|t| (t, f, [0; 3])));
        }
    }
    allow(nearest(node.tie, own.into_iter()));
    for side in sides(&through).filter(|_| edge) {
        let falls = |needs: &Side| (0..3).all(|k| needs[k] == 0 || needs[k] == side[k]);
        allow(nearest(node.tie, meets.iter().filter(|m| falls(&m.2)).map(|m| (m.0, m.1))));
    }
    ray_query::ranked(&answers, node.rank).flatten().unwrap_or(Hit::miss(gives))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &faces::Value) -> Hit<O>; sets);

pub type Is<'s> = crate::nodes::face_hits::FaceHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        knobs: vec![
            mr_core::KnobDecl { name: "tie", default: Some(0.0), doc: "of faces met at equal t: 0 by the shared order, 1 the first given, 2 the last given, 3 any (the one of `rank`)", modes: TIE, ..Default::default() },
            mr_core::KnobDecl {
                name: "edge",
                default: Some(0.0),
                doc: "of a ray meeting an edge of faces exactly: 0 the side it falls on as cast, 1 any side (the one of `rank`)",
                modes: &[mr_core::Mode { value: 0.0, name: "cast" }],
                ..Default::default()
            },
            ray_query::rank_knob(),
        ],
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
            decides: vec![
                mr_core::Case { knob: "tie", any: ray_query::any(3.0), made: &[camera::BETWEEN, camera_data::ODD] },
                // Met by the values made for `tie`: those cameras send rays along edges too.
                mr_core::Case { knob: "edge", any: ray_query::any(1.0), ..Default::default() },
            ],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest front face along each pixel's camera ray.",
            mr_core::node_maker(|k| {
                let (tie, any_side) = (k.get("tie") as u8, k.get("edge") > 0.0);
                Box::new(Node { tmax: camera_data::far(k), tie, any_side, rank: k.get("rank") as usize, held: ray_query::held_out(k, 0) })
            }),
        )
    }
}
