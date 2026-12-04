//! Colours as a display takes them: red, green and blue of 8 bits each (0 to 255 for 0 to 1),
//! packed in one word, red in the low byte, then green, then blue; the high byte is 0. Carried
//! as a field (one per pixel). Two differ per channel by how many levels apart.
use mr_core::{ApiType, Difference, Element, Field, Number};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgb8(pub u32);

impl Rgb8 {
    /// The colour of the levels `c` (red, green, blue).
    pub const fn of(c: [u8; 3]) -> Rgb8 {
        Rgb8(c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16)
    }
    /// Its levels: red, green, blue.
    pub const fn levels(self) -> [u8; 3] {
        [self.0 as u8, (self.0 >> 8) as u8, (self.0 >> 16) as u8]
    }
}

impl Element for Rgb8 {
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
