//! A heightfield: the world as solid columns standing on a grid of (x, z) cells, one material
//! per column.
use std::sync::Arc;

use crate::indirect::Indirect;

use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port};

/// One column: the cells `bottom..=top` at its (x, z) are solid, all of `material` (never 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub bottom: i32,
    pub top: i32,
    pub material: u16,
}

pub trait Heightfield {
    /// An (x, z) box holding every column, perhaps larger (a tighter box only saves work):
    /// `(min, max)`, max exclusive. Empty when any `max <= min`.
    fn bounds(&self) -> ([i32; 2], [i32; 2]);
    /// The column at `(x, z)`, if any.
    fn column(&self, x: i32, z: i32) -> Option<Column>;
}

/// For references: every cell of every column, in (z, y, x) order, with its material.
pub fn cells<H: Heightfield + ?Sized>(h: &H) -> Vec<([i32; 3], u16)> {
    let (lo, hi) = h.bounds();
    let mut cells = vec![];
    for z in lo[1]..hi[1] {
        for x in lo[0]..hi[0] {
            if let Some(c) = h.column(x, z) {
                cells.extend((c.bottom..=c.top).map(|y| ([x, y, z], c.material)));
            }
        }
    }
    cells.sort_by_key(|(c, _)| [c[2], c[1], c[0]]);
    cells
}

/// What a heightfield edge carries.
pub type Value = Arc<dyn Heightfield + Send + Sync>;

/// A reference to one calls it (code built together holds its providers' values so).
impl<T: Heightfield + ?Sized> Heightfield for &T {
    #[inline]
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        (**self).bounds()
    }
    #[inline]
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        (**self).column(x, z)
    }
}

/// A shared one calls it.
impl<T: Heightfield + ?Sized> Heightfield for Arc<T> {
    #[inline]
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        (**self).bounds()
    }
    #[inline]
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        (**self).column(x, z)
    }
}

/// Its dynamic form: each call counted.
impl<T: Heightfield> Heightfield for Indirect<T> {
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        self.tick();
        self.0.bounds()
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        self.tick();
        self.0.column(x, z)
    }
}

/// Hands `value`, a provider's own heightfield (what its element function makes), over on output
/// `port` as its dynamic form.
#[inline]
pub fn give<T: Heightfield + Send + Sync + 'static>(io: &mut mr_core::Io, port: usize, value: T) {
    io.put::<Value>(port, crate::indirect::shared(value, io.open_calls()));
}

/// The heightfield carried, as its dynamic form (scalar code calling it at run time).
#[inline]
pub fn open(v: &Value) -> &(dyn Heightfield + Send + Sync) {
    &**v
}

/// A port carrying a heightfield. In WGSL a heightfield provides
/// `fn $self.PORT.bounds_min() -> vec2<i32>`, `fn $self.PORT.bounds_max() -> vec2<i32>` (x, z; max
/// exclusive) and `fn $self.PORT.column(x: i32, z: i32) -> Column` (material 0: no column there).
/// Its empty value: no column (empty bounds).
pub fn port(name: &'static str) -> Port {
    declared_port(name).generated_after_references(&["top_heights"])
}

/// The type's port as declared, but for its generators, which [`port`] adds.
fn declared_port(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new(
        "heightfields",
        "The world as solid columns standing on a grid of cells, one material each.",
    )).code("scalar", concat!(module_path!(), "::{open}")).code(
        "wgsl",
        "struct Column { bottom: i32, top: i32, material: u32 }\n\
         // A heightfield provides: fn $self.PORT.bounds_min() -> vec2<i32>, fn $self.PORT.bounds_max() -> vec2<i32>\n\
         // (x, z; max exclusive; holds every column; empty when any max <= min), fn $self.PORT.column(x: i32, z: i32) -> Column\n\
         // (material 0: no column)\n",
    )
    .empty(mr_core::Empty {
        native: || Box::new(Arc::new(NoColumn) as Value),
        code: &[(
            "wgsl",
            "fn $self.value.bounds_min() -> vec2<i32> { return vec2<i32>(0); }\n\
             fn $self.value.bounds_max() -> vec2<i32> { return vec2<i32>(0); }\n\
             fn $self.value.column(x: i32, z: i32) -> Column {\n    var none: Column;\n    return none;\n}\n",
        )],
        offers: &[],
    })
}

/// The empty heightfield: no column.
struct NoColumn;

impl Heightfield for NoColumn {
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        ([0; 2], [0; 2])
    }
    fn column(&self, _: i32, _: i32) -> Option<Column> {
        None
    }
}

/// What a heightfield says of one (x, z), as a probe stores it: the place, its column (all 0
/// when none), and 1 in `stray` if there is a column outside the bounds (which breaks the
/// bounds' rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub at: [i32; 2],
    pub bottom: i32,
    pub top: i32,
    pub material: u32,
    pub stray: u32,
}

const SAMPLE_WGSL: &str = "struct ColumnSample { x: i32, z: i32, bottom: i32, top: i32, material: u32, stray: u32 }\n";

impl Element for Sample {
    const CATEGORY: Category = Category::new(
        "column samples",
        "A column of a heightfield: its cell, its extent and its material.",
    );
    const WORDS: usize = 6;
    const FIELDS: &'static [Field] = &[
        Field { name: "x", word: 0, number: Number::I32 },
        Field { name: "z", word: 1, number: Number::I32 },
        Field { name: "bottom", word: 2, number: Number::I32 },
        Field { name: "top", word: 3, number: Number::I32 },
        Field { name: "material", word: 4, number: Number::U32 },
        Field { name: "stray", word: 5, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "ColumnSample", decls: SAMPLE_WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend([self.at[0] as u32, self.at[1] as u32, self.bottom as u32, self.top as u32, self.material, self.stray]);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Sample { at: [w[0] as i32, w[1] as i32], bottom: w[2] as i32, top: w[3] as i32, material: w[4], stray: w[5] }
    }
    /// Another place asked, a wrong column (bottom, top or material), a stray told apart.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let column = |s: &Self| (s.bottom, s.top, s.material);
        [("wrong place", a.at != b.at), ("wrong column", column(a) != column(b)), ("stray", a.stray != b.stray)]
            .into_iter()
            .filter(|(_, differ)| *differ)
            .map(|(kind, _)| Difference { kind, steps: None })
            .collect()
    });
}

/// For known answers: a heightfield of given columns within given bounds.
pub struct Given {
    pub bounds: ([i32; 2], [i32; 2]),
    pub columns: Vec<([i32; 2], Column)>,
}

impl Heightfield for Given {
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        self.bounds
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        self.columns.iter().find(|(at, _)| *at == [x, z]).map(|(_, c)| *c)
    }
}

/// For known answers: (x, z) asked with the column expected there (`None`: none); the bounds
/// must hold every column (they may be larger).
pub fn answers(asked: Vec<([i32; 2], Option<Column>)>) -> mr_core::known::Expect {
    mr_core::known::Expect::asked(move |h: &Value| {
        let (lo, hi) = h.bounds();
        let mut differ = vec![];
        for &(at, want) in &asked {
            let got = h.column(at[0], at[1]);
            if got != want {
                differ.push(format!("column {at:?}: {got:?}, expected {want:?}"));
            }
            if want.is_some() && !(0..2).all(|a| lo[a] <= at[a] && at[a] < hi[a]) {
                differ.push(format!("column {at:?} outside the bounds {lo:?}..{hi:?}"));
            }
        }
        differ
    })
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating graphs), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/heightfield.rs"));
}

