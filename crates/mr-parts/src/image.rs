//! An image the program outside shows or saves: the codes of a display, red, green and blue, row
//! by row from the top left; what is seen of a value before it is one; and the linear colour
//! fields hold.
use std::{fs, io, path::Path};

use crate::display::Display;

/// Colour: the kind of information a colour of any form carries, declared once here with the
/// colour types ([`mr_core::Category::carrying`]); the features changing what is seen concern it
/// ([`crate::featured`]).
pub const COLOUR: mr_core::Kind =
    mr_core::Kind { name: "colour", doc: "what is seen at a place: red, green and blue, of any form" };

/// A linear colour: red, green and blue in linear light, in the form colour leaves the renderer:
/// linear and signed, 1.0 the full white of SDR, below zero a colour outside the primaries (kept),
/// clipped above at 2^headroom by the shading and lighting that make it; the precision,
/// bits after the point, is a floor its numbers exceed (no rounding in the structure). Held as the core's three numbers (`x`, `y`, `z` for red, green, blue), read as them by deref.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(transparent)]
pub struct Rgb(pub mr_core::Vec3);

impl std::ops::Deref for Rgb {
    type Target = mr_core::Vec3;
    #[inline]
    fn deref(&self) -> &mr_core::Vec3 {
        &self.0
    }
}

impl std::ops::DerefMut for Rgb {
    #[inline]
    fn deref_mut(&mut self) -> &mut mr_core::Vec3 {
        &mut self.0
    }
}

impl From<mr_core::Vec3> for Rgb {
    #[inline]
    fn from(c: mr_core::Vec3) -> Rgb {
        Rgb(c)
    }
}

impl From<Rgb> for mr_core::Vec3 {
    #[inline]
    fn from(c: Rgb) -> mr_core::Vec3 {
        c.0
    }
}

/// The step a channel of magnitude `m` is measured in: the last bit of an f32 of that size, and
/// below 1 that of 1 ([`f32::EPSILON`]). Infinite for an infinite `m`.
fn last_bit(m: f32) -> f64 {
    // The power of two at or below it: its exponent alone.
    let power = f32::from_bits(m.max(1.0).to_bits() & 0x7f80_0000);
    f64::from(f32::EPSILON) * f64::from(power)
}

/// Stored as the core's three numbers, in the same words and fields, measured as they are; named
/// `Rgb` in code of every API holding words, which declares it as its form of the core's vector.
impl mr_core::Element for Rgb {
    const WORDS: usize = 3;
    const TYPES: &'static [mr_core::ApiType] = &[];
    const SHARED: Option<&'static str> = Some("Rgb");
    const CATEGORY: mr_core::Category =
        mr_core::Category::new("colours", "Red, green and blue in linear light, unbounded.")
            .carrying(&[COLOUR]);
    const FIELDS: &'static [mr_core::Field] = <mr_core::Vec3 as mr_core::Element>::FIELDS;
    /// A field of colours' generators (in the field type's own `generators/`): patterns
    /// picked by hand, random channels, and those as shading leaves their low bits; and, for
    /// what comes nearer to its truth alone, a scene seen by one ray per pixel with that truth.
    const GENERATORS: &'static [&'static str] = &["picked_colours", "random_colours", "shaded_colours", "scene_colours"];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        self.0.write(out)
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Rgb(mr_core::Vec3::read(w))
    }
    /// Per channel, in steps of the last bit of the larger of its magnitudes, a channel below 1
    /// in those of 1 ([`last_bit`]): a channel near 0 is a sum rounded in the steps of the
    /// others, so its own finer steps say nothing of the error.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<mr_core::Difference>> = Some(|a, b| {
        ["x", "y", "z"]
            .into_iter()
            .zip(a.0.iter().zip(b.0))
            .filter(|(_, (x, y))| x.to_bits() != y.to_bits())
            .map(|(kind, (x, y))| {
                let d = (f64::from(*x) - f64::from(y)).abs() / last_bit(x.abs().max(y.abs()));
                let steps = if d.is_nan() { u64::MAX } else { d.ceil() as u64 };
                mr_core::Difference { kind, steps: Some(steps) }
            })
            .collect()
    });
    // Written in a form: light saturated at 2^headroom, the knob needing recompilation
    // `headroom` reaching the writer (none: 0, full white), and asked right to `precision` bits
    // after the point, which changes none of its code; each API's code of it stands in
    // that API's extension.
    const FORM: Option<&'static [(&'static str, f64)]> = Some(&[("headroom", 0.0), ("precision", ASKED)]);
    const FORM_LACKS: fn(&[f64]) -> Option<String> = |k| {
        let (headroom, precision) = (k[0], k[1]);
        if headroom > f64::from(HIGHEST) {
            return Some(format!("`headroom` is {headroom}, above the largest a colour is written with, {HIGHEST}"));
        }
        // The values just below 2^headroom are 2^(headroom - 24) apart.
        let held = f64::from(f32::MANTISSA_DIGITS) - headroom;
        (precision > held).then(|| format!("`precision` {precision} is above the {held} bits after the point a colour holds at `headroom` {headroom}"))
    };
    /// Half a step of the precision, 2^-(precision + 1), in the steps [`last_bit`] gives at the
    /// largest value, 2^headroom: 2^(headroom - 23).
    const FORM_LEAVES: fn(&[f64]) -> Option<u64> = |k| Some((f64::from(f32::MANTISSA_DIGITS) - 2.0 - k[0] - k[1]).exp2() as u64);
}

/// The largest headroom, in bits, code is compiled for : 16 times full white. A
/// view stating more is refused when its structure is compiled, by the form of the colour.
pub const HIGHEST: u32 = 4;

/// The precision, in bits after the point, asked where nothing else is said.
pub const ASKED: f64 = 8.0;

/// What is seen of a value: linear colours over a grid, row by row from the top left, in the
/// common form, before any display.
pub struct Seen<'a> {
    pub w: u32,
    pub h: u32,
    pub colours: Box<dyn Iterator<Item = Rgb> + 'a>,
}

impl Seen<'_> {
    /// As `display` shows it, 1.0 being `white` cd/m2: each colour through the one mapping to a
    /// display. A `C` holds one of the display's codes.
    pub fn on<C: TryFrom<u32>>(self, display: &Display, white: f64) -> Image<C> {
        Image { w: self.w, h: self.h, rgb: self.colours.map(|c| display.codes(white, c.0)).collect() }
    }

    /// As the program's SDR display shows it, [`Display::SDR`] at the default white point.
    pub fn image(self) -> Image {
        self.on(&Display::SDR, crate::display::WHITE_POINT)
    }
}

/// An image in a display's codes, each held by a `C`: a byte for SDR, which alone is saved, 16
/// bits for the wider codes of HDR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image<C = u8> {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<[C; 3]>,
}

impl Image {
    /// Of linear colours, row by row, as the program's SDR display shows them ([`Seen::image`]).
    pub fn of(w: u32, h: u32, colours: impl Iterator<Item = Rgb>) -> Image {
        Seen { w, h, colours: Box::new(colours) }.image()
    }

    /// Saves as binary PPM.
    pub fn save_ppm(&self, path: &Path) -> io::Result<()> {
        let mut bytes = format!("P6\n{} {}\n255\n", self.w, self.h).into_bytes();
        bytes.extend(self.rgb.iter().flatten());
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, bytes)
    }

    /// The share of pixels equal to `other`'s, 0..1; 0 when the sizes differ. The first, crude
    /// measure of ideal-ness against a reference.
    pub fn matching(&self, other: &Image) -> f64 {
        if (self.w, self.h) != (other.w, other.h) || self.rgb.is_empty() {
            return 0.0;
        }
        let same = self.rgb.iter().zip(&other.rgb).filter(|(a, b)| a == b).count();
        same as f64 / self.rgb.len() as f64
    }
}

/// A colour of 8 bits each of red, green and blue (0 to 255), packed in one word, red in the low
/// byte, then green, then blue; the high byte is 0. A level is a 255th of the full white of SDR in
/// linear light, as the colour it is made of ([`Rgb8::dithered`]). Two differ per channel by how
/// many levels apart.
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

/// The colour seen: each level over 255, in linear light.
impl From<Rgb8> for Rgb {
    #[inline]
    fn from(c: Rgb8) -> Rgb {
        Rgb(c.levels().map(|level| f32::from(level) / 255.0))
    }
}
