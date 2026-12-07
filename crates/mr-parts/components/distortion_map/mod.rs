//! Post-processing: the illusion of refraction on one finished image, a distortion map in its
//! plainest form. Each pixel reads the input at its own place moved by a whole-pixel offset
//! taken from a ripple: across by the ripple of its row, down by the ripple of its column. The
//! ripple is a triangle wave of `scale` pixels a period, `strength` pixels at its crests,
//! moved along by `phase` pixels (a graph animates it by feeding that knob), made by integer
//! arithmetic alone: `strength * (2 |2 t - scale| - scale) / scale` of `t`, the coordinate plus
//! the phase modulo the scale, the quotient truncated. A read beyond the frame's edge is the
//! edge's own and one past the colours' end black. No sums, so the scalar code, the WGSL and the
//! reference agree bit for bit; `strength` 0 gives the input back exactly. One function per
//! pixel reading the colours at any index (`Access::AtAny`). It moves the whole image: limiting
//! it to some pixels (those showing water) would be a mask input, not built.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The largest offset; `strength` is clamped to 0 ..= this.
pub const MOST: u32 = 32;
/// The ripple's period is clamped to 2 ..= this.
pub const LONGEST: u32 = 1024;
/// The phase is clamped to -this ..= this.
pub const FARTHEST: i32 = 1 << 20;

/// The ripple's offset at coordinate `v` (a row's or a column's).
#[inline]
fn wave(v: u32, ripple: &Node) -> i32 {
    let s = ripple.scale as i32;
    let t = (v as i32 + ripple.phase).rem_euclid(s);
    ripple.strength as i32 * (2 * (2 * t - s).abs() - s) / s
}

/// The colour of pixel `px` of `colours`, a frame `size` large, read at its place moved by the
/// ripple of its row across and of its column down.
#[inline]
fn distort(colours: &[Rgb], px: [u32; 2], size: [u32; 2], ripple: &Node) -> Rgb {
    field::clamped_at(colours, px, [wave(px[1], ripple), wave(px[0], ripple)], size)
}

const WGSL: &str = concat!(
    "\n",
    field::clamped_wgsl!("colour"),
    "fn $self.wave(v: u32) -> i32 {
    let a = i32(clamp(floor($knob.strength), 0.0, 32.0));
    let s = i32(clamp(floor($knob.scale), 2.0, 1024.0));
    let p = i32(clamp(floor($knob.phase), -1048576.0, 1048576.0));
    let t = ((i32(v) + p) % s + s) % s;
    return a * (2 * abs(2 * t - s) - s) / s;
}

fn $self.distorted(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let c = $self.at(px, $self.wave(px.y), $self.wave(px.x), screen);
    return Rgb(c.x, c.y, c.z);
}
"
);

pub struct Node {
    /// The largest offset, 0 ..= [`MOST`].
    strength: u32,
    /// The period in pixels, 2 ..= [`LONGEST`].
    scale: u32,
    /// The ripple's shift in pixels, within [`FARTHEST`].
    phase: i32,
}

/// The phase a knob asks for: its whole part, taken in f32 as the WGSL reads it, clamped to
/// [`FARTHEST`] (0 where it is not a number).
fn phase(p: f64) -> i32 {
    (p as f32).floor().clamp(-FARTHEST as f32, FARTHEST as f32) as i32
}

/// `distort` per pixel, for scalar code built together.
#[inline]
pub fn distorted(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    distort(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let ripple = &*self;
        field::window::run(io, |px, colours, size| distort(colours, px, size, ripple));
    }
}

/// The knobs.
const KNOBS: [KnobDecl; 3] = [
    KnobDecl {
        name: "strength",
        default: 3.0,
        doc: "the largest offset in pixels, at the ripple's crests, 0 to 32 (its whole part, clamped); 0 the input given back as it is",
        modes: &[],
        range: Some((0.0, 32.0)),
    },
    KnobDecl {
        name: "scale",
        default: 24.0,
        doc: "the ripple's period in pixels, 2 to 1024 (its whole part, clamped)",
        modes: &[],
        range: Some((2.0, 1024.0)),
    },
    KnobDecl {
        name: "phase",
        default: 0.0,
        doc: "how many pixels the ripple is moved along, a whole number (its whole part, clamped to 2^20 either way); fed by a graph, it animates the ripple",
        modes: &[],
        range: None,
    },
];

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("distorted").carries("colour")],
        knobs: KNOBS.to_vec(),
        functions: vec![field::window::function("distorted", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{distorted}"))],
        meta: &[("is", "technique"), ("effect", "distortion")],
        ..Component::new(
            "A distortion map: each pixel read at its place moved by a rippling whole-pixel offset, across by its row's ripple and down by its column's.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    strength: field::window::whole(k.get("strength"), 0, MOST),
                    scale: field::window::whole(k.get("scale"), 2, LONGEST),
                    phase: phase(k.get("phase")),
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, distort, phase, wave};

    /// Strength 0 the input bit for bit; the ripple keeps within the strength, reaches it at
    /// both crests, repeats every period and moves by the phase; a pixel reads where its row's
    /// and column's ripple point.
    #[test]
    fn the_ripple_moves_reads_within_its_strength_and_0_gives_the_input() {
        let colours: Vec<[f32; 3]> = (0..48).map(|i| [i as f32, -0.0, 1.0 / (i as f32 + 1.0)]).collect();
        let off = Node { strength: 0, scale: 5, phase: 7 };
        for i in 0..48u32 {
            let px = [i % 8, i / 8];
            assert_eq!(distort(&colours, px, [8, 6], &off).map(f32::to_bits), colours[i as usize].map(f32::to_bits));
        }
        let r = Node { strength: 4, scale: 10, phase: 3 };
        let all: Vec<i32> = (0..40).map(|v| wave(v, &r)).collect();
        assert!(all.iter().all(|d| d.abs() <= 4));
        assert!(all.contains(&4) && all.contains(&-4));
        assert!((0..30).all(|v| all[v] == all[v + 10]));
        let moved = Node { phase: 0, ..r };
        assert!((0..30).all(|v| wave(v + 3, &moved) == all[v as usize]));
        for i in 0..48u32 {
            let px = [i % 8, i / 8];
            let x = (px[0] as i32 + wave(px[1], &r)).clamp(0, 7);
            let y = (px[1] as i32 + wave(px[0], &r)).clamp(0, 5);
            assert_eq!(distort(&colours, px, [8, 6], &r), colours[(y * 8 + x) as usize]);
        }
        assert_eq!((phase(-2.5), phase(f64::NAN), phase(1e9)), (-3, 0, 1 << 20));
    }
}
