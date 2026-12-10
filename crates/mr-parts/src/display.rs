//! The program's one mapping to a display: what the graph gives out, in the common form of the
//! colour (linear light, 1.0 the full white of SDR), turned into the codes a display takes. It
//! applies the display's curve, clips to the headroom the display states and rounds to its codes;
//! it only converts (a tone curve is a post effect, before it). Not a node of any graph: the
//! program runs it after the graph, on whatever it shows or saves.

/// The default white point, in cd/m2: BT.2408's reference white. The view states the user's
/// offset from it; the mapping reads their sum.
pub const WHITE_POINT: f64 = 203.0;

/// How a display turns its codes into light, read the other way: from light relative to the
/// display's full code (0..1) to the share of its full code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// Codes proportional to light: the curve the program has shown with so far.
    Proportional,
    /// The sRGB curve (IEC 61966-2-1): linear near black, a 1/2.4 power above.
    Srgb,
}

impl Curve {
    /// The share of the full code for `light` (0..1 of the display's full code).
    #[inline]
    pub fn encode(self, light: f32) -> f32 {
        match self {
            Curve::Proportional => light,
            Curve::Srgb if light <= 0.003_130_8 => 12.92 * light,
            Curve::Srgb => 1.055 * light.powf(1.0 / 2.4) - 0.055,
        }
    }
}

/// What the mapping needs of a display: its curve, the headroom it states above full white
/// (whole bits; 0: SDR, full white is its full code) and the bits of its codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub curve: Curve,
    pub headroom: u32,
    pub bits: u32,
}

impl Display {
    /// The display the program shows and saves with: SDR, 8-bit codes, codes proportional to
    /// light (the images the program has always made).
    pub const SDR: Display = Display { curve: Curve::Proportional, headroom: 0, bits: 8 };

    /// The code of one channel of the common form. `white` is the white point in cd/m2 (the
    /// default and the view's offset): the light of 1.0. It scales nothing in the renderer, and
    /// here only places 1.0 on a display whose full code is a light of its own; an SDR display's
    /// full white is the white point, so on it 1.0 is full white whatever `white` is. Values
    /// below 0 and above the headroom clip to its ends; NaN gives code 0.
    #[inline]
    pub fn code(&self, white: f64, c: f32) -> u32 {
        let _ = white;
        let top = (1u32 << self.headroom) as f32;
        let light = c.clamp(0.0, top) / top;
        let full = ((1u64 << self.bits) - 1) as f32;
        (self.curve.encode(light) * full + 0.5) as u32
    }

    /// The codes of three channels, for a display of at most 8-bit codes.
    #[inline]
    pub fn rgb8(&self, white: f64, c: [f32; 3]) -> [u8; 3] {
        debug_assert!(self.bits <= 8, "codes of {} bits do not fit a byte", self.bits);
        c.map(|c| self.code(white, c) as u8)
    }
}
