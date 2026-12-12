//! Colours as a display takes them: red, green and blue of 8 bits each (0 to 255 for 0 to 1),
//! packed in one word, red in the low byte, then green, then blue; the high byte is 0. Carried
//! as a field (one per pixel). Two differ per channel by how many levels apart.
use mr_core::{ApiType, Category, Difference, Element, Field, Number};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgb8(pub u32);

impl Rgb8 {
    /// The colour of the levels `c` (red, green, blue).
    pub const fn of(c: [u8; 3]) -> Rgb8 {
        Rgb8(c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16)
    }
    /// The colour `c` dithered to 8 bits per channel by the threshold `t` in [0, 1): each channel
    /// taken into [0, 1] becomes the level `floor(255 c + t)`.
    #[inline]
    pub fn dithered(c: &[f32; 3], t: f32) -> Rgb8 {
        Rgb8::of(c.map(|c| (c.clamp(0.0, 1.0) * 255.0 + t).floor().min(255.0) as u8))
    }
    /// Its levels: red, green, blue.
    pub const fn levels(self) -> [u8; 3] {
        [self.0 as u8, (self.0 >> 8) as u8, (self.0 >> 16) as u8]
    }
}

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
