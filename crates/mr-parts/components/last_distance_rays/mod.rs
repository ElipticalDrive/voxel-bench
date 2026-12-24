//! Primary rays begun near where something is known to be met: each pixel's ray starts `back`
//! before the distance a hint holds for the pixel, passing over the empty space before it. The
//! hint is hits of the same view, bound where a graph has some: over a late edge the node's own
//! of the frame before (on the first frame, and after the grid changes size, all misses). Where
//! no hint is bound, it holds a miss, nothing is met from there on, or the ray would start inside
//! a thing or on its surface (met at once), the whole ray is cast: a hint that wrong costs time,
//! never a hit without an orientation the whole ray's has.
//!
//! Lossy by design: a surface nearer than the hint's distance less `back` that the hint does not
//! hold (it came into view since, or the view moved) is missed, whatever lies behind it given,
//! unless the ray would start inside it. A larger `back` misses less and passes over less. Elsewhere the distance is rounded once more, being
//! the sum of where the ray starts and how far it goes from there (at most 3 rounding steps off in
//! the unit test's made worlds). Scalar only.
use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field,
    ray_query::{self, Exit, Finds, Hit, Members, Plain, Set, laid},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

pub struct Node {
    tmax: f32,
    back: f32,
    /// The parts its hits hold.
    held: u32,
}

/// `hits` per pixel, for scalar code built together (camera and query compiled in where the
/// build gives them as their providers' own values) and its node's own `call` alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized, Q: Finds + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
    hint: Option<&Hit<Plain>>,
    (asks, gives): (I, O),
) -> Hit<O> {
    let ray = cam.ray(px, extent);
    // Where the ray starts, if past its origin and before its end.
    let start = hint.filter(|h| h.material != 0).map(|h| h.t - node.back).filter(|&s| s > 0.0 && s < node.tmax);
    let met = start.and_then(|s| {
        let origin = [0, 1, 2].map(|a| ray.origin[a] + ray.dir[a] * s);
        let h = query.find(&Ray { origin, dir: ray.dir }, node.tmax - s, asks).filter(|h| h.t > 0.0)?;
        // Its distances counted from the ray's own origin; an exit before the hit is one the
        // query does not give (its value of none), left so.
        let exit = h.part::<Exit>();
        Some(Hit { t: s + h.t, ..h }.with::<Exit>(|| if exit < h.t { exit } else { s + exit }))
    });
    match met {
        Some(h) => h.kept_in(gives).placed(&ray),
        None => ray_query::cast_placed(query, &ray, node.tmax, (asks, gives)),
    }
}
ray_query::holdings!(hits<C: Camera, Q: Finds>(node: &Node, px: [u32; 2], extent: [u32; 2],
    cam: &C, query: &Q, hint: Option<&Hit<Plain>>) -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam = io.input::<camera::Value>(0).clone();
        let query = ray_query::input(io, 1);
        let hint = io.input_if::<laid::Value>(3).cloned();
        laid::run(io, self.held, |px, screen, held| {
            let near = hint.as_ref().map(|h| h.get((px[1] * screen[0] + px[0]) as usize).kept_in(Plain::NONE));
            hits(self, px, screen, &*cam, &query, near.as_ref(), (held, held))
        });
    }
}

/// Its node type.
pub type Is<'s> = crate::nodes::query_hits::QueryHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![
            camera::port("camera"),
            ray_query::port("query"),
            camera_data::port("view"),
            field::parted::<ray_query::Hits>("hint").optional(),
        ],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").carries("query"))],
        knobs: vec![
            KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() },
            KnobDecl {
                name: "back",
                default: 1.0,
                doc: "how far before the hint's distance a ray starts, in lengths of its direction; a surface nearer than that which the hint does not hold is missed",
                range: Some((0.0, 8.0)),
                ..Default::default()
            },
        ],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtOwn },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits", "query"))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The first hit along the camera's ray through each pixel, the ray started a little before the distance a hint holds (lossy: a nearer surface the hint does not hold is missed).",
            mr_core::node_maker(|k| {
                Box::new(Node { tmax: k.get("tmax") as f32, back: k.get("back") as f32, held: ray_query::held_out(k, 0) })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::{camera::Pinhole, ray_query::Full};
    use crate::same_bits::Made;
    use mr_core::math::rounding_steps;

    const SCREEN: [u32; 2] = [24, 16];

    /// Cells, asked by the references' walk, their hits given the parts of these bits that
    /// follow (their exit).
    struct Cells(Vec<ray_query::Cell>, u32);

    impl Finds for Cells {
        fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
            ray_query::nearest_cell(&self.0, ray, tmax, none).map(|h| h.followed(ray, self.1))
        }
    }

    /// What pixel `px` holds, started `back` before `hint`.
    fn hinted(cam: &Pinhole, cells: &Cells, px: [u32; 2], back: f32, hint: Option<Hit<Full>>) -> Hit<Full> {
        let near = hint.map(|h| h.to::<Plain>());
        hits(&Node { tmax: 1000.0, back, held: 0 }, px, SCREEN, cam, cells, near.as_ref(), (Full::NONE, Full::NONE))
    }

    /// Per pixel of views of made worlds, `f` of the camera, the cells, the pixel and the hit of
    /// the whole ray.
    fn each(mut f: impl FnMut(&Pinhole, &Cells, [u32; 2], Hit<Full>)) {
        let mut made = Made::new(1);
        for _ in 0..40 {
            let cells = Cells(made.cells([-4; 3], [4; 3], 1, 6, 5), Full::BITS);
            let (eye, target) = (made.point(-14.0, 14.0), made.point(-3.0, 3.0));
            let cam = Pinhole::looking(eye, [target[0] + 0.3, target[1], target[2] + 0.1], 60.0, 0.0);
            for i in 0..SCREEN[0] * SCREEN[1] {
                let px = [i % SCREEN[0], i / SCREEN[0]];
                let whole = ray_query::cast_placed(&cells, &cam.ray(px, SCREEN), 1000.0, (Full::NONE, Full::NONE));
                f(&cam, &cells, px, whole);
            }
        }
    }

    #[test]
    fn without_a_hint_or_with_a_miss_the_whole_ray_is_cast() {
        let mut met = 0;
        each(|cam, cells, px, whole| {
            assert_eq!(hinted(cam, cells, px, 1.0, None), whole);
            assert_eq!(hinted(cam, cells, px, 1.0, Some(Hit::MISS)), whole);
            met += u32::from(whole.material != 0);
        });
        assert!(met > 1000, "{met} hits");
    }

    #[test]
    fn a_hint_of_the_same_hits_gives_them_but_for_rounding() {
        let (mut met, mut other, mut steps, mut exit) = (0, 0, 0, 0);
        each(|cam, cells, px, whole| {
            let got = hinted(cam, cells, px, 1.0, Some(whole));
            if (got.cell, got.material, got.part::<ray_query::Orientation>()) != (whole.cell, whole.material, whole.part::<ray_query::Orientation>()) {
                other += 1;
                return;
            }
            met += u32::from(whole.material != 0);
            steps = steps.max(rounding_steps(got.t, whole.t));
            exit = exit.max(rounding_steps(got.part::<Exit>(), whole.part::<Exit>()));
        });
        assert!(met > 1000 && other == 0, "{met} hits, {other} others");
        // The most seen, in rounding steps of each.
        assert_eq!((steps, exit), (3, 6));
    }

    /// A wall at z = 20 seen before, a nearer one since that holds the point the ray would start
    /// at: met from outside, as by the whole ray.
    #[test]
    fn a_start_inside_a_thing_casts_the_whole_ray() {
        let wall = |z: i32, m: u16| (-20..20).flat_map(move |y| (-20..20).map(move |x| ([x, y, z], m)));
        let cam = Pinhole::looking([0.5, 0.5, 0.0], [0.5, 0.5, 1.0], 40.0, 0.0);
        let (before, now) = (Cells(wall(20, 1).collect(), Full::BITS), Cells(wall(19, 2).chain(wall(20, 1)).collect(), Full::BITS));
        for i in 0..SCREEN[0] * SCREEN[1] {
            let px = [i % SCREEN[0], i / SCREEN[0]];
            // Half a length into the nearer wall.
            let got = hinted(&cam, &now, px, 0.5, Some(hinted(&cam, &before, px, 0.5, None)));
            assert_eq!(got, hinted(&cam, &now, px, 0.5, None));
            assert_eq!((got.material, got.part::<ray_query::Orientation>()), (2, [0.0, 0.0, -1.0]));
        }
    }

    /// A wall at z = 20 seen before; since, one at z = 5.
    #[test]
    fn a_new_surface_before_the_start_is_missed() {
        let wall = |z: i32, m: u16| (-20..20).flat_map(move |y| (-20..20).map(move |x| ([x, y, z], m)));
        let cam = Pinhole::looking([0.5, 0.5, 0.0], [0.5, 0.5, 1.0], 40.0, 0.0);
        let (before, now) = (Cells(wall(20, 1).collect(), 0), Cells(wall(5, 2).chain(wall(20, 1)).collect(), 0));
        let px = [12, 8];
        let hint = hinted(&cam, &before, px, 1.0, None);
        assert!(hint.material == 1 && hint.t > 19.0, "{hint:?}");
        let missed = hinted(&cam, &now, px, 1.0, Some(hint));
        // The query gives no exit, so the hit has none.
        assert_eq!((missed.material, missed.part::<Exit>()), (1, 0.0));
        // Started before the new wall, or with nothing left to meet from the start on, it is met.
        assert_eq!(hinted(&cam, &now, px, 16.0, Some(hint)).material, 2);
        let gone = Cells(wall(5, 2).collect(), 0);
        assert_eq!(hinted(&cam, &gone, px, 1.0, Some(hint)), hinted(&cam, &gone, px, 1.0, None));
    }
}
