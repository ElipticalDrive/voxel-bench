//! An image the program outside shows or saves: 8-bit RGB, row by row from the top left; and
//! the linear colour fields hold.
use std::{fs, io, path::Path};

use crate::display::Display;

/// Colour: the kind of information a colour of any form carries, declared once here with the
/// colour types ([`mr_core::Category::carrying`]); the features changing what is seen concern it
/// ([`crate::featured`]).
pub const COLOUR: mr_core::Kind =
    mr_core::Kind { name: "colour", doc: "what is seen at a place: red, green and blue, of any form" };

/// A linear colour: red, green and blue in linear light, in the form colour leaves the renderer:
/// linear and signed, 1.0 the full white of SDR, below zero a colour outside the primaries (kept),
/// clipped above at 2^headroom by the shading and lighting that make it ([`Rgb::at`]); the precision,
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
        mr_core::Category::new("colours", "Red, green and blue in linear light, unbounded.")
            .carrying(&[COLOUR]);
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
    });    // Light as written: each channel saturated at 2^headroom, the knob needing recompilation
    // `headroom` reaching the writer (none: 0, full white), below zero kept.
    const FORM: Option<fn(Self, &[f64]) -> Self> = Some(|c, k| {
        let top = (k[0] as u32 as f32).exp2();
        Rgb(c.0.map(|x| x.min(top)))
    });
    const FORM_KNOBS: &'static [(&'static str, f64)] = &[("headroom", 0.0)];
    const FORM_CODE: &'static [(&'static str, &'static str)] = &[(
        "wgsl",
        "fn $form(e: Rgb) -> Rgb {\n    let t = exp2(f32(u32($knob.headroom)));\n    \
         return Rgb(min(e.x, t), min(e.y, t), min(e.z, t));\n}\n",
    )];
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
    match headroom_of(k) {
        0 => make.make::<0>(),
        1 => make.make::<1>(),
        2 => make.make::<2>(),
        3 => make.make::<3>(),
        4 => make.make::<4>(),
        h => panic!("a headroom of {h} bits, above the largest, {HIGHEST}, reached a node"),
    }
}

/// The headroom reaching the node made with `k`: the knob needing recompilation `headroom` of
/// its view (none: 0).
pub fn headroom_of(k: &mr_core::Knobs) -> u32 {
    k.recompiled("headroom").unwrap_or(0.0) as u32
}

/// `$e` with the constant `$h` the headroom reaching the node made with `$k`, as
/// [`by_headroom`] chooses it: `formed!(k, H => Box::new(Node::<H> { .. }))`.
macro_rules! formed {
    ($k:expr, $h:ident => $e:expr) => {
        match $crate::image::headroom_of($k) {
            0 => { const $h: u32 = 0; $e }
            1 => { const $h: u32 = 1; $e }
            2 => { const $h: u32 = 2; $e }
            3 => { const $h: u32 = 3; $e }
            4 => { const $h: u32 = 4; $e }
            h => panic!("a headroom of {h} bits, above the largest, {}, reached a node", $crate::image::HIGHEST),
        }
    };
}
pub(crate) use formed;

/// Code made per set of features `S` (as [`mr_core::PickParts`]) and per headroom `H`, chosen
/// by [`pick_formed`].
pub trait PickFormed {
    type Out;
    fn make<S: mr_core::Set, const H: u32>(self) -> Self::Out;
}

/// `make` made with the set of shape `Shape` holding the features the node made with `k` is
/// made with ([`mr_core::pick_with`]) and for the headroom reaching it ([`by_headroom`]).
pub fn pick_formed<Shape: mr_core::Set, M: PickFormed>(k: &mr_core::Knobs, make: M) -> M::Out {
    struct With<M, const H: u32>(M);
    impl<M: PickFormed, const H: u32> mr_core::PickParts for With<M, H> {
        type Out = M::Out;
        fn make<S: mr_core::Set>(self) -> M::Out {
            self.0.make::<S, H>()
        }
    }
    struct At<'k, M, Shape>(&'k mr_core::Knobs, M, std::marker::PhantomData<Shape>);
    impl<M: PickFormed, Shape: mr_core::Set> AtHeadroom for At<'_, M, Shape> {
        type Out = M::Out;
        fn make<const H: u32>(self) -> M::Out {
            mr_core::pick_with::<Shape, _>(self.0, With::<M, H>(self.1))
        }
    }
    by_headroom(k, At::<M, Shape>(k, make, std::marker::PhantomData))
}

/// The same as [`Rgb::at`] in WGSL, for a node's own code (`concat!`), its headroom the knob
/// needing recompilation `headroom` reaching the node: `$self.at(c: vec3<f32>) -> Rgb`.
macro_rules! at_wgsl {
    () => {
        "
fn $self.at(c: vec3<f32>) -> Rgb {
    let o = min(c, vec3<f32>(exp2(f32($knob.headroom))));
    return Rgb(o.x, o.y, o.z);
}
"
    };
}
pub(crate) use at_wgsl;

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
