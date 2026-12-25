//! A storage keeping the world's top surface: every (x, z) column of the world becomes one solid
//! column from its lowest to its highest non-empty cell, of the highest cell's material. Gives
//! it as a heightfield and as the voxel volume it fills (what a ray cast of the heightfield
//! sees). Overhangs and holes are filled: a world without them is kept exactly. Knob `update`:
//! 1 (default) patches the columns a change touched, rebuilding only when the box of columns
//! changes; 0 rebuilds the surface whenever anything changes.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::edges::{
    heightfield::{self, Column, Heightfield},
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Kept, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::{Component, Io, KnobDecl, Knobs, Mode};

/// The columns over a dense (x, z) box, kept from the non-empty cells.
#[derive(Clone, Default)]
pub struct Surface {
    /// Whether a batch patches the columns it changed (else all is made afresh).
    patch: bool,
    /// Non-empty cells per (x, z), by height.
    cells: BTreeMap<[i32; 2], BTreeMap<i32, u16>>,
    /// Of the non-empty columns: their x, their z, their bottoms, their tops.
    xs: Counts,
    zs: Counts,
    bottoms: Counts,
    tops: Counts,
    min: [i32; 2],
    size: [i32; 2],
    columns: Vec<Option<Column>>,
    /// Lowest bottom and highest top + 1 of all columns.
    ys: [i32; 2],
}

impl Heightfield for Surface {
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        (self.min, [self.min[0] + self.size[0], self.min[1] + self.size[1]])
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        let (lx, lz) = (x - self.min[0], z - self.min[1]);
        if lx < 0 || lz < 0 || lx >= self.size[0] || lz >= self.size[1] {
            return None;
        }
        self.columns[(lz * self.size[0] + lx) as usize]
    }
}

impl VoxelVolume for Surface {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        let (lo, hi) = Heightfield::bounds(self);
        ([lo[0], self.ys[0], lo[1]], [hi[0], self.ys[1], hi[1]])
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        match self.column(cell[0], cell[2]) {
            Some(c) if (c.bottom..=c.top).contains(&cell[1]) => c.material,
            _ => 0,
        }
    }
}

/// The heightfield's and the filled volume's functions in WGSL. Bindings: min x, min z, size x,
/// size z, lowest bottom, highest top + 1; per column (x fastest) its bottom, top and material
/// (0: none).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 6>;
@group(0) @binding($bind.1) var<storage, read_write> $self.columns: array<u32>;
fn $self.heightfield.bounds_min() -> vec2<i32> {
    return vec2<i32>($self.box[0], $self.box[1]);
}
fn $self.heightfield.bounds_max() -> vec2<i32> {
    return vec2<i32>($self.box[0] + $self.box[2], $self.box[1] + $self.box[3]);
}
fn $self.heightfield.column(x: i32, z: i32) -> Column {
    let l = vec2<i32>(x, z) - $self.heightfield.bounds_min();
    if (any(l < vec2<i32>(0)) || l.x >= $self.box[2] || l.y >= $self.box[3]) { return Column(0, 0, 0u); }
    let k = 3u * u32(l.y * $self.box[2] + l.x);
    return Column(i32($self.columns[k]), i32($self.columns[k + 1u]), $self.columns[k + 2u]);
}
fn $self.filled.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[4], $self.box[1]);
}
fn $self.filled.bounds_max() -> vec3<i32> {
    return vec3<i32>($self.box[0] + $self.box[2], $self.box[5], $self.box[1] + $self.box[3]);
}
fn $self.filled.material(cell: vec3<i32>) -> u32 {
    let c = $self.heightfield.column(cell.x, cell.z);
    if (c.material == 0u || cell.y < c.bottom || cell.y > c.top) { return 0u; }
    return c.material;
}
";

/// A multiset of numbers, for the extremes of what is kept.
#[derive(Clone, Default)]
struct Counts(BTreeMap<i32, usize>);

impl Counts {
    fn add(&mut self, v: i32) {
        *self.0.entry(v).or_default() += 1;
    }
    fn take(&mut self, v: i32) {
        let n = self.0.get_mut(&v).expect("counted");
        *n -= 1;
        if *n == 0 {
            self.0.remove(&v);
        }
    }
    fn range(&self) -> Option<(i32, i32)> {
        Some((*self.0.first_key_value()?.0, *self.0.last_key_value()?.0))
    }
}

impl Surface {
    fn rebuild(&mut self) {
        let s = self;
        (s.min, s.size, s.columns, s.ys) = ([0; 2], [0; 2], vec![], [0; 2]);
        if !s.cells.is_empty() {
            let x0 = s.cells.keys().map(|k| k[0]).min().unwrap();
            let x1 = s.cells.keys().map(|k| k[0]).max().unwrap();
            let z0 = s.cells.keys().map(|k| k[1]).min().unwrap();
            let z1 = s.cells.keys().map(|k| k[1]).max().unwrap();
            s.min = [x0, z0];
            s.size = [x1 - x0 + 1, z1 - z0 + 1];
            s.columns = vec![None; (s.size[0] * s.size[1]) as usize];
            s.ys = [i32::MAX, i32::MIN];
            for (k, ys) in &s.cells {
                let (&bottom, _) = ys.first_key_value().unwrap();
                let (&top, &material) = ys.last_key_value().unwrap();
                s.ys = [s.ys[0].min(bottom), s.ys[1].max(top + 1)];
                s.columns[((k[1] - z0) * s.size[0] + k[0] - x0) as usize] = Some(Column { bottom, top, material });
            }
        }
    }

    /// The column at `key` from its cells.
    fn held(&self, key: [i32; 2]) -> Option<Column> {
        let ys = self.cells.get(&key)?;
        let (&bottom, _) = ys.first_key_value()?;
        let (&top, &material) = ys.last_key_value()?;
        Some(Column { bottom, top, material })
    }

    /// Counts `c` at `key` in (`by` 1) or out of (`by` -1) the extremes.
    fn count(&mut self, key: [i32; 2], c: Option<Column>, by: i32) {
        let Some(c) = c else { return };
        for (counts, v) in [(&mut self.xs, key[0]), (&mut self.zs, key[1]), (&mut self.bottoms, c.bottom), (&mut self.tops, c.top)] {
            if by > 0 { counts.add(v) } else { counts.take(v) }
        }
    }

    /// Writes the columns at `keys` into the surface, or rebuilds it if the box of columns changed.
    fn patch(&mut self, keys: BTreeSet<[i32; 2]>) {
        let x = self.xs.range();
        let z = self.zs.range();
        let s = &*self;
        let same = match (x, z) {
            (Some(x), Some(z)) => s.min == [x.0, z.0] && s.size == [x.1 - x.0 + 1, z.1 - z.0 + 1],
            _ => false,
        };
        if !same {
            return self.rebuild();
        }
        let columns: Vec<_> = keys.into_iter().map(|k| (k, self.held(k))).collect();
        let ys = match (self.bottoms.range(), self.tops.range()) {
            (Some(b), Some(t)) => [b.0, t.1 + 1],
            _ => [i32::MAX, i32::MIN],
        };
        let s = self;
        // A key outside the box has no column (else the box would have changed): a change
        // clearing a cell already empty there writes nothing.
        let inside = |k: [i32; 2]| (0..2).all(|a| (s.min[a]..s.min[a] + s.size[a]).contains(&k[a]));
        for (k, c) in columns.into_iter().filter(|(k, _)| inside(*k)) {
            s.columns[((k[1] - s.min[1]) * s.size[0] + k[0] - s.min[0]) as usize] = c;
        }
        s.ys = ys;
    }
}

impl Layout for Surface {
    type By = geometry::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let key = [cell[0], cell[2]];
        self.count(key, self.held(key), -1);
        if material == 0 {
            if let Some(ys) = self.cells.get_mut(&key) {
                ys.remove(&cell[1]);
                if ys.is_empty() {
                    self.cells.remove(&key);
                }
            }
        } else {
            self.cells.entry(key).or_default().insert(cell[1], material);
        }
        self.count(key, self.held(key), 1);
    }
    fn settle(&mut self, changes: &Self::By) {
        if self.patch {
            self.patch(changes.iter().map(|c| [c.cell[0], c.cell[2]]).collect())
        } else {
            self.rebuild()
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let header = [s.min[0], s.min[1], s.size[0], s.size[1], s.ys[0], s.ys[1]].map(|v| v as u32).to_vec();
        let columns = s
            .columns
            .iter()
            .flat_map(|c| c.map_or([0; 3], |c| [c.bottom as u32, c.top as u32, c.material as u32]))
            .collect();
        vec![header, columns]
    }
    /// The heightfield at output 0, the volume it fills at output 1.
    fn give(io: &mut Io, port: usize, surface: Arc<Surface>) {
        match port {
            0 => heightfield::give(io, port, surface),
            _ => voxel_volume::give(io, port, surface),
        }
    }
}

/// The surface and a count of the updates that changed it.
pub type Node = Kept<Surface>;

/// Its heightfield, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn heightfield(node: &Node) -> Arc<Surface> {
    node.volume()
}

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn filled(node: &Node) -> Arc<Surface> {
    node.volume()
}

/// The declaration of the technique `top_surface` (a component of its own, in `components/`), made here
/// once for it and for this type's generator [`component`].
pub fn technique() -> Component {
    let kept = kept::component_of::<Surface>(
        "The world's top surface: one solid column per (x, z), lowest to highest cell, of the highest cell's material.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous(),
        vec![heightfield::port("heightfield"), voxel_volume::port("filled")],
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{heightfield, filled}"))],
    );
    Component {
        knobs: vec![KnobDecl {
            name: "update",
            default: Some(1.0),
            doc: "1 patches the columns changed (rebuilding when their box changes), 0 rebuilds on any change",
            modes: &[Mode { value: 1.0, name: "patch" }, Mode { value: 0.0, name: "rebuild" }],
            ..KnobDecl::NONE
        }],
        new: mr_core::node_maker(|k: &Knobs| {
            Box::new(Kept::new(Surface { patch: k.get("update") != 0.0, ..Surface::default() }))
        }),
        ..kept
    }
}

pub type Is<'s> = crate::nodes::changes_surface::ChangesSurface<'s>;

/// The generator of heightfields with code on every device the technique has, for the checks where no
/// reference of a node type giving the type has code where the input is read (a GPU): the
/// technique `top_surface` itself, its one declaration ([`technique`]), as a generator. It may be
/// trusted because it is that technique: its own check against its reference vouches for it.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..technique() }
}
