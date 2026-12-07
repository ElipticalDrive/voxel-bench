//! Post-processing: posterizing one finished image. Each channel becomes the nearest of
//! `levels` evenly spaced levels k / (levels - 1), k = 0 ..= levels - 1, each the f32 nearest
//! that quotient; a value halfway between two levels takes the upper, one below 0 the level 0
//! and one above 1 the level 1. `levels` 256, the knob's upper end, gives the input back bit
//! for bit. No rounding decides a level: the pair of levels around the channel is found from a
//! guess floor(c n) (n = levels - 1), moved by one where the guess's rounding missed, and the
//! nearer of the two taken by the differences c - lo and hi - c, both exact for a channel
//! between them (within a factor of 2 of each other, or c below half the first level). The
//! levels are correctly rounded quotients: Rust's division in the scalar code,
//! [`field::map::quotient_wgsl!`] in WGSL, so both give the same words. A NaN channel is
//! outside the accepted inputs.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The most levels; this many gives the input back.
pub const MOST: u32 = 256;

/// Channel `c` taken to the nearest of the levels k / `n`, k = 0 ..= `n` (`n` 1 to 255).
#[inline]
fn channel(c: f32, n: u32) -> f32 {
    let nf = n as f32;
    let level = |k: u32| k as f32 / nf;
    let mut j = (c * nf).floor().clamp(0.0, nf - 1.0) as u32;
    let (mut lo, mut hi) = (level(j), level(j + 1));
    if c < lo && j > 0 {
        j -= 1;
        (lo, hi) = (level(j), lo);
    } else if c >= hi && j + 1 < n {
        j += 1;
        (lo, hi) = (hi, level(j + 1));
    }
    if c - lo >= hi - c { hi } else { lo }
}

const WGSL: &str = concat!(
    "\n",
    field::map::quotient_wgsl!(),
    "fn $self.channel(c: f32) -> f32 {
    let levels = clamp(floor(f32($knob.levels)), 2.0, 256.0);
    if levels == 256.0 {
        return c;
    }
    let n = i32(levels) - 1;
    let nf = f32(n);
    var j = i32(clamp(floor(c * nf), 0.0, nf - 1.0));
    var lo = $self.quotient(j, n);
    var hi = $self.quotient(j + 1, n);
    if c < lo && j > 0 {
        j -= 1;
        hi = lo;
        lo = $self.quotient(j, n);
    } else if c >= hi && j + 1 < n {
        j += 1;
        lo = hi;
        hi = $self.quotient(j + 1, n);
    }
    return select(lo, hi, c - lo >= hi - c);
}
",
    field::map::channels!("posterized")
);

pub struct Node {
    /// The knob `levels`, 2 ..= [`MOST`].
    levels: u32,
}

/// The colour `c` posterized to `levels` levels per channel.
#[inline]
fn posterize(c: &Rgb, levels: u32) -> Rgb {
    if levels >= MOST {
        return *c;
    }
    c.map(|c| channel(c, levels - 1))
}

/// `posterized` per pixel, for scalar code built together.
#[inline]
pub fn posterized(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
    posterize(c, node.levels)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| posterize(c, self.levels));
    }
}

const KNOB: KnobDecl = KnobDecl {
    name: "levels",
    default: 5.0,
    doc: "how many levels each channel keeps, evenly spaced from 0 to 1, 2 to 256 (its whole part, clamped); 256 the input given back as it is",
    modes: &[],
    range: None,
};

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("posterized").carries("colour")],
        knobs: vec![KNOB],
        functions: vec![field::map::function("posterized", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{posterized}"))],
        meta: &[("is", "technique"), ("effect", "posterizing")],
        ..Component::new(
            "Posterizing: each channel taken to the nearest of levels evenly spaced levels from 0 to 1.",
            mr_core::node_maker(|k| Box::new(Node { levels: field::window::whole(k.get("levels"), 2, MOST) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST, channel, posterize};

    /// The nearest of the levels k / n rounded to f32, by the distances to all of them in f64
    /// (exact for these values); of two equally near the upper.
    fn nearest(c: f32, n: u32) -> f32 {
        let distance = |k: u32| (c as f64 - (k as f32 / n as f32) as f64).abs();
        let k = (0..=n).min_by(|&a, &b| distance(a).total_cmp(&distance(b)).then(b.cmp(&a)));
        k.unwrap() as f32 / n as f32
    }

    /// Over every level count, each level, its neighbouring floats and the midpoints between
    /// levels with theirs, and random channels from -0.5 to 1.5: the nearest level, bit for bit.
    #[test]
    fn every_channel_takes_the_nearest_level() {
        let mut s = 0x9e37_79b9_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s
        };
        let around = |v: f32| (-2..=2).map(move |d: i32| f32::from_bits((v.to_bits() as i32 + d).max(0) as u32));
        for n in 1..MOST {
            let mut cs: Vec<f32> = vec![-1.0, -0.0, 2.0, 1e-30];
            for k in 0..=n {
                cs.extend(around(k as f32 / n as f32));
                cs.extend(around(((k as f64 + 0.5) / n as f64) as f32));
            }
            cs.extend((0..200).map(|_| next() as f32 / u32::MAX as f32 * 2.0 - 0.5));
            for c in cs {
                assert_eq!(channel(c, n).to_bits(), nearest(c, n).to_bits(), "{c} at n {n}");
            }
        }
    }

    /// 256 levels the input bit for bit; 2 levels black or white.
    #[test]
    fn the_upper_end_gives_the_input_back() {
        let c = [0.3, -0.0, 7.5];
        assert_eq!(posterize(&c, MOST).map(f32::to_bits), c.map(f32::to_bits));
        assert_eq!(posterize(&c, 2), [0.0, 0.0, 1.0]);
    }
}
