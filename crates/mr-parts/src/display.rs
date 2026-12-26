//! The program's one mapping to a display: what the structure gives out, in the common form of the
//! colour (linear light, 1.0 the full white of SDR), turned into the codes a display takes. It
//! applies the display's curve, clips to the headroom the display states and rounds to its codes;
//! it only converts (a tone curve is a post effect, before it). Not a node of any structure: the
//! program runs it after the structure, on whatever it shows or saves.
use mr_core::{BuiltStructure, Library, input};

/// The default white point, in cd/m2: BT.2408's reference white. The view states the user's
/// offset from it; the mapping reads their sum.
pub const WHITE_POINT: f64 = 203.0;

/// The knob by which an input node of a view states the user's offset from [`WHITE_POINT`], in
/// cd/m2.
pub const WHITE: &str = "white";

/// The light of full white in output `output` of `structure`, in cd/m2: the default white point
/// and the user's offset from it, as the view handed in whose picture it is states it (its knob
/// [`WHITE`]); the default where no view reaches it.
pub fn white(structure: &BuiltStructure, lib: &Library, output: &str) -> f64 {
    let offset = |name: String| {
        let node = structure.inputs.iter().find(|i| i.name == name)?;
        let port = input::stored_type(lib, &node.ty).ok()?;
        input::knobs(&port, &node.fields).into_iter().find(|(k, _)| k.knob.name == WHITE).map(|k| k.1)
    };
    WHITE_POINT + crate::chain::viewed(structure, lib, output).into_iter().find_map(offset).unwrap_or(0.0)
}

/// How a display turns its codes into light, read the other way: the code of a light, and the form
/// its codes have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// The sRGB curve (IEC 61966-2-1): linear near black, a 1/2.4 power above. Relative: its full
    /// code, of `bits` bits, is the light at the display's headroom.
    Srgb { bits: u32 },
    /// The perceptual quantizer (SMPTE ST 2084, ITU-R BT.2100). Absolute: its full code, of `bits`
    /// bits, is 10000 cd/m2.
    Pq { bits: u32 },
    /// Codes proportional to light (scRGB, IEC 61966-2-2): half floats, 1.0 being 80 cd/m2.
    /// Signed, so colours outside the primaries keep their values below 0.
    Linear,
}

/// The light of 1.0 in the codes of [`Curve::Linear`], in cd/m2.
pub(crate) const LINEAR_ONE: f32 = 80.0;

/// The largest number a half float holds.
pub(crate) const HALF_MOST: f32 = 65504.0;

/// The perceptual quantizer's constants as its standard gives them: m1, m2, c1, c2, c3.
pub(crate) const PQ: [f32; 5] =
    [2610.0 / 16384.0, 2523.0 / 32.0, 3424.0 / 4096.0, 2413.0 / 128.0, 2392.0 / 128.0];

/// The light of the perceptual quantizer's full code, in cd/m2.
pub(crate) const PQ_FULL: f32 = 10_000.0;

/// `share` (0..1) of the full code of `bits` bits, rounded.
#[inline]
fn whole(share: f32, bits: u32) -> u32 {
    let full = ((1u64 << bits) - 1) as f32;
    (share * full + 0.5) as u32
}

/// The bits of the half float nearest `x`, a tie to the even one; what is past the largest is it.
#[inline]
fn half(x: f32) -> u32 {
    let m = x.abs().min(HALF_MOST);
    // Below 2^-14 its bits count steps of 2^-24; above, they are an f32's without the last 13
    // of the fraction, the exponent's offset 15, not 127.
    let code = if m < 1.0 / 16384.0 {
        (m * 16_777_216.0).round_ties_even() as u32
    } else {
        let b = m.to_bits();
        ((b + 0xfff + ((b >> 13) & 1)) >> 13) - (112 << 10)
    };
    // No code of a negative zero.
    if x < 0.0 && code > 0 { code | 0x8000 } else { code }
}

/// What the mapping needs of a display: its curve, with the form of its codes, and the headroom
/// it states above full white (whole bits; 0: SDR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub curve: Curve,
    pub headroom: u32,
}

impl Display {
    /// The display the program shows and saves with: SDR, 8-bit codes, the sRGB curve (the SDR
    /// display's curve by its definition, applied here once on every way to a screen or a file).
    pub const SDR: Display = Display { curve: Curve::Srgb { bits: 8 }, headroom: 0 };

    /// The bits of one code.
    pub fn bits(&self) -> u32 {
        match self.curve {
            Curve::Srgb { bits } | Curve::Pq { bits } => bits,
            Curve::Linear => 16,
        }
    }

    /// The largest value of the common form the display shows, 2^headroom.
    pub(crate) fn top(&self) -> f32 {
        (1u32 << self.headroom) as f32
    }

    /// The code of one channel of the common form. `white` is the white point in cd/m2 (the
    /// default and the view's offset): the light of 1.0. It scales nothing in the renderer, and
    /// here only places 1.0 on a display whose codes are lights of their own; an SDR display's
    /// full white is the white point, so on it 1.0 is full white whatever `white` is. Values
    /// above the headroom clip to it, and those below 0 to 0 where the codes have no sign; NaN
    /// gives code 0.
    #[inline]
    pub fn code(&self, white: f64, c: f32) -> u32 {
        if c.is_nan() {
            return 0;
        }
        let top = self.top();
        let c = c.clamp(-top, top);
        match self.curve {
            Curve::Srgb { bits } => {
                let light = c.max(0.0) / top;
                whole(if light <= 0.003_130_8 { 12.92 * light } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 }, bits)
            }
            Curve::Pq { bits } => {
                let [m1, m2, c1, c2, c3] = PQ;
                let y = (c.max(0.0) * white as f32 / PQ_FULL).min(1.0).powf(m1);
                whole(((c1 + c2 * y) / (1.0 + c3 * y)).powf(m2), bits)
            }
            Curve::Linear => half(c * white as f32 / LINEAR_ONE),
        }
    }

    /// The codes of three channels, each held by a `C`, which a code of the display must fit.
    #[inline]
    pub fn codes<C: TryFrom<u32>>(&self, white: f64, c: [f32; 3]) -> [C; 3] {
        c.map(|c| C::try_from(self.code(white, c)).ok().expect("the display's codes fit what holds them"))
    }
}
