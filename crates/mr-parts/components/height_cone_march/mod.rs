//! Cone step mapping over a heightfield (Dummer 2006), in whole cells: every column of the bounds
//! keeps how steeply a ray may fall towards the columns around it and still pass over all of
//! them, as the cells it goes sideways per cell it falls (`run`), so that a ray at least a cell
//! above a column crosses the free space over its surroundings in one step.
//!
//! Of column P whose top face lies at height H(P), `run` is the least, over every column Q
//! higher than P at d cells (the larger of the distances in x and z) up to `reach`, of the whole
//! number of cells (d - 1) / (H(Q) - H(P)), and at most `reach`: a ray standing over P is at
//! least d - 1 cells from Q. Where no column stands, the lowest top within `reach` takes the
//! place of H(P). A ray a cell above H(P) is taken as far as it stays a cell above that slope,
//! `reach` - 1 cells sideways at most, and on to the last face crossed by then: every point
//! passed over lies a cell or more above every top, and distances are computed from a face's
//! index as the march computes them, so it hits what the march asking every column hits.
//!
//! The runs are made anew, by (2 `reach` + 1)² columns read per column, when the heightfield
//! changes.
use std::sync::Arc;

use crate::{
    edges::{
        heightfield::{self, Heightfield},
        ray_query::{self, Rules},
    },
    nodes::height_query::march::{Ahead, March},
};
use mr_core::{
    Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Spacing, Write,
};

/// The free space over one column.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Over {
    /// The height its top face lies at; of no column the lowest within reach (none: the lowest
    /// number).
    height: i32,
    /// The cells a ray above it may go sideways per cell it falls.
    run: u16,
}

/// The free space over every column of a heightfield's bounds, row by row (x first).
#[derive(Default)]
pub struct Clear {
    lo: [i32; 2],
    width: usize,
    reach: i32,
    over: Vec<Over>,
}

/// The free space over the columns of `h`, those up to `reach` cells away regarded.
fn over<H: Heightfield + ?Sized>(h: &H, reach: u16) -> Clear {
    let (lo, hi) = h.bounds();
    let [width, depth] = [0, 1].map(|i| (hi[i] - lo[i]).max(0) as usize);
    let height = |i: usize| {
        let (x, z) = ((i % width) as i32, (i / width) as i32);
        h.column(lo[0] + x, lo[1] + z).map(|c| c.top + 1)
    };
    let heights: &[Option<i32>] = &(0..width * depth).map(height).collect::<Vec<_>>();
    let far = reach as usize;
    let free = (0..width * depth).map(|i| {
        let (x, z) = (i % width, i / width);
        // The columns within reach: how far, how high.
        let around = || {
            (z.saturating_sub(far)..(z + far + 1).min(depth)).flat_map(move |qz| {
                let from = x.saturating_sub(far);
                let row = &heights[qz * width..][from..(x + far + 1).min(width)];
                let at = move |j: usize| (from + j).abs_diff(x).max(qz.abs_diff(z));
                row.iter().enumerate().filter_map(move |(j, q)| q.map(|q| (at(j), q)))
            })
        };
        let height = heights[i].or_else(|| around().map(|(_, q)| q).min()).unwrap_or(i32::MIN);
        let higher = around().filter(|&(d, q)| d > 0 && q > height);
        let run = higher.map(|(d, q)| (d as i64 - 1) / (q as i64 - height as i64)).min();
        Over { height, run: run.map_or(reach, |r| r.min(reach as i64) as u16) }
    });
    Clear { lo, width, reach: reach as i32, over: free.collect() }
}

impl Clear {
    fn at(&self, cell: [i32; 2]) -> Over {
        let [x, z] = [0, 1].map(|i| (cell[i] - self.lo[i]) as usize);
        self.over[z * self.width + x]
    }
}

impl Ahead for Arc<Clear> {
    #[inline]
    fn free(&self, ray: &Ray, cell: [i32; 2], t: f32) -> f32 {
        let Over { height, run } = self.at(cell);
        let [dx, dy, dz] = ray.dir.map(f64::from);
        let sideways = dx.abs().max(dz.abs());
        let above = ray.origin[1] as f64 + dy * t as f64 - (height as f64 + 1.0);
        if sideways == 0.0 || run == 0 || above < 0.0 {
            return t;
        }
        // How fast the ray nears the slope of the columns around (0 or less: never).
        let nears = sideways / run as f64 - dy;
        let far = (self.reach - 1) as f64 / sideways;
        let on = if nears > 0.0 { far.min(above / nears) } else { far };
        (t as f64 + on).min(f32::MAX as f64) as f32
    }
}

/// The node.
pub struct Node {
    /// How far the columns around a column are regarded, in cells.
    reach: u16,
    clear: Arc<Clear>,
}

/// Its state made for `heightfield`, for scalar code built together and its node's own `call`
/// alike.
#[inline]
pub fn clear<H: Heightfield + ?Sized>(node: &mut Node, heightfield: &H) {
    node.clear = Arc::new(over(heightfield, node.reach));
}

/// Its query, for scalar code built together (the heightfield compiled in where the build gives
/// it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn cast<H: Heightfield>(node: &Node, heightfield: H) -> March<H, Arc<Clear>> {
    March::over(heightfield, node.clear.clone())
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        let field: &heightfield::Value = io.input(0);
        if f == 0 {
            clear(self, field);
        } else {
            ray_query::put(io, 0, cast(self, field.clone()));
        }
    }
}

pub type Is<'s> = crate::nodes::height_query::HeightQuery<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![heightfield::port("heightfield")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl {
            name: "reach",
            default: Some(16.0),
            doc: "how many cells around a column are regarded, and one more than a ray is taken sideways at once (2 to 64): farther steps, for more work whenever the heightfield changes (by its square)",
            range: Some((2.0, 64.0)), step: 1.0, spacing: Spacing::Logarithmic, ..Default::default()
        }],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::Calls }],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("clear", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State, Read::Input { input: 0, how: Access::Calls }],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar"],
                ..FnDecl::new("cast", Domain::Open)
            },
        ],
        code: vec![("scalar", concat!(module_path!(), "::{clear, cast}"))],
        meta: &[("is", "technique")],
        // It hits what a walk stepping face by face through the columns' cells does.
        cases: Rules::stepping(),
        ..Component::new(
            "Steps through the heightfield to the first solid span the ray meets, crossing the free space over the columns by how steeply each lets a ray fall.",
            mr_core::node_maker(|k| Box::new(Node { reach: k.get("reach").clamp(1.0, 1024.0) as u16, clear: Arc::default() })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::heightfield::{Column, Given};
    use crate::edges::ray_query::{Full, Hit, Orientation, RayQuery};
    use crate::nodes::height_query::march::Unknown;
    use crate::same_bits::Made;
    use std::cell::Cell;

    /// Columns of material 1, each `(x, z, bottom, top)`, in bounds `lo..hi`.
    fn field(lo: [i32; 2], hi: [i32; 2], columns: &[(i32, i32, i32, i32)]) -> Given {
        let column = |&(x, z, bottom, top)| ([x, z], Column { bottom, top, material: 1 });
        Given { bounds: (lo, hi), columns: columns.iter().map(column).collect() }
    }

    /// A heightfield counting the columns asked.
    struct Counting<'a>(&'a Given, Cell<usize>);

    impl Heightfield for Counting<'_> {
        fn bounds(&self) -> ([i32; 2], [i32; 2]) {
            self.0.bounds()
        }
        fn column(&self, x: i32, z: i32) -> Option<Column> {
            self.1.set(self.1.get() + 1);
            self.0.column(x, z)
        }
    }

    /// What is free over `h` at reaches 2, 16 and 64.
    fn clears(h: &Given) -> [Arc<Clear>; 3] {
        [2, 16, 64].map(|reach| Arc::new(over(h, reach)))
    }

    /// The hit of a ray, held to be bit for bit the one of the march asking every column with
    /// each of `clears`; and how many columns each of the four asked, that march first.
    fn same(h: &Given, clears: &[Arc<Clear>; 3], ray: Ray) -> (Option<Hit<Full>>, [usize; 4]) {
        let bits = |h: &Option<Hit<Full>>| {
            h.map(|h| (h.t.to_bits(), h.cell, h.material, h.part::<Orientation>().map(f32::to_bits)))
        };
        let every = Counting(h, Cell::default());
        let want: Option<Hit<Full>> = March::over(&every, Unknown).cast(&ray, 1000.0);
        let asked = clears.each_ref().map(|clear| {
            let some = Counting(h, Cell::default());
            let got: Option<Hit<Full>> = March::over(&some, clear.clone()).cast(&ray, 1000.0);
            assert_eq!(bits(&got), bits(&want), "reach {}: {ray:?}", clear.reach);
            some.1.get()
        });
        (want, [every.1.get(), asked[0], asked[1], asked[2]])
    }

    /// Tops at heights 1, 2 and 5 at x = 0, 3 and 4. From x = 0 the second is 1 higher at 3
    /// cells (2 / 1 = 2), the third 4 higher at 4 (3 / 4, 0 whole). At x = 1 and 2 no column
    /// stands: the lowest top within reach, 1; from 1 the column at 3 gives (2 - 1) / 1 = 1, the
    /// one at 4 (3 - 1) / 4 = 0; from 2 the neighbour at 3 gives 0. From 3 its neighbour gives 0;
    /// from 4 nothing is higher. At reach 2 the third is out of sight of x = 0 and 1, the second
    /// of x = 0.
    #[test]
    fn the_runs_are_those_worked_by_hand() {
        let h = field([0, 0], [5, 1], &[(0, 0, 0, 0), (3, 0, 0, 1), (4, 0, 2, 4)]);
        let runs = |h: &Given, reach| -> Vec<_> {
            over(h, reach).over.iter().map(|o| (o.height, o.run)).collect()
        };
        assert_eq!(runs(&h, 16), [(1, 0), (1, 0), (1, 0), (2, 0), (5, 16)]);
        assert_eq!(runs(&h, 2), [(1, 2), (1, 1), (1, 0), (2, 0), (5, 2)]);
        // Without the third column its neighbours' runs are the second's.
        let h = field([0, 0], [5, 1], &[(0, 0, 0, 0), (3, 0, 0, 1)]);
        assert_eq!(runs(&h, 16), [(1, 2), (1, 1), (1, 0), (2, 16), (1, 0)]);
        // No column within reach.
        assert_eq!(over(&field([0, 0], [1, 1], &[]), 3).over, [Over { height: i32::MIN, run: 3 }]);
    }

    /// Rays where faces are met at once or grazed, each at every reach.
    #[test]
    fn it_hits_what_the_march_hits_where_faces_touch() {
        let columns = [(0, 0, 0, 2), (3, 0, 0, 2), (30, 0, 0, 2), (10, 10, 2, 6), (11, 10, 0, 0), (30, 30, 0, 9)];
        let h = field([-8, -8], [40, 40], &columns);
        let clears = clears(&h);
        let hit = |origin, dir| same(&h, &clears, Ray { origin, dir }).0.map(|h| (h.t, h.cell));
        // Along the top face y = 3 of three columns, and just under it.
        assert_eq!(hit([-9.0, 3.0, 0.5], [1.0, 0.0, 0.0]), None);
        assert_eq!(hit([-9.0, 2.5, 0.5], [1.0, 0.0, 0.0]), Some((9.0, [0, 2, 0])));
        // Along the diagonal, two faces at once at every step, over corners and into one.
        assert_eq!(hit([-8.0, 8.5, -8.0], [1.0, 0.0, 1.0]), Some((38.0, [30, 8, 30])));
        assert_eq!(hit([39.0, 8.5, 39.0], [-1.0, 0.0, -1.0]), Some((8.0, [30, 8, 30])));
        // Falling so too, y = 2 crossed after x and before z.
        assert_eq!(hit([-8.0, 40.0, -8.0], [1.0, -1.0, 1.0]), Some((38.0, [30, 1, 30])));
        // From under a column, upwards into it and past it.
        assert_eq!(hit([10.5, 0.5, 10.5], [0.0, 1.0, 0.0]), Some((1.5, [10, 2, 10])));
        hit([10.5, 0.5, 10.5], [1.0, 0.5, 0.0]);
        hit([9.0, 1.0, 10.5], [1.0, 1.0, 0.0]);
        // Vertical, onto a top, along an edge, beside every column.
        assert_eq!(hit([3.5, 20.0, 0.5], [0.0, -2.0, 0.0]), Some((8.5, [3, 2, 0])));
        hit([3.0, 20.0, 0.0], [0.0, -1.0, 0.0]);
        assert_eq!(hit([5.5, 20.0, 5.5], [0.0, -1.0, 0.0]), None);
    }

    /// Over made heightfields (every, every other and one in thirty columns standing, tops up to
    /// 2, 6 and 14 cells apart) and rays (many meeting faces at once) it hits what the march
    /// hits, and asks fewer columns.
    #[test]
    fn it_hits_what_the_march_hits_over_made_fields() {
        let mut m = Made::new(7);
        let (mut met, mut asked) = (0, [0; 4]);
        for round in 0..36 {
            let mut columns = vec![];
            for (z, x) in (-20..20).flat_map(|z| (-20..20).map(move |x| (z, x))) {
                if m.below([1, 2, 30][round % 3]) == 0 {
                    let bottom = m.below(4) as i32 - 2;
                    columns.push((x, z, bottom, bottom + m.below([2, 6, 14][round / 3 % 3]) as i32));
                }
            }
            let h = field([-20; 2], [20; 2], &columns);
            let clears = clears(&h);
            for _ in 0..80 {
                let ray = m.ray_at([-24, -2, -24], [24, 24, 24]);
                let (hit, columns) = same(&h, &clears, ray);
                met += hit.is_some() as usize;
                asked = [0, 1, 2, 3].map(|i| asked[i] + columns[i]);
            }
        }
        println!("{met} rays met, columns asked {asked:?}");
        assert!(met > 300, "only {met} rays met");
        assert!(asked[2] < asked[0], "columns asked: {asked:?}");
    }
}
