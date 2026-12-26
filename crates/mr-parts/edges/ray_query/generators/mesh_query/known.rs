//! Known answers, derived by hand. A ray meets a triangle's plane at
//! `t = n . (a - o) / n . d` (`n = (b - a) x (c - a)`); the hit's orientation is `n / |n|`,
//! turned back towards the ray's side; its cell is the cell holding the point 1/1024 past the hit
//! along the ray, or deeper where it grazes (`ray_query::cell_behind`). Its weights `[w1, w2]` are those of corners b and c
//! at the point met, `p = a + w1 (b - a) + w2 (c - a)`: on the right triangle T below (corners
//! (0, 0), (4, 0), (0, 4)) the point (x, y) weighs `[x / 4, y / 4]`; its id is the index of the
//! triangle met in the list plus one.
use crate::edges::{
    instances::{self, Instance},
    ray_query::{self, Hit, Full},
    triangles::{self, Triangle},
};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

fn ray(origin: [f32; 3], dir: [f32; 3]) -> Ray {
    Ray { origin, dir }
}

fn tri(a: [f32; 3], b: [f32; 3], c: [f32; 3], material: u16) -> Triangle {
    Triangle { corners: [a, b, c], material, parts: crate::edges::triangles::none() }
}

fn frame(tris: Vec<Triangle>, asked: Vec<(Ray, f32, Option<Hit<Full>>)>) -> Frame {
    let tris: triangles::Value = tris.into();
    Frame { inputs: vec![given(tris)], expect: vec![Some(ray_query::answers(asked))] }
}

fn hit(t: f32, cell: [i32; 3], orientation: [f32; 3], material: u16, w: [f32; 2], id: u32) -> Option<Hit<Full>> {
    Some(Hit::new(t, cell, material).orientation(|| orientation).with::<ray_query::Weights>(|| (w, id).into()).with::<ray_query::Exit>(|| t))
}

/// The weights on T of the point (x, y): `[x / 4, y / 4]`.
fn on_t(x: f32, y: f32) -> [f32; 2] {
    [x / 4.0, y / 4.0]
}

const UP: [f32; 3] = [0.0, 0.0, 1.0];
const DOWN: [f32; 3] = [0.0, 0.0, -1.0];

/// The slanted triangle's normal (16, 1, -4) over its length sqrt 273, times `sign`, each
/// component rounded once to f32 (about (0.9684, 0.0605, -0.2421)).
fn slanted(sign: f64) -> [f32; 3] {
    [16.0, 1.0, -4.0].map(|c: f64| (sign * c / 273f64.sqrt()) as f32)
}

pub fn answers() -> Vec<Known> {
    let modes = [("edge", "closed"), ("edge", "open"), ("overlap", "first"), ("overlap", "last"), ("plane", "miss"), ("start", "met"), ("start", "missed")];
    let modes = modes.map(|(case, mode)| Known { name: "a mode worked by hand", at: vec![(case, mode)], frames: decided(case, mode) });
    own().into_iter().chain(modes).chain(free()).collect()
}

/// The answers at the default of every case.
fn own() -> Vec<Known> {
    // T: the right triangle (0,0), (4,0), (0,4) in the plane z = 5; n = (4,0,0) x (0,4,0) =
    // (0,0,16), so its orientation is +z or -z. A ray up through (x, y) names the cell
    // [x, y, 5] (z = 5 + 1/1024), one down through it [x, y, 4] (z = 5 - 1/1024).
    let t = |dz: f32, material| tri([0.0, 0.0, 5.0 + dz], [4.0, 0.0, 5.0 + dz], [0.0, 4.0, 5.0 + dz], material);
    let up = |x, y| ray([x, y, 0.0], [0.0, 0.0, 1.0]);
    vec![
        Known {
            name: "one triangle: hit from either side, miss, edge, corner, edge-on, tmax, behind",
            at: vec![],
            frames: vec![
                frame(
                    vec![t(0.0, 2)],
                    vec![
                        // From z = 0 along +z (n . d = 16 > 0: met from behind n): t = 5, orientation -z.
                        (up(1.0, 1.0), 100.0, hit(5.0, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1)),
                        // From z = 10 along -z: t = 16 * (5 - 10) / -16 = 5, orientation +z.
                        (ray([1.0, 1.0, 10.0], [0.0, 0.0, -1.0]), 100.0, hit(5.0, [1, 1, 4], UP, 2, on_t(1.0, 1.0), 1)),
                        // (3, 3): past the long edge x + y = 4.
                        (up(3.0, 3.0), 100.0, None),
                        // (2, 0): on the edge y = 0, edges included.
                        (up(2.0, 0.0), 100.0, hit(5.0, [2, 0, 5], DOWN, 2, on_t(2.0, 0.0), 1)),
                        // (0, 0): the corner a.
                        (up(0.0, 0.0), 100.0, hit(5.0, [0, 0, 5], DOWN, 2, on_t(0.0, 0.0), 1)),
                        // Along +x in the plane z = 5 itself (n . d = 0): edge-on, no hit.
                        (ray([-1.0, 1.0, 5.0], [1.0, 0.0, 0.0]), 100.0, None),
                        // tmax 4.5 stops short of t = 5; tmax 5 reaches it (included).
                        (up(1.0, 1.0), 4.5, None),
                        (up(1.0, 1.0), 5.0, hit(5.0, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1)),
                        // A direction of length 3: t = 5 / 3 = 1.10101...b, rounded to an f32 (its last
                        // bit the 23rd after the point, a 1, the next a 0) down; asked up to that f32,
                        // the t of the hit, it is reached.
                        (ray([1.0, 1.0, 0.0], [0.0, 0.0, 3.0]), 5.0 / 3.0, hit(5.0 / 3.0, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1)),
                        // From z = 6 along +z: the plane is behind (t = -1).
                        (ray([1.0, 1.0, 6.0], [0.0, 0.0, 1.0]), 100.0, None),
                        // A direction of length 2: t = 16 * 5 / 32 = 2.5; the point behind 1/1024 past
                        // it in length, the same cell.
                        (ray([1.0, 1.0, 0.0], [0.0, 0.0, 2.0]), 100.0, hit(2.5, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1)),
                    ],
                ),
                // The next frame's mesh: T moved to z = 7, the cell [1,1,7]; nothing kept.
                frame(vec![t(2.0, 2)], vec![(up(1.0, 1.0), 100.0, hit(7.0, [1, 1, 7], DOWN, 2, on_t(1.0, 1.0), 1))]),
                // No triangles: nothing hit.
                frame(vec![], vec![(up(1.0, 1.0), 100.0, None)]),
            ],
        },
        Known {
            name: "the nearer of two; of equally near ones the first listed",
            at: vec![],
            // T (material 2) at z = 5, U (3) at z = 3, W (4) the same as T.
            frames: vec![frame(
                vec![t(0.0, 2), t(-2.0, 3), t(0.0, 4)],
                vec![
                    // From z = 0: U at t = 3 before T at 5.
                    (up(1.0, 1.0), 100.0, hit(3.0, [1, 1, 3], DOWN, 3, on_t(1.0, 1.0), 2)),
                    // From z = 10 down: T and W at t = 5, T listed first; U at 7 behind them.
                    (ray([1.0, 1.0, 10.0], [0.0, 0.0, -1.0]), 100.0, hit(5.0, [1, 1, 4], UP, 2, on_t(1.0, 1.0), 1)),
                ],
            )],
        },
        Known {
            name: "a triangle far from the origin: the cell behind it from either side",
            at: vec![],
            // T at z = 20000, where f32 places are 1/512 apart. From z = 19990 up: t = 10, the cell
            // above the plane; from z = 20010 down: t = 10, the cell below it, though 20000 - 1/1024
            // rounds to 20000.
            frames: vec![frame(
                vec![t(19995.0, 2)],
                vec![
                    (ray([1.0, 1.0, 19990.0], [0.0, 0.0, 1.0]), 100.0, hit(10.0, [1, 1, 20000], DOWN, 2, on_t(1.0, 1.0), 1)),
                    (ray([1.0, 1.0, 20010.0], [0.0, 0.0, -1.0]), 100.0, hit(10.0, [1, 1, 19999], UP, 2, on_t(1.0, 1.0), 1)),
                ],
            )],
        },
        Known {
            name: "far from the origin a triangle grazed, 1 across in 1024 along: the cell behind it",
            at: vec![],
            // T at z = 20000 from 1/512 under it along (1, 0, 1/1024): t = 2, at (3, 0.5). The point
            // past it along the ray by 2^-20 of its size, some 1/50, lies 1/50000 above T, which
            // rounds to 20000; as deep as 1/50 it is in the cell above. From 1/512 above T, down:
            // the cell below.
            frames: {
                let graze = |side: f32| ray([1.0, 0.5, 20000.0 - side / 512.0], [1.0, 0.0, side / 1024.0]);
                vec![frame(
                    vec![t(19995.0, 2)],
                    vec![
                        (graze(1.0), 100.0, hit(2.0, [3, 0, 20000], DOWN, 2, on_t(3.0, 0.5), 1)),
                        (graze(-1.0), 100.0, hit(2.0, [3, 0, 19999], UP, 2, on_t(3.0, 0.5), 1)),
                    ],
                )]
            },
        },
        Known {
            name: "a slanted triangle: its real orientation",
            at: vec![],
            // a (5,0,0), b (5,4,1), c (6,0,4): n = (0,4,1) x (1,0,4) = (16, 1, -4), |n| = sqrt 273.
            // The ray from (0, 1, 1.25) along +x: n . d = 16, t = (16*5 + 1*(-1) + (-4)*(-1.25)) / 16
            // = 84 / 16 = 5.25 at (5.25, 1, 1.25) = a + 0.25 (b - a) + 0.25 (c - a), inside;
            // met from behind n: orientation -n / |n|; 1/1024 further along x, the cell [5,1,1].
            frames: vec![frame(
                vec![tri([5.0, 0.0, 0.0], [5.0, 4.0, 1.0], [6.0, 0.0, 4.0], 7)],
                vec![
                    (ray([0.0, 1.0, 1.25], [1.0, 0.0, 0.0]), 100.0, hit(5.25, [5, 1, 1], slanted(-1.0), 7, [0.25, 0.25], 1)),
                    // From (10, 1, 1.25) along -x: n . d = -16, t = (80 - 160 - 1 + 5) / -16 = 4.75,
                    // the same point; met from n's side: orientation n / |n|; 1/1024 back along x
                    // (5.249...), the cell [5,1,1] again.
                    (ray([10.0, 1.0, 1.25], [-1.0, 0.0, 0.0]), 100.0, hit(4.75, [5, 1, 1], slanted(1.0), 7, [0.25, 0.25], 1)),
                ],
            )],
        },
    ]
}

/// What every mode of every case decides, worked by hand on T above (its corners (0, 0), (4, 0),
/// (0, 4) at z = 5). A ray up through (x, y) is in T's plane at t = 5 wherever it is.
fn decided(case: &str, mode: &str) -> Vec<Frame> {
    let t = |dz: f32, material| tri([0.0, 0.0, 5.0 + dz], [4.0, 0.0, 5.0 + dz], [0.0, 4.0, 5.0 + dz], material);
    let up = |x, y| ray([x, y, 0.0], [0.0, 0.0, 1.0]);
    let down = |x, y| ray([x, y, 10.0], [0.0, 0.0, -1.0]);
    match (case, mode) {
        // (2, 0) on the edge y = 0, (0, 2) on x = 0, (2, 2) on x + y = 4, (0, 0) and (4, 0) the
        // corners a and b: of each, one side function is 0 and the others not negative, so the
        // point is T's when edges are its own, and T's of none when not. (1, 1) is strictly inside
        // (all three positive) and hit either way; (2, 2.5) is outside (x + y > 4) either way.
        ("edge", "closed" | "open") => {
            let on = |x, y, cell| (up(x, y), 100.0, if mode == "closed" { hit(5.0, cell, DOWN, 2, on_t(x, y), 1) } else { None });
            vec![frame(
                vec![t(0.0, 2)],
                vec![
                    on(2.0, 0.0, [2, 0, 5]),
                    on(0.0, 2.0, [0, 2, 5]),
                    on(2.0, 2.0, [2, 2, 5]),
                    on(0.0, 0.0, [0, 0, 5]),
                    on(4.0, 0.0, [4, 0, 5]),
                    (up(1.0, 1.0), 100.0, hit(5.0, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1)),
                    (up(2.0, 2.5), 100.0, None),
                ],
            )]
        }
        // Materials 2, 3, 4 listed in this order at z = 5, 5, 3. Down from z = 10: 2 and 3 are both
        // at t = 5 and 4 behind them at t = 7; the first listed of the two is 2, the last 3 (not 4,
        // listed later still but farther). Up from z = 0: 4 at t = 3 is alone nearest.
        ("overlap", "first" | "last") => vec![frame(
            vec![t(0.0, 2), t(0.0, 3), t(-2.0, 4)],
            vec![
                (down(1.0, 1.0), 100.0, {
                    let (m, id) = if mode == "first" { (2, 1) } else { (3, 2) };
                    hit(5.0, [1, 1, 4], UP, m, on_t(1.0, 1.0), id)
                }),
                (up(1.0, 1.0), 100.0, hit(3.0, [1, 1, 3], DOWN, 4, on_t(1.0, 1.0), 3)),
            ],
        )],
        // In the plane z = 5 itself, from outside T towards it, from inside it, and along the edge
        // y = 0: n . d = 0, met nowhere. Through the plane, off it by 1 in z per 1 in x from
        // (0, 1, 4): t = 1 at (1, 1, 5), inside; met from behind n, so the normal is turned down.
        ("plane", "miss") => {
            let along = |x, y| (ray([x, y, 5.0], [1.0, 0.0, 0.0]), 100.0, None);
            vec![frame(
                vec![t(0.0, 2)],
                vec![along(-1.0, 1.0), along(1.0, 1.0), along(-1.0, 0.0), (ray([0.0, 1.0, 4.0], [1.0, 0.0, 1.0]), 100.0, hit(1.0, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1))],
            )]
        }
        // From (1, 1, 5), inside T in its plane, T at z = 5 (material 2) and at z = 7 (3): up, T is
        // met at t = 16 * (5 - 5) / 16 = 0, its cell 1/1024 above, and left out the one at z = 7
        // is, at t = 2; down, T at t = 0, its cell 1/1024 below, and left out nothing (the other
        // is behind). From 1/1024 under T, up, it is met at t = 1/1024 either way: only a start on
        // it is left out.
        ("start", "met" | "missed") => {
            let from = |z, dz| ray([1.0, 1.0, z], [0.0, 0.0, dz]);
            let on = |t, z, side, m| hit(t, [1, 1, z], side, m, on_t(1.0, 1.0), u32::from(m) - 1);
            let met = mode == "met";
            let under = 1.0 / 1024.0;
            vec![frame(
                vec![t(0.0, 2), t(2.0, 3)],
                vec![
                    (from(5.0, 1.0), 100.0, if met { on(0.0, 5, DOWN, 2) } else { on(2.0, 7, DOWN, 3) }),
                    (from(5.0, -1.0), 100.0, if met { on(0.0, 4, UP, 2) } else { None }),
                    (from(5.0 - under, 1.0), 100.0, on(under, 5, DOWN, 2)),
                ],
            )]
        }
        _ => panic!("no answers for {case} {mode}"),
    }
}

/// Cases left free: the answers allowed, each by its rank, the last again past it.
fn free() -> Vec<Known> {
    const RANKS: [&str; 4] = ["0", "1", "2", "3"];
    let at_z = |z, m| tri([0.0, 0.0, z], [4.0, 0.0, z], [0.0, 4.0, z], m);
    let up = |x, y, z| ray([x, y, z], [0.0, 0.0, 1.0]);
    let mut all = vec![];
    // Three triangles in one place, materials 2, 3 and 4 in the order listed, met at t = 5 by a ray
    // up: each is an answer. On an edge where that is free too, a miss comes after them.
    for (edge, x, y, cell, want) in [
        ("closed", 1.0, 1.0, [1, 1, 5], [Some(2), Some(3), Some(4), Some(4)]),
        ("any", 2.0, 0.0, [2, 0, 5], [Some(2), Some(3), Some(4), None]),
    ] {
        for (rank, want) in RANKS.into_iter().zip(want) {
            let hit = want.and_then(|m| hit(5.0, cell, DOWN, m, on_t(x, y), u32::from(m) - 1));
            all.push(Known {
                name: "three in one place, any of them",
                at: vec![("edge", edge), ("overlap", "any"), ("rank", rank)],
                frames: vec![frame([2, 3, 4].map(|m| at_z(5.0, m)).to_vec(), vec![(up(x, y, 0.0), 100.0, hit)])],
            });
        }
    }
    // From a point of two triangles in one place (materials 2 and 3), a third (4) at t = 2 behind
    // them: where the start is free and the overlap too, each of the two is an answer, then the
    // third.
    for (rank, (t, z, m)) in RANKS.into_iter().zip([(0.0, 5, 2), (0.0, 5, 3), (2.0, 7, 4), (2.0, 7, 4)]) {
        let asked = (up(1.0, 1.0, 5.0), 100.0, hit(t, [1, 1, z], DOWN, m, on_t(1.0, 1.0), u32::from(m) - 1));
        all.push(Known {
            name: "a free start: what it starts on, then what is behind",
            at: vec![("overlap", "any"), ("start", "any"), ("rank", rank)],
            frames: vec![frame(vec![at_z(5.0, 2), at_z(5.0, 3), at_z(7.0, 4)], vec![asked])],
        });
    }
    all
}

/// The answers above with no instances connected, and those of a mesh's copies.
pub fn of_copies() -> Vec<Known> {
    let mut all = answers();
    all.iter_mut().flat_map(|k| &mut k.frames).for_each(|f| f.inputs.push(None));
    let t = |dz: f32, material| tri([0.0, 0.0, 5.0 + dz], [4.0, 0.0, 5.0 + dz], [0.0, 4.0, 5.0 + dz], material);
    let up = |x, y| ray([x, y, 0.0], [0.0, 0.0, 1.0]);
    // The identity, its first row and shift replaced.
    let copy = |first: f32, dx: f32| {
        let mut i = Instance::IDENTITY;
        (i.m[0][0], i.m[0][3]) = (first, dx);
        i
    };
    let placed = |mesh: Vec<Triangle>, copies: Option<Vec<Instance>>, asked| {
        let mut f = frame(mesh, asked);
        f.inputs.push(copies.and_then(|c| given::<instances::Value>(std::sync::Arc::new(c))));
        f
    };
    // T (material 2) at z = 5 and U (3) at z = 7, the same right triangle: ids 1 and 2 under the
    // first copy, 3 and 4 under the second.
    let mesh = || vec![t(0.0, 2), t(2.0, 3)];
    all.push(Known {
        name: "a copy shifted, one mirrored; then none; then none connected",
        at: vec![],
        frames: vec![
            placed(
                mesh(),
                // Ten along x, and x negated.
                Some(vec![copy(1.0, 10.0), copy(-1.0, 0.0)]),
                vec![
                    // T's point (1, 1) shifted, the cell with it.
                    (up(11.0, 1.0), 100.0, hit(5.0, [11, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1)),
                    // T's point (1, 1) mirrored: the corners (0, 0), (-4, 0), (0, 4) turn the other
                    // way, n = (0, 0, -16), and the ray up meets it from n's side: -z again.
                    (up(-1.0, 1.0), 100.0, hit(5.0, [-1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 3)),
                    // Down from z = 10, U mirrored first, at z = 7: from behind n, so +z.
                    (ray([-1.0, 1.0, 10.0], [0.0, 0.0, -1.0]), 100.0, hit(3.0, [-1, 1, 6], UP, 3, on_t(1.0, 1.0), 4)),
                    // The mesh itself stands nowhere.
                    (up(1.0, 1.0), 100.0, None),
                ],
            ),
            placed(mesh(), Some(vec![]), vec![(up(1.0, 1.0), 100.0, None), (up(11.0, 1.0), 100.0, None)]),
            placed(mesh(), None, vec![(up(1.0, 1.0), 100.0, hit(5.0, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 1)), (up(11.0, 1.0), 100.0, None)]),
        ],
    });
    all.push(Known {
        name: "of copies on each other the first counts",
        at: vec![],
        frames: vec![placed(
            mesh(),
            Some(vec![copy(1.0, 10.0), copy(1.0, 0.0), copy(1.0, 0.0)]),
            // T's under the second copy (its id 2 + 1) and the third, both at t = 5.
            vec![(up(1.0, 1.0), 100.0, hit(5.0, [1, 1, 5], DOWN, 2, on_t(1.0, 1.0), 3))],
        )],
    });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Given copies it answers every ray as over the triangles the reference listing them gives (the
    /// one taking instances and a mesh and giving triangles), its hits' ids theirs, over the meshes
    /// and lists the types' own generators make, each of the one's with each of the other's.
    #[test]
    fn over_copies_placed_it_answers_as_over_the_copies_listed() {
        use crate::edges::ray_query::RayQuery;
        use mr_core::{Meaning, Port, known::call};
        let lib = crate::library();
        let made = lib.made();
        let of = |ports: &[Port]| ports.iter().map(Port::typed).collect::<Vec<_>>();
        let (taken, given) = (of(&[instances::port(""), triangles::port("")]), of(&[triangles::port("")]));
        let lists = |c: &mr_core::Component| of(&c.inputs) == taken && of(&c.outputs) == given;
        let copies = made.parts.iter().find(|p| p.meaning == Some(Meaning::Reference) && lists(&p.component)).expect("one lists copies");
        let one = |mut out: Vec<Option<mr_core::Value>>| out.remove(0).expect("given");
        let from = |generator: &str, seed: u32| {
            let mut c = made.part(generator).expect("listed").component.clone();
            c.knobs.iter_mut().filter(|k| k.name == "seed").for_each(|k| k.default = Some(f64::from(seed)));
            one(call(&c, &[]).unwrap())
        };
        let asked = super::super::reference();
        let query = |mesh: &mr_core::Value, list: Option<&mr_core::Value>| {
            let v = one(call(&asked, &[Some(mesh), list]).unwrap());
            v.downcast_ref::<ray_query::Value>().expect("a query").clone()
        };
        let (mut met, mut s) = (0, 5u64);
        let pairs = triangles::port("").generators.iter().flat_map(|m| instances::port("").generators.iter().map(move |l| (*m, *l)));
        for (meshes, lists) in pairs {
            for seed in 0..12 {
                let (mesh, list) = (from(meshes, seed), from(lists, seed));
                let listed = one(call(&copies.component, &[Some(&list), Some(&mesh)]).unwrap());
                let (a, b) = (query(&mesh, Some(&list)), query(&listed, None));
                for _ in 0..1000 {
                    let mut point = |by: f32| [0; 3].map(|_| (mr_seeded::unit(&mut s) - 0.5) * by);
                    let asked = ray(point(60.0), point(1.0));
                    let (ours, theirs): (Option<Hit<Full>>, Option<Hit<Full>>) = (a.cast(&asked, 1000.0), b.cast(&asked, 1000.0));
                    assert_eq!(ours, theirs, "{meshes}, {lists}, seed {seed}, {asked:?}");
                    met += u32::from(ours.is_some());
                }
            }
        }
        assert!(met > 500, "only {met} rays met");
    }
}
