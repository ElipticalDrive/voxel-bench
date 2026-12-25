//! A voxel volume: answers which material fills any cell. Material 0 is empty; every cell
//! outside the bounds is empty.
use std::sync::Arc;

use crate::indirect::Indirect;

use mr_core::{ApiType, Category, Cursor, Difference, Element, Field, Number, Port, TypeFn};

pub mod dag;
pub(crate) mod gapped;
pub mod kept;
#[cfg(feature = "planted")]
pub mod planted;
pub(crate) mod octants;
pub(crate) mod pointer_tree;
pub(crate) mod stepping;
#[cfg(test)]
pub(crate) mod agree;

pub trait VoxelVolume {
    /// A box holding every non-empty cell, perhaps larger (a tighter box only saves work):
    /// `(min, max)`, max exclusive. Empty when
    /// any `max <= min`. After a batch of changes bringing cells outside it, the box and the
    /// memory laid over it are those of the cells now held, up to a constant factor, not of
    /// every cell ever held (a storage updating in place on a device: once it next grows).
    fn bounds(&self) -> ([i32; 3], [i32; 3]);
    /// The material of `cell`.
    fn material(&self, cell: [i32; 3]) -> u16;
    /// Optional, only for speed ([`EMPTY`]): `true` only if every cell of the box `lo..hi`
    /// (max exclusive) is empty. The default, `false` ("cannot say"), is always right.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let _ = (lo, hi);
        false
    }
    /// The side, in cells, of the aligned cubes [`VoxelVolume::empty`] answers best at
    /// ([`EMPTY_SIDE`]): a power of two, its own brick's where it has one. A reader asking
    /// `empty` of aligned cubes asks them of this side; the default is [`DEFAULT_SIDE`].
    fn empty_side(&self) -> i32 {
        DEFAULT_SIDE
    }
    /// With a cursor ([`CURSOR`]): [`VoxelVolume::material`], resuming from where the last
    /// call with `at` left it. A provider not offering a cursor restarts every time.
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        let _ = at;
        self.material(cell)
    }
    /// With a cursor: [`VoxelVolume::empty`], resuming as [`VoxelVolume::material_at`].
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        let _ = at;
        self.empty(lo, hi)
    }
}

/// The cursor (a position a lookup hands back and the next takes; [`mr_core::Cursor`]): a
/// provider offering it (`.offers("cursor")`) gives `material_at` and, if it offers `empty`,
/// `empty_at`, each taking it; in WGSL its type `$self.PORT.cursor` (zero words: the start)
/// and `fn $self.PORT.material_at(cell: vec3<i32>, at: ptr<function, $self.PORT.cursor>) ->
/// u32`, `fn $self.PORT.empty_at(lo: vec3<i32>, hi: vec3<i32>, at: ptr<function,
/// $self.PORT.cursor>) -> bool`. A reader chooses its code with it or without; there is no
/// adapter (without a cursor, the reader's code without it is the one that costs nothing).
pub(crate) const CURSOR: TypeFn = TypeFn { name: "cursor", ..TypeFn::NONE };

/// [`DEFAULT_SIDE`], as a macro, so that the WGSL default says the same number.
macro_rules! default_side {
    () => {
        4
    };
}
/// The side a storage stating none answers `empty` at ([`VoxelVolume::empty_side`]).
const DEFAULT_SIDE: i32 = default_side!();

/// The optional function `empty_side`: the side of the aligned cubes `empty` answers best at
/// ([`VoxelVolume::empty_side`]); a provider offers it (`.offers("empty_side")`) where it has a
/// size of its own; the default says [`DEFAULT_SIDE`]. In WGSL `fn $self.PORT.empty_side() ->
/// i32`.
const EMPTY_SIDE: TypeFn = TypeFn {
    name: "empty_side",
    default: &[("wgsl", concat!("fn $self.PORT.empty_side() -> i32 { return ", default_side!(), "; }\n"))],
    ..TypeFn::NONE
};

/// The optional function `empty` (is this whole box empty?): a provider offers it
/// (`.offers("empty")` on its output) when it answers better than "cannot say"; the default
/// says `false`; the adapter asks [`VoxelVolume::material`] of every cell of the box inside the
/// bounds ([`empty_adapted`]). A reader requiring it is promised only that no box is wrongly
/// said empty: a provider's own may say `false` of an empty box, where the adapter is exact.
pub(crate) const EMPTY: TypeFn = TypeFn {
    name: "empty",
    default: &[("wgsl", "fn $self.PORT.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool { return false; }\n")],
    adapter: &[("wgsl", EMPTY_ADAPTED_WGSL), ("scalar", concat!(module_path!(), "::{giving_empty}"))],
    native: Some(emptied),
};

/// [`EMPTY`]'s adapter in WGSL, as [`empty_adapted`].
const EMPTY_ADAPTED_WGSL: &str = "
fn $self.PORT.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.PORT.bounds_min());
    let b = min(hi, $self.PORT.bounds_max());
    for (var z = a.z; z < b.z; z++) {
        for (var y = a.y; y < b.y; y++) {
            for (var x = a.x; x < b.x; x++) {
                if ($self.PORT.material(vec3<i32>(x, y, z)) != 0u) { return false; }
            }
        }
    }
    return true;
}
";

/// What [`EMPTY`]'s adapter answers: from the volume's other functions, every cell of the box
/// inside the bounds asked its material (slow, always exact).
#[inline]
pub fn empty_adapted<V: VoxelVolume + ?Sized>(v: &V, lo: [i32; 3], hi: [i32; 3]) -> bool {
    let (blo, bhi) = v.bounds();
    let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
    (a[2]..b[2]).all(|z| (a[1]..b[1]).all(|y| (a[0]..b[0]).all(|x| v.material([x, y, z]) == 0)))
}

/// A volume giving [`EMPTY`] by its adapter ([`empty_adapted`]), all else as the one inside does.
pub struct Emptied<V>(V);

impl<V: VoxelVolume> VoxelVolume for Emptied<V> {
    #[inline]
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.0.bounds()
    }
    #[inline]
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.0.material(cell)
    }
    #[inline]
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        empty_adapted(&self.0, lo, hi)
    }
    #[inline]
    fn empty_side(&self) -> i32 {
        self.0.empty_side()
    }
    #[inline]
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        self.0.material_at(cell, at)
    }
}

/// `v` giving `empty` by its adapter: for built code, the scalar adapter of [`EMPTY`].
#[inline]
pub fn giving_empty<V: VoxelVolume>(v: V) -> Emptied<V> {
    Emptied(v)
}

/// The volume `v` (natively) giving `empty` by its adapter.
fn emptied(v: &mr_core::Value) -> mr_core::Value {
    Box::new(Arc::new(giving_empty(v.downcast_ref::<Value>().expect("a voxel volume").clone())) as Value)
}

/// What a voxel-volume edge carries.
pub type Value = Arc<dyn VoxelVolume + Send + Sync>;

/// A reference to one calls it (code built together holds its providers' values so).
impl<T: VoxelVolume + ?Sized> VoxelVolume for &T {
    #[inline]
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (**self).bounds()
    }
    #[inline]
    fn material(&self, cell: [i32; 3]) -> u16 {
        (**self).material(cell)
    }
    #[inline]
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        (**self).empty(lo, hi)
    }
    #[inline]
    fn empty_side(&self) -> i32 {
        (**self).empty_side()
    }
    #[inline]
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        (**self).material_at(cell, at)
    }
    #[inline]
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        (**self).empty_at(lo, hi, at)
    }
}

/// A shared one calls it.
impl<T: VoxelVolume + ?Sized> VoxelVolume for Arc<T> {
    #[inline]
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (**self).bounds()
    }
    #[inline]
    fn material(&self, cell: [i32; 3]) -> u16 {
        (**self).material(cell)
    }
    #[inline]
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        (**self).empty(lo, hi)
    }
    #[inline]
    fn empty_side(&self) -> i32 {
        (**self).empty_side()
    }
    #[inline]
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        (**self).material_at(cell, at)
    }
    #[inline]
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        (**self).empty_at(lo, hi, at)
    }
}

/// Its dynamic form: each call counted.
impl<T: VoxelVolume> VoxelVolume for Indirect<T> {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.tick();
        self.0.bounds()
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.tick();
        self.0.material(cell)
    }
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        self.tick();
        self.0.empty(lo, hi)
    }
    fn empty_side(&self) -> i32 {
        self.tick();
        self.0.empty_side()
    }
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        self.tick();
        self.0.material_at(cell, at)
    }
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        self.tick();
        self.0.empty_at(lo, hi, at)
    }
}

/// The offset of `cell` from the least cell `min` of a box of `size` cells, if it lies inside
/// (the offset a storage over a box indexes by).
#[inline]
pub fn within(cell: [i32; 3], min: [i32; 3], size: [i32; 3]) -> Option<[i32; 3]> {
    let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(min[a]));
    (0..3).all(|a| r[a] >= 0 && r[a] < size[a]).then_some(r)
}

/// The bounds of `cells`, `(min, max)` as [`VoxelVolume::bounds`] says them: the least box
/// holding every cell (zeros when there is none).
pub(crate) fn enclosing(mut cells: impl Iterator<Item = [i32; 3]>) -> ([i32; 3], [i32; 3]) {
    let Some(first) = cells.next() else { return ([0; 3], [0; 3]) };
    let (mut lo, mut hi) = (first, first.map(|v| v + 1));
    for c in cells {
        for a in 0..3 {
            lo[a] = lo[a].min(c[a]);
            hi[a] = hi[a].max(c[a] + 1);
        }
    }
    (lo, hi)
}

/// Hands `value`, a provider's own volume (what its element function makes), over on output
/// `port` as its dynamic form.
#[inline]
pub fn give<T: VoxelVolume + Send + Sync + 'static>(io: &mut mr_core::Io, port: usize, value: T) {
    io.put::<Value>(port, crate::indirect::shared(value, io.open_calls()));
}

/// The volume carried, as its dynamic form (scalar code calling it at run time).
#[inline]
pub fn open(v: &Value) -> &(dyn VoxelVolume + Send + Sync) {
    &**v
}

/// A port carrying a voxel volume. Its empty value: no cell (empty bounds, material 0
/// everywhere).
pub fn port(name: &'static str) -> Port {
    // The grid, with code on every device, offering `empty`; and the cells in an ordered map,
    // offering no optional function.
    declared_port(name).generators(&["dense_volume", "cells_volume"])
}

/// The type's port as declared, but for its generators, which [`port`] adds.
fn declared_port(name: &'static str) -> Port {
    let port = Port::of::<Value>(name).category(Category::new(
        "voxel volumes",
        "Which material fills any cell of the world, 0 for empty.",
    )).type_fn(EMPTY).type_fn(EMPTY_SIDE).type_fn(CURSOR);
    port.code("scalar", concat!(module_path!(), "::{open}")).code("wgsl", 
        "// A voxel volume provides: fn $self.PORT.bounds_min() -> vec3<i32>, fn $self.PORT.bounds_max() -> vec3<i32>\n\
         // (max exclusive; empty when any max <= min), fn $self.PORT.material(cell: vec3<i32>) -> u32\n\
         // and, if it offers `empty`, fn $self.PORT.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool\n\
         // and fn $self.PORT.empty_side() -> i32 (see EMPTY_SIDE);\n\
         // if it offers `cursor`, its type $self.PORT.cursor and the functions taking it (see CURSOR)\n",
    )
    .empty(mr_core::Empty {
        native: || Box::new(Arc::new(NoCell) as Value),
        code: &[(
            "wgsl",
            "fn $self.value.bounds_min() -> vec3<i32> { return vec3<i32>(0); }\n\
             fn $self.value.bounds_max() -> vec3<i32> { return vec3<i32>(0); }\n\
             fn $self.value.material(cell: vec3<i32>) -> u32 { return 0u; }\n",
        )],
        offers: &[],
    })
}

/// The empty volume: no cell.
struct NoCell;

impl VoxelVolume for NoCell {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        ([0; 3], [0; 3])
    }
    fn material(&self, _: [i32; 3]) -> u16 {
        0
    }
}

/// What a volume says of one cell, as a probe stores it: the cell, its material, and 1 in
/// `stray` if the cell is non-empty but outside the bounds (which breaks the bounds' rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub cell: [i32; 3],
    pub material: u32,
    pub stray: u32,
}

const SAMPLE_WGSL: &str = "struct VolumeSample { cx: i32, cy: i32, cz: i32, material: u32, stray: u32 }\n";

impl Element for Sample {
    const CATEGORY: Category =
        Category::new("volume samples", "A cell of a voxel volume and the material filling it.");
    const WORDS: usize = 5;
    const FIELDS: &'static [Field] = &[
        Field { name: "cx", word: 0, number: Number::I32 },
        Field { name: "cy", word: 1, number: Number::I32 },
        Field { name: "cz", word: 2, number: Number::I32 },
        Field { name: "material", word: 3, number: Number::U32 },
        Field { name: "stray", word: 4, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "VolumeSample", decls: SAMPLE_WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.cell.map(|c| c as u32));
        out.push(self.material);
        out.push(self.stray);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Sample { cell: [w[0] as i32, w[1] as i32, w[2] as i32], material: w[3], stray: w[4] }
    }
    /// Another cell asked, a wrong material, a stray told apart.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        [("wrong place", a.cell != b.cell), ("wrong material", a.material != b.material), ("stray", a.stray != b.stray)]
            .into_iter()
            .filter(|(_, differ)| *differ)
            .map(|(kind, _)| Difference { kind, steps: None })
            .collect()
    });
}

/// What a volume's `empty` says of one box, as a probe stores it: the box `lo..hi` (max
/// exclusive), and 1 in `wrong` if it was said empty while holding a non-empty cell by the
/// volume's own `material` (saying "cannot say" of an empty box is always right: the default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxSample {
    pub lo: [i32; 3],
    pub hi: [i32; 3],
    pub wrong: u32,
}

const BOX_SAMPLE_WGSL: &str = "struct VolumeBoxSample { lx: i32, ly: i32, lz: i32, hx: i32, hy: i32, hz: i32, wrong: u32 }\n";

impl Element for BoxSample {
    const CATEGORY: Category = Category::new(
        "volume box samples",
        "A box of cells of a voxel volume and what it says fills it.",
    );
    const WORDS: usize = 7;
    const FIELDS: &'static [Field] = &[
        Field { name: "lx", word: 0, number: Number::I32 },
        Field { name: "ly", word: 1, number: Number::I32 },
        Field { name: "lz", word: 2, number: Number::I32 },
        Field { name: "hx", word: 3, number: Number::I32 },
        Field { name: "hy", word: 4, number: Number::I32 },
        Field { name: "hz", word: 5, number: Number::I32 },
        Field { name: "wrong", word: 6, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "VolumeBoxSample", decls: BOX_SAMPLE_WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.lo.iter().chain(&self.hi).map(|&c| c as u32));
        out.push(self.wrong);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let c = |i: usize| w[i] as i32;
        BoxSample { lo: [c(0), c(1), c(2)], hi: [c(3), c(4), c(5)], wrong: w[6] }
    }
    /// Another box asked, a wrong claim of empty told apart.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        [("wrong box", a.lo != b.lo || a.hi != b.hi), ("wrongly empty", a.wrong != b.wrong)]
            .into_iter()
            .filter(|(_, differ)| *differ)
            .map(|(kind, _)| Difference { kind, steps: None })
            .collect()
    });
}

/// What a walk of lookups with a volume's cursor gave, as a probe stores it: the cell it
/// started at, and how many of its lookups (`material_at`, `empty_at`) answered other than the
/// same lookup without the cursor (`material`, `empty`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkSample {
    pub cell: [i32; 3],
    pub wrong: u32,
}

const WALK_SAMPLE_WGSL: &str = "struct VolumeWalkSample { cx: i32, cy: i32, cz: i32, wrong: u32 }\n";

impl Element for WalkSample {
    const CATEGORY: Category = Category::new(
        "volume walk samples",
        "A cell met on a walk through a voxel volume and its material.",
    );
    const WORDS: usize = 4;
    const FIELDS: &'static [Field] = &[
        Field { name: "cx", word: 0, number: Number::I32 },
        Field { name: "cy", word: 1, number: Number::I32 },
        Field { name: "cz", word: 2, number: Number::I32 },
        Field { name: "wrong", word: 3, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "VolumeWalkSample", decls: WALK_SAMPLE_WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.cell.map(|c| c as u32));
        out.push(self.wrong);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        WalkSample { cell: [w[0] as i32, w[1] as i32, w[2] as i32], wrong: w[3] }
    }
    /// Another walk, lookups with the cursor differing from those without told apart.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        [("wrong place", a.cell != b.cell), ("cursor differs", a.wrong != b.wrong)]
            .into_iter()
            .filter(|(_, differ)| *differ)
            .map(|(kind, _)| Difference { kind, steps: None })
            .collect()
    });
}

/// For known answers: a volume of given cells within given bounds.
pub struct Given {
    pub bounds: ([i32; 3], [i32; 3]),
    pub cells: Vec<([i32; 3], u16)>,
}

impl VoxelVolume for Given {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.bounds
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.cells.iter().find(|(c, _)| *c == cell).map_or(0, |(_, m)| *m)
    }
}

/// For known answers: cells asked with the material expected of each; the bounds must hold
/// every non-empty one (they may be larger).
pub fn answers(asked: Vec<([i32; 3], u16)>) -> mr_core::known::Expect {
    mr_core::known::Expect::asked(move |v: &Value| {
        let (lo, hi) = v.bounds();
        let mut differ = vec![];
        for &(cell, want) in &asked {
            let got = v.material(cell);
            if got != want {
                differ.push(format!("cell {cell:?}: material {got}, expected {want}"));
            }
            if want != 0 && !(0..3).all(|a| lo[a] <= cell[a] && cell[a] < hi[a]) {
                differ.push(format!("cell {cell:?} outside the bounds {lo:?}..{hi:?}"));
            }
        }
        differ
    })
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/voxel_volume.rs"));
}

