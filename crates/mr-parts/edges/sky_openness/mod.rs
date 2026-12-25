//! How open the sky is at a point of a surface: the share of the sky's light on the surface's side
//! reaching it, what the surfaces near hide taken away, from 0 (all hidden) to 1, by whatever
//! technique finds it. An open function, asked at any point (already off the face it lies on) with
//! the orientation of the surface there; of a surface with no orientation, 1.
use std::sync::Arc;

use crate::indirect::Indirect;
use mr_core::{ApiType, Category, Difference, Element, ElementPart, Field, Io, Number, Port, TypePart, math::rounding_steps};

/// [`crate::featured::OCCLUSION`] as a member of the set of features a node is made with.
pub struct Occluded;

impl ElementPart for Occluded {
    const PART: TypePart = crate::featured::part(crate::featured::OCCLUSION);
    type Value = ();
    const NONE: () = ();
}

/// What an openness edge answers, as a provider writes it.
pub trait Openness {
    /// How open the sky is at `p` off a surface oriented `n`, for pixel `px` (what a technique
    /// drawing its rays draws them by).
    fn open(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> f32;
}

/// What an openness edge carries.
pub type Value = Arc<dyn Openness + Send + Sync>;

/// A reference to one is asked (code built together holds its providers' values so).
impl<T: Openness + ?Sized> Openness for &T {
    #[inline]
    fn open(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> f32 {
        (**self).open(p, n, px)
    }
}

/// Its dynamic form: each call counted.
impl<T: Openness> Openness for Indirect<T> {
    fn open(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> f32 {
        self.tick();
        self.0.open(p, n, px)
    }
}

/// The openness carried, as its dynamic form (scalar code calling it at run time).
#[inline]
pub fn open(v: &Value) -> &(dyn Openness + Send + Sync + 'static) {
    &**v
}

/// Hands `v`, a provider's own value (what its element function makes), over on output `port` as
/// its dynamic form.
#[inline]
pub fn put<T: Openness + Send + Sync + 'static>(io: &mut Io, port: usize, v: T) {
    io.put::<Value>(port, Arc::new(Indirect(v, io.open_calls().clone())));
}

/// A port carrying how open the sky is. It states no empty value: an openness nobody finds is
/// neither 0 nor 1, so it is never carried late.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .code("scalar", concat!(module_path!(), "::{open}"))
        .code("wgsl", "// How open the sky is provides: fn $self.PORT.open(p: vec3<f32>, n: vec3<f32>, px: vec2<u32>) -> f32\n")
        .category(Category::new("sky openness", "Asked at a point of a surface, how much of the sky's light on its side reaches it."))
        .generators(&["told_openness"])
}

/// What a reader was answered at one point, stored (for probes comparing them).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample(pub f32);

impl Element for Sample {
    const CATEGORY: Category = Category::new("sampled sky openness", "How open the sky was said to be at one point.");
    const WORDS: usize = 1;
    const FIELDS: &'static [Field] = &[Field { name: "open", word: 0, number: Number::F32 }];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "OpennessSample", decls: "struct OpennessSample { open: f32 }\n" }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.0.to_bits());
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Sample(f32::from_bits(w[0]))
    }
    /// In its rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let differs = a.0.to_bits() != b.0.to_bits();
        differs.then(|| Difference { kind: "open", steps: Some(rounding_steps(a.0, b.0)) }).into_iter().collect()
    });
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/sky_openness.rs"));
}
