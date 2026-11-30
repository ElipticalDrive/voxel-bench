//! A storage keeping the world's top surface: every (x, z) column of the world becomes one solid
//! column from its lowest to its highest non-empty cell, of the highest cell's material. Gives
//! it as a heightfield and as the voxel volume it fills (what a ray cast of the heightfield
//! sees). Overhangs and holes are filled: a world without them is kept exactly.
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    heightfield::{self, Column, Heightfield},
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The columns over a dense (x, z) box.
#[derive(Default)]
struct Surface {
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

#[derive(Default)]
struct Node {
    /// Non-empty cells per (x, z), by height.
    cells: BTreeMap<[i32; 2], BTreeMap<i32, u16>>,
    surface: Arc<Surface>,
    /// How many times the surface was rebuilt.
    version: u64,
}

impl Node {
    fn rebuild(&mut self) {
        let mut s = Surface::default();
        if !self.cells.is_empty() {
            let x0 = self.cells.keys().map(|k| k[0]).min().unwrap();
            let x1 = self.cells.keys().map(|k| k[0]).max().unwrap();
            let z0 = self.cells.keys().map(|k| k[1]).min().unwrap();
            let z1 = self.cells.keys().map(|k| k[1]).max().unwrap();
            s.min = [x0, z0];
            s.size = [x1 - x0 + 1, z1 - z0 + 1];
            s.columns = vec![None; (s.size[0] * s.size[1]) as usize];
            s.ys = [i32::MAX, i32::MIN];
            for (k, ys) in &self.cells {
                let (&bottom, _) = ys.first_key_value().unwrap();
                let (&top, &material) = ys.last_key_value().unwrap();
                s.ys = [s.ys[0].min(bottom), s.ys[1].max(top + 1)];
                s.columns[((k[1] - z0) * s.size[0] + k[0] - x0) as usize] = Some(Column { bottom, top, material });
            }
        }
        self.surface = Arc::new(s);
        self.version += 1;
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                for c in changes.iter() {
                    let key = [c.cell[0], c.cell[2]];
                    if c.material == 0 {
                        if let Some(ys) = self.cells.get_mut(&key) {
                            ys.remove(&c.cell[1]);
                            if ys.is_empty() {
                                self.cells.remove(&key);
                            }
                        }
                    } else {
                        self.cells.entry(key).or_default().insert(c.cell[1], c.material);
                    }
                }
                if !changes.is_empty() {
                    self.rebuild();
                }
            }
            1 => io.put::<heightfield::Value>(0, self.surface.clone()),
            _ => io.put::<voxel_volume::Value>(1, self.surface.clone()),
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let s = &self.surface;
        let header = [s.min[0], s.min[1], s.size[0], s.size[1], s.ys[0], s.ys[1]].map(|v| v as u32).to_vec();
        let columns = s
            .columns
            .iter()
            .flat_map(|c| c.map_or([0; 3], |c| [c.bottom as u32, c.top as u32, c.material as u32]))
            .collect();
        vec![header, columns]
    }
}

pub fn component() -> Component {
    let open = |name, port, apis| FnDecl {
        name,
        domain: Domain::Open,
        reads: vec![Read::State],
        writes: vec![Write::Output { port, how: Out::Callable }],
        pure: true,
        apis,
    };
    Component {
        doc: "The world's top surface: one solid column per (x, z), lowest to highest cell, of the highest cell's material.",
        inputs: vec![world_changes::port("changes")],
        outputs: vec![heightfield::port("heightfield"), voxel_volume::port("filled")],
        knobs: vec![],
        functions: vec![
            FnDecl {
                name: "update",
                domain: Domain::Once,
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
            },
            open("heightfield", 0, vec!["scalar", "wgsl"]),
            open("filled", 1, vec!["scalar", "wgsl"]),
        ],
        new: |_| Box::<Node>::default(),
        code: vec![("wgsl", WGSL)],
    }
}
