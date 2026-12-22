//! The sun's place in the sky at an hour of a day, for generators of a day's light: knobs
//! `hour` (0 to 24, fractions allowed, local solar time: 12 the sun's highest), `latitude`
//! (degrees, -90 to 90, north positive) and `day` (of the year, 0 the first of January; 80
//! the March equinox, the default). Axes: +x east, +y up, +z south.
//!
//! The plain solar-position rule: the declination d = 23.44 deg sin(2 pi (day - 80) / 365),
//! the hour angle h = 15 deg (hour - 12), and with the latitude p the direction towards the sun
//! east = -cos d sin h, up = sin p sin d + cos p cos d cos h,
//! north = cos p sin d - sin p cos d cos h,
//! a unit vector by construction (a rotation of the celestial pole's frame); its `up` is the
//! sine of the sun's elevation.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::{Kind, Light};
use mr_core::{Element, InputKnob, KnobDecl, Knobs, Vec3};

/// The day's three numbers: name, default, what it is, its range; the one place of each, read
/// by [`knobs`] and [`INPUT_KNOBS`].
const DAY: [(&str, f64, &str, (f64, f64)); 3] = [
    ("hour", 12.0, "local solar time, 0 to 24 (12: noon)", (0.0, 24.0)),
    ("latitude", 45.0, "degrees north (negative: south), -90 to 90", (-90.0, 90.0)),
    ("day", 80.0, "day of the year from 0 (80: the March equinox)", (0.0, 365.0)),
];

/// The knobs of a day's light: the hour, the latitude, the day of the year.
pub fn knobs() -> Vec<KnobDecl> {
    let decl = |(name, default, doc, range): (&'static str, f64, &'static str, (f64, f64))| {
        KnobDecl { name, default, doc, range: Some(range), ..Default::default() }
    };
    DAY.into_iter().map(decl).collect()
}

/// The day as knobs of the world's input node: the hour, latitude and day the world is shown
/// at, acting on its lights ([`follow`]).
pub(crate) const INPUT_KNOBS: &[InputKnob] = &[input_knob(0), input_knob(1), input_knob(2)];

const fn input_knob(i: usize) -> InputKnob {
    let (name, default, doc, _) = DAY[i];
    InputKnob { name, default, doc, apply: follow, member: "lighting.lights", recompiles: false, most: f64::INFINITY }
}

/// One light of a world's list in its stored form as the day of `knobs` makes it: the light the
/// day feeds, the list's first ([`super::feed`]) where it is a direction light, made the whole
/// [`sun_light`] of that day at its own size; every other light, the world's own of any kind,
/// left as it is. Made from the knobs' values alone, so made twice it is the same.
fn follow(words: &mut [u32], at: usize, knobs: &[(&str, f64)]) {
    let light = Light::read(words);
    if at != 0 || light.kind != Kind::Direction {
        return;
    }
    let of = |i: usize| knobs.iter().find(|k| k.0 == DAY[i].0).map_or(DAY[i].1, |k| k.1);
    let mut sun = vec![];
    sun_light(&Day { hour: of(0), latitude: of(1), day: of(2) }, light.size).write(&mut sun);
    words.copy_from_slice(&sun);
}

/// The hour, latitude and day a node is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Day {
    pub hour: f64,
    pub latitude: f64,
    pub day: f64,
}

impl Day {
    /// From the knobs of [`knobs`].
    pub fn of(k: &Knobs) -> Day {
        Day { hour: k.get("hour"), latitude: k.get("latitude"), day: k.get("day") }
    }

    /// The unit direction towards the sun (x east, y up, z south), in f64; below the horizon
    /// too (y negative).
    pub fn sun(&self) -> [f64; 3] {
        let d = (23.44f64.to_radians()) * (std::f64::consts::TAU * (self.day - 80.0) / 365.0).sin();
        let h = (15.0 * (self.hour - 12.0)).to_radians();
        let p = self.latitude.to_radians();
        let east = -d.cos() * h.sin();
        let up = p.sin() * d.sin() + p.cos() * d.cos() * h.cos();
        let north = p.cos() * d.sin() - p.sin() * d.cos() * h.cos();
        [east, up, -north]
    }

    /// The sine of the sun's elevation, -1 to 1 (0 on the horizon).
    pub(crate) fn elevation(&self) -> f64 {
        self.sun()[1]
    }
}

/// The smooth step: 0 at or below `lo`, 1 at or above `hi`, 3 w^2 - 2 w^3 between (w the
/// share of the way), its slope continuous.
pub(crate) fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let w = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    w * w * (3.0 - 2.0 * w)
}

/// The colour `a` turning into `b` by the share `w` (0: `a`, 1: `b`).
pub fn blend(a: [f64; 3], b: [f64; 3], w: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * w)
}

/// `c` as f32.
pub fn narrow(c: [f64; 3]) -> Vec3 {
    c.map(|x| x as f32)
}

/// The sun of `d` as a direction light of angular size `size` (radians), s the sine of the
/// sun's elevation: towards the sun mirrored in the horizon plane (up taken as |s|: a unit
/// vector never down, continuous over the horizon), its strength smooth(0, 0.1, s) times
/// (1, 0.5, 0.2) turning white by smooth(0, 0.5, s).
pub(crate) fn sun_light(d: &Day, size: f32) -> Light {
    let [x, s, z] = d.sun();
    let colour = blend([1.0, 0.5, 0.2], [1.0; 3], smooth(0.0, 0.5, s));
    let strength = colour.map(|c| c * smooth(0.0, 0.1, s));
    Light::direction(super::unit(narrow([x, s.abs(), z])), narrow(strength), size)
}

/// The knob of the sun's angular size, radians (0: a point, the hard shadow exactly).
pub(crate) fn size_knob() -> KnobDecl {
    KnobDecl { name: "sun_size", default: 0.0, doc: "the sun's angular size, radians (0: hard shadows)", range: Some((0.0, 1.5)), ..Default::default() }
}

/// A world's setting: name, default, what it is.
type Setting = (&'static str, f64, &'static str);

/// `own` and then the setting of [`size_knob`], made once for each `own` (the worlds are listed
/// anew each time they are asked for); the day is the world input's knobs ([`INPUT_KNOBS`]).
pub(crate) fn with_day(own: &'static [Setting]) -> &'static [Setting] {
    static MADE: OnceLock<Mutex<HashMap<usize, &'static [Setting]>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    made.entry(own.as_ptr() as usize).or_insert_with(|| {
        let size = size_knob();
        Box::leak(own.iter().copied().chain([(size.name, size.default, size.doc)]).collect())
    })
}

/// The day of [`DAY`]'s defaults, the one a world is fed at before its input's knobs act.
fn default_day() -> Day {
    Day { hour: DAY[0].1, latitude: DAY[1].1, day: DAY[2].1 }
}

/// The lights of a world's settings' values, the same each value: the sun of [`sun_light`] alone
/// at the default day, of the size of the last setting, that of [`size_knob`] (as
/// [`crate::edges::the_world::world`] places it); the world input's knobs make it follow the
/// day ([`INPUT_KNOBS`]).
pub fn feed(values: &[f64]) -> crate::Feed {
    let size = *values.last().expect("the sun's size");
    let mut words = vec![];
    Element::write(&sun_light(&default_day(), size as f32), &mut words);
    Box::new(move || words.clone())
}
