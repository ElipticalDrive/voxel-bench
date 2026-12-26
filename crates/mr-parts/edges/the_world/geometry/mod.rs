//! Changes to the world this frame: a set of items, each one cell set to a material (0 =
//! empty). What is held first arrives as changes from an empty world; a part of a world arrives
//! as its cells set and leaves as they are set to 0, and nothing says which part is held. A cell
//! appears at most once in one frame's set, so the items may be applied in any order, or all at
//! once. Its values are changes ([`mr_core::Port::changes`]): those made since a reader's last
//! run join into one, each cell's last change kept, so a cell appears at most once in the joined
//! set too.
use mr_core::{
    Access, ApiType, Category, Domain, Element, Field, FnDecl, Number, Out, Port, Read, Region, Takes,
    Write,
};

use crate::list;

mod runs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub cell: [i32; 3],
    pub material: u16,
}

impl From<([i32; 3], u16)> for Change {
    fn from((cell, material): ([i32; 3], u16)) -> Change {
        Change { cell, material }
    }
}

/// The function `name` of a node keeping its state from world changes, its first input: called
/// once on the CPU, it takes them in and emits the node's first output.
pub fn from_changes(name: &'static str) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
        writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
        apis: vec!["scalar"],
        ..FnDecl::new(name, Domain::Once)
    }
}

/// The outward normals of a cell's six sides.
pub const SIDES: [[i8; 3]; 6] =
    [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// The cell across the side of `cell` whose outward normal is `side`.
pub fn beside(cell: [i32; 3], side: [i8; 3]) -> [i32; 3] {
    [0, 1, 2].map(|a| cell[a] + side[a] as i32)
}

/// A map of the solid cells and their materials, whatever its order.
pub trait Cells {
    /// Makes `cell` of `material`, empty for 0; gives the material it had, if solid.
    fn set(&mut self, cell: [i32; 3], material: u16) -> Option<u16>;
    /// Applies `changes`, in order.
    fn apply(&mut self, changes: &[Change]) {
        for c in changes {
            self.set(c.cell, c.material);
        }
    }
}

macro_rules! cells {
    ($($map:ident)*) => {$(impl Cells for std::collections::$map<[i32; 3], u16> {
        fn set(&mut self, cell: [i32; 3], material: u16) -> Option<u16> {
            if material == 0 { self.remove(&cell) } else { self.insert(cell, material) }
        }
    })*};
}
cells!(HashMap BTreeMap);

/// Changes of material 1 at `cells` as a value of the port, for tests of regions.
#[cfg(test)]
pub(crate) fn of_cells(cells: &[[i32; 3]]) -> mr_core::Value {
    let changes: Vec<_> = cells.iter().map(|&cell| Change { cell, material: 1 }).collect();
    Box::new(list::collect(changes))
}

#[cfg(test)]
pub(crate) mod shared_tests;

/// A world built from its settings' values whose changes are the whole of it first, then
/// `edits` cells a value (`crate::edits`): what [`feed`] needs of it.
pub trait Built: Send + 'static {
    /// The world of the settings' values.
    fn of(values: &[f64]) -> Self;
    /// Every full cell, as changes from an empty world.
    fn whole(&self) -> Vec<Change>;
    /// The cube the edits fall in: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32);
    /// The edits' seed and their number a value.
    fn edits(&self) -> (u32, u32);
}

/// A world whose edits' number and seed are its last two settings, the seed shaping the whole
/// world too: what [`Edited`] needs of it to be [`Built`].
pub(crate) trait Seeded: Send + 'static {
    /// How many settings are the world's own, `edits` and `seed` the last two of them (settings
    /// every world with a sky has follow them).
    const SETTINGS: usize;
    /// The world of the settings' values.
    fn of(values: &[f64]) -> Self;
    /// Every full cell of the world of `seed`, as changes from an empty world.
    fn whole(&self, seed: u32) -> Vec<Change>;
    /// The cube the edits fall in: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32);
}

/// A [`Seeded`] world with its seed and its edits' number, its last own setting and the one
/// before.
pub(crate) struct Edited<S> {
    world: S,
    seed: u32,
    edits: u32,
}

impl<S: Seeded> Built for Edited<S> {
    fn of(values: &[f64]) -> Self {
        let n = S::SETTINGS;
        let (seed, edits) = (values[n - 1] as u32, values[n - 2].max(0.0) as u32);
        Edited { world: S::of(values), seed, edits }
    }

    fn whole(&self) -> Vec<Change> {
        self.world.whole(self.seed)
    }

    fn cube(&self) -> (i32, i32) {
        self.world.cube()
    }

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

/// The world changes of a [`Built`] world, value by value: the whole world first, then its
/// edits, each in the stored form.
pub fn feed<B: Built>(values: &[f64]) -> crate::Feed {
    let world = B::of(values);
    let mut f = 0u32;
    Box::new(move || {
        let changes: Vec<Change> = match f {
            0 => world.whole(),
            _ => {
                let ((lo, s), (seed, n)) = (world.cube(), world.edits());
                crate::edits::edits(lo, s, n, seed, f)
            }
        };
        f += 1;
        let mut words = vec![];
        changes.iter().for_each(|c| c.write(&mut words));
        words
    })
}

/// What a world-changes edge carries: this frame's items, each cell at most once.
pub type Value = list::Value<Change>;

/// What WGSL code sees of a change.
const WGSL: &str = "struct Change { cx: i32, cy: i32, cz: i32, material: u32 }\n";

impl Element for Change {
    const CATEGORY: Category = Category::new(
        "world changes",
        "This frame's changes to the world, each one cell set to a material.",
    );
    const WORDS: usize = 4;
    /// A change: the `cx cy cz` cell and the `material` it is set to.
    const FIELDS: &'static [Field] = &[
        Field { name: "cx", word: 0, number: Number::I32 },
        Field { name: "cy", word: 1, number: Number::I32 },
        Field { name: "cz", word: 2, number: Number::I32 },
        Field { name: "material", word: 3, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Change", decls: WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        let [x, y, z] = self.cell.map(|c| c as u32);
        out.extend([x, y, z, self.material as u32]);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Change { cell: [w[0] as i32, w[1] as i32, w[2] as i32], material: w[3] as u16 }
    }
}

/// A port carrying world changes; stored, one `Change` per item, and written as runs of cells too
/// (`runs`).
pub fn port(name: &'static str) -> Port {
    list::port::<Change>(name).changes(joined).streams::<runs::Runs>()
}

/// Changes made one after another as one: each cell's last change, where the cell first
/// appeared, so a cell appears at most once in the joined set too.
fn joined(values: &[&[u32]], into: &mut Vec<u32>) {
    let mut at = std::collections::HashMap::new();
    for w in values.iter().flat_map(|v| v.as_chunks::<4>().0) {
        match at.entry([w[0], w[1], w[2]]) {
            std::collections::hash_map::Entry::Occupied(e) => into[*e.get() + 3] = w[3],
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(into.len());
                into.extend_from_slice(w);
            }
        }
    }
}

/// What lies between the cells two values make of an empty world: each cell whose material
/// differs, set to the later's, 0 where that has none.
pub(crate) fn between() -> crate::Between {
    crate::Between { ty: std::any::TypeId::of::<Value>(), changes: apart }
}

fn apart(from: &[u32], to: &[u32]) -> Vec<u32> {
    let cells = |v: &[u32]| -> std::collections::HashMap<[u32; 3], u32> {
        v.as_chunks::<4>().0.iter().map(|&[x, y, z, material]| ([x, y, z], material)).collect()
    };
    let (before, after) = (cells(from), cells(to));
    let gone = from.as_chunks::<4>().0.iter().filter(|c| c[3] != 0 && !after.contains_key(&c[..3]));
    let set = to.as_chunks::<4>().0.iter().filter(|c| before.get(&c[..3]).copied().unwrap_or(0) != c[3]);
    gone.flat_map(|&[x, y, z, _]| [x, y, z, 0]).chain(set.flatten().copied()).collect()
}

/// A region of world changes: every cell changed lies within 2^20 cells of the origin along
/// each axis (`-2^20 <= c < 2^20`), so the cells of a world made of such changes span less than
/// 2^21 a side.
pub(crate) const NEAR_2_20: Region = near::<20>("cells within 2^20 of the origin");

/// As [`NEAR_2_20`], within 2^29 cells of the origin (spans less than 2^30 a side).
pub(crate) const NEAR_2_29: Region = near::<29>("cells within 2^29 of the origin");

const fn near<const BITS: u32>(name: &'static str) -> Region {
    Region { name, ty: std::any::TypeId::of::<Value>, takes: Takes::Nothing, test: is_near::<BITS> }
}

/// Whether every cell changed lies within 2^BITS of the origin along each axis.
fn is_near<const BITS: u32>(v: &mr_core::Value, _: f64) -> bool {
    let changes = v.downcast_ref::<Value>().expect("world changes");
    changes.iter().all(|c| c.cell.iter().all(|&x| (-(1 << BITS)..1 << BITS).contains(&x)))
}

/// The contract's test: per item of one frame's changes, 0, or 1 when its cell appeared
/// earlier in the set (a cell appears at most once).
pub fn breaches(changes: &[Change]) -> Vec<u32> {
    let mut seen = std::collections::HashSet::new();
    changes.iter().map(|c| u32::from(!seen.insert(c.cell))).collect()
}
