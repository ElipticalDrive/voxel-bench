//! The colours of a world's materials, as the world ideally looks: a list of items, the colour
//! of material `k` (1 and up; 0 is empty space, which has none) at index `k` - 1. A material past
//! the end of the list has the list's last colour; an empty list colours nothing (black). Each
//! colour is red, green and blue, 0 to 1 for what a white light shows as white.
pub(crate) mod patterned;
pub mod levels;
pub mod pictures;
mod seen;
pub use seen::Seen;
pub(crate) use seen::{level_texel_wgsl, seen_code, seen_holdings, seen_ports, seen_reads, seen_wgsl};
pub(crate) mod sheet;
pub mod transmission;

use std::sync::Arc;

use mr_core::{ApiType, Category, Difference, Element, Field, Number, Parts, Port, Stored, TypePart, Vec3, measure_of};

/// The materials as a whole; never a value of its own (its members are).
pub(crate) struct Materials;

const PARTS: &[TypePart] = &[
    TypePart { name: "colours", doc: "the colour of each material", needs: &[] },
    TypePart { name: "pictures", doc: "the texture map and each block face's texture in it", needs: &[] },
    TypePart { name: "transmission", doc: "the share of light each material lets through, times its texture's where it maps one, per colour", needs: &[] },
];

fn variant(held: u32) -> Port {
    match held {
        1 => port(""),
        2 => pictures::port(""),
        4 => transmission::port(""),
        _ => Port::of::<Materials>("").category(Category::new("world materials", "The materials' colours, their pictures and the light they let through.")),
    }
}

/// The materials as the world's member: its members `colours`, `pictures` and `transmission`.
pub fn members() -> Port {
    variant(0).parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: &[], members: true, input_knobs: &[] })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub colour: Vec3,
}

/// A world whose materials look the same every value: what [`feed`] needs of it.
pub trait Coloured {
    /// The colour of material 1, 2, ... (a material past the end has the last one).
    const COLOURS: &'static [[f32; 3]];
    /// The colours of the settings' values: [`Coloured::COLOURS`], unless a world's colours
    /// depend on its settings.
    fn colours(_: &[f64]) -> Vec<[f32; 3]> {
        Self::COLOURS.to_vec()
    }
}

/// The materials of a world stating `W` of its own, as their members' values: their colours
/// ([`feed`]), their pictures and the light they let through ([`transmission::feed`]).
pub fn member<W: super::Own>(path: &str) -> Option<crate::NewFeed> {
    let colours = |p: &str| crate::feed::leaf(p, feed::<W>);
    crate::feed::member(path, PARTS, &[colours, |p| crate::feed::leaf(p, W::PICTURES), |p| crate::feed::leaf(p, transmission::feed::<W>)])
}

/// The colours of a [`Coloured`] world's materials, each value.
pub fn feed<C: Coloured>(values: &[f64]) -> crate::Feed {
    let colours = C::colours(values);
    Box::new(move || {
        let mut out = vec![];
        colours.iter().for_each(|&colour| Material { colour }.write(&mut out));
        out
    })
}

/// What WGSL code sees of a material.
const WGSL: &str = "struct Material { r: f32, g: f32, b: f32 }\n";

impl Element for Material {
    const CATEGORY: Category =
        Category::new("materials", "The colour of one material.");
    const WORDS: usize = 3;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Material", decls: WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        self.colour.write(out);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Material { colour: Vec3::read(w) }
    }
    /// Per component of the colour, its rounding steps.
    const FIELDS: &'static [Field] = &[
        Field { name: "r", word: 0, number: Number::F32 },
        Field { name: "g", word: 1, number: Number::F32 },
        Field { name: "b", word: 2, number: Number::F32 },
    ];
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| (Vec3::MEASURE.expect("measured"))(&a.colour, &b.colour));
}

/// What a materials edge carries.
pub type Value = Arc<Vec<Material>>;

/// The colour of `material` (not 0) by the list `list`, as the type states it.
pub fn colour(list: &[Material], material: u16) -> Vec3 {
    let k = (material as usize).saturating_sub(1);
    list.get(k).or(list.last()).map_or([0.0; 3], |m| m.colour)
}

/// A port carrying materials; stored, one `Material` per item.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new(
        "materials",
        "The colour of each of a world's materials.",
    )).stored(Stored {
        types: Material::TYPES,
        measure: measure_of::<Material>(),
        fields: Material::FIELDS,
        ..Stored::new(Material::WORDS, upload, download)
    })
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mut out = vec![];
    for m in v.downcast_ref::<Value>().expect("materials").iter() {
        m.write(&mut out);
    }
    out
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let list = words.as_chunks::<3>().0.iter().map(|w| Material::read(w)).collect();
    Box::new(Arc::new(list) as Value)
}

/// Textures are shown as a sheet of the materials' faces ([`sheet`]).
pub fn observers() -> Vec<crate::Observer> {
    vec![crate::Observer { ty: std::any::TypeId::of::<pictures::Value>(), image: sheet::image }]
}
