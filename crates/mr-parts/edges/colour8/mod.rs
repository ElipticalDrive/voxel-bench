//! Colours as a display takes them, carried as a field (one per pixel): [`Rgb8`], declared with
//! the other colour types; here what it is as an element of a value, and the dithering into it.
pub use crate::image::Rgb8;
use mr_core::{ApiType, Category, Difference, Element, Field, Number};

impl Element for Rgb8 {
    const CATEGORY: Category = Category::new(
        "colours of 8 bits",
        "Red, green and blue of 8 bits each, packed in one word.",
    )
    .carrying(&[crate::image::COLOUR]);
    const WORDS: usize = 1;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "u32", decls: "" }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.0);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Rgb8(w[0])
    }
    const FIELDS: &'static [Field] = &[Field { name: "packed", word: 0, number: Number::U32 }];
    /// Per channel, how many levels apart.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let (a, b) = (a.levels(), b.levels());
        ["r", "g", "b"]
            .into_iter()
            .zip(a.into_iter().zip(b))
            .filter(|(_, (x, y))| x != y)
            .map(|(kind, (x, y))| Difference { kind, steps: Some(x.abs_diff(y) as u64) })
            .collect()
    });
}

/// The WGSL of [`Rgb8::dithered`] for a component whose `fn $self.noise(px: vec2<u32>) -> f32` is
/// the threshold at a pixel: `fn $self.dithered(px, screen, c: Rgb) -> u32`, the packed levels.
macro_rules! dithered_wgsl {
    () => {
        concat!(
            "fn $self.channel(c: f32, n: f32) -> u32 {\n",
            "    return u32(min(floor(clamp(c, 0.0, 1.0) * 255.0 + n), 255.0));\n",
            "}\n",
            "fn $self.dithered(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> u32 {\n",
            "    let n = $self.noise(px);\n",
            "    return $self.channel(c.x, n) | ($self.channel(c.y, n) << 8u) | ($self.channel(c.z, n) << 16u);\n",
            "}\n"
        )
    };
}
pub(crate) use dithered_wgsl;
