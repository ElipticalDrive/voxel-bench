//! An image the program outside shows or saves: 8-bit RGB, row by row from the top left; and
//! the linear colour fields hold.
use std::{fs, io, path::Path};

use crate::display::Display;

/// A linear colour: red, green and blue in linear light, in the form colour leaves the renderer:
/// linear and signed, 1.0 the full white of SDR, below zero a colour outside the primaries (kept),
/// clipped above at 2^headroom by the shading and lighting that make it ([`Form`]); the precision,
/// bits after the point, is a floor its numbers exceed (no rounding in the graph). Held as the core's three numbers (`x`, `y`, `z` for red, green, blue), read as them by deref.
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

/// Stored as the core's three numbers, in the same words and fields, measured as they are; named
/// `Rgb` in code of every API holding words, which declares it as its form of the core's vector.
impl mr_core::Element for Rgb {
    const WORDS: usize = 3;
    const TYPES: &'static [mr_core::ApiType] = &[];
    const SHARED: Option<&'static str> = Some("Rgb");
    const CATEGORY: mr_core::Category =
        mr_core::Category::new("colours", "Red, green and blue in linear light, unbounded.");
    const FIELDS: &'static [mr_core::Field] = <mr_core::Vec3 as mr_core::Element>::FIELDS;
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        self.0.write(out)
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Rgb(mr_core::Vec3::read(w))
    }
    const MEASURE: Option<fn(&Self, &Self) -> Vec<mr_core::Difference>> = Some(|a, b| {
        <mr_core::Vec3 as mr_core::Element>::MEASURE.map_or(vec![], |m| m(&a.0, &b.0))
    });
}

impl Rgb {
    /// The colour `c` in the form at a headroom of `H` bits, a constant of the code that calls
    /// it: each channel above 2^H saturated at it, below zero kept.
    #[inline]
    pub fn at<const H: u32>(c: mr_core::Vec3) -> Rgb {
        let top = (1u32 << H) as f32;
        Rgb(c.map(|x| x.min(top)))
    }
}

/// The largest headroom, in bits, code is compiled for ([`by_headroom`]): 16 times full white. A
/// view stating more is refused when its graph is compiled (the knob's largest value).
pub const HIGHEST: u32 = 4;

/// Code made for one headroom `H`, chosen by [`by_headroom`].
pub trait AtHeadroom {
    type Out;
    fn make<const H: u32>(self) -> Self::Out;
}

/// `make` compiled for the headroom reaching the node made with `k`, the knob needing
/// recompilation `headroom` of its view (none: 0), at most [`HIGHEST`] (more is refused before).
pub fn by_headroom<M: AtHeadroom>(k: &mr_core::Knobs, make: M) -> M::Out {
    match k.recompiled("headroom").unwrap_or(0.0) as u32 {
        0 => make.make::<0>(),
        1 => make.make::<1>(),
        2 => make.make::<2>(),
        3 => make.make::<3>(),
        4 => make.make::<4>(),
        h => panic!("a headroom of {h} bits, above the largest, {HIGHEST}, reached a node"),
    }
}

/// The form of the colour a node gives out at the headroom reaching it, the knob needing
/// recompilation `headroom` of its view (whole bits above full white; none where none reaches
/// it, as at its default, 0): its top, 2^headroom. Values above the top are clipped to it, values
/// below zero kept. Its WGSL, [`form_wgsl!`], asks the same knob.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    pub top: f32,
}

impl Form {
    /// The form at a headroom of `bits`.
    pub fn at(bits: u32) -> Form {
        Form { top: (bits as f32).exp2() }
    }
    /// The form at the headroom reaching the node made with `k`, asking it.
    pub fn of(k: &mr_core::Knobs) -> Form {
        Form::at(k.recompiled("headroom").unwrap_or(0.0) as u32)
    }
    /// `c` in the form: each channel above the top clipped to it.
    #[inline]
    pub fn clip(self, c: mr_core::Vec3) -> mr_core::Vec3 {
        c.map(|x| x.min(self.top))
    }
}

/// The same as [`Form::clip`] in WGSL, for a node's own code (`concat!`):
/// `$self.form(c: vec3<f32>) -> Rgb`.
macro_rules! form_wgsl {
    () => {
        "
fn $self.form(c: vec3<f32>) -> Rgb {
    let o = min(c, vec3<f32>(exp2(f32($knob.headroom))));
    return Rgb(o.x, o.y, o.z);
}
"
    };
}
pub(crate) use form_wgsl;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<[u8; 3]>,
}

impl Image {
    /// Of linear colours, row by row, as the program's display shows them: each through the one
    /// mapping to a display, [`Display::SDR`] at the default white point.
    pub fn of(w: u32, h: u32, colours: impl Iterator<Item = Rgb>) -> Image {
        let white = crate::display::WHITE_POINT;
        Image { w, h, rgb: colours.map(|c| Display::SDR.rgb8(white, c.0)).collect() }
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
