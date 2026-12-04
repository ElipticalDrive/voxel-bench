//! Post-processing: ordered dithering to 8 bits per channel by a blue-noise threshold matrix. Each
//! channel `c`, taken into [0, 1], becomes the level `floor(255 c + n)`, `n` = (R + 1/2) / 256
//! with R the pixel's rank in a 16x16 matrix (by its column and row modulo 16) made by
//! void-and-cluster (Ulichney, SPIE 1993; torus, Gaussian sigma 1.5): thresholds with no low
//! frequencies, so flat areas show a fine even grain instead of the Bayer cross-hatch. Lossy:
//! another matrix than the reference's 4x4 Bayer table, a level differs by at most one. A NaN
//! channel is outside the accepted inputs.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    colour8::Rgb8,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The ranks 0..256 of the 16x16 matrix, row by row.
const RANKS: [u8; 256] = [
    207,  83, 117, 229,  73, 192, 115,  13,  68,  44,  94, 150, 194, 176, 110, 162,
     63, 244,  41, 156,   3, 254,  84, 148, 241, 169, 215,  25, 129,  42, 238,  29,
    103, 180, 134, 201,  97, 166,  52, 189,  30,  81, 116, 245,  59, 205,  85, 149,
    224,  14,  57, 231,  26, 130, 223, 108, 137, 202,   6, 181,  96, 136,  10, 191,
    128,  89, 167, 112,  70, 210,  40,  12, 230,  62, 154,  38, 221, 171, 248,  47,
    151, 216,  32, 249, 182, 153,  88, 187, 164,  99, 253, 124,  75,  21, 113,  67,
      4, 185,  76, 135,   7,  56, 242, 119,  71,  27, 197,  55, 147, 209, 163, 232,
    200, 120,  46, 225, 107, 143, 206,  18, 235, 138, 178,   1, 239,  91,  37, 102,
     24, 236,  90, 175, 195,  31,  80, 161,  45, 104, 212,  79, 121, 183,  64, 141,
    170,  58, 152,  19,  66, 252, 131, 190, 222,  61, 158,  35, 227,  15, 204, 255,
     82, 133, 208, 101, 219, 165,  50,  93,  11, 123, 243,  98, 168, 145, 105,  39,
    188,   8, 240,  43, 125,   2, 114, 234, 174, 144,  20, 199,  54,  74, 220, 127,
    228, 111, 179,  78, 146, 186, 203,  33,  72, 214,  86, 118, 247,   9, 193,  28,
     69,  51, 155,  16, 246,  60,  87, 157, 250,  53, 184,  36, 139, 172,  92, 159,
    251, 198,  95, 218, 109, 213,  23, 132, 100,   5, 160, 211, 106, 233,  48, 122,
    140,  22, 177,  34, 142,  49, 173, 226, 196, 126, 237,  65,  17,  77, 217,   0,
];

/// The threshold at pixel `px`.
#[inline]
fn noise(px: [u32; 2]) -> f32 {
    (RANKS[((px[1] & 15) * 16 + (px[0] & 15)) as usize] as f32 + 0.5) / 256.0
}

/// The colour `c` at pixel `px` dithered to 8 bits per channel.
#[inline]
fn level(px: [u32; 2], c: &Rgb) -> Rgb8 {
    let n = noise(px);
    let l = c.map(|c| (c.clamp(0.0, 1.0) * 255.0 + n).floor().min(255.0) as u8);
    Rgb8::of(l)
}

const WGSL: &str = "
var<private> $self.ranks = array<u32, 64>(
    3849671631u, 225689673u, 2522754116u, 2725163202u, 2619995199u, 2488598019u, 433564145u, 502147713u,
    3381048423u, 3174344289u, 4118040862u, 2505428283u, 3879276256u, 1826587162u, 3037121161u, 3205138528u,
    1890015616u, 204001862u, 647642854u, 804826077u, 4179679383u, 3143145910u, 2096980900u, 1131484491u,
    2269952260u, 2012362759u, 935664455u, 3903050131u, 3777919176u, 315527019u, 28478187u, 1713724399u,
    2941971480u, 2706382787u, 1339320365u, 2369828729u, 328743594u, 3196320834u, 597573086u, 4291563491u,
    1708164434u, 1563600347u, 1660123915u, 661229992u, 737151164u, 3933340285u, 3340013742u, 2145143350u,
    1320382436u, 566999698u, 1985402440u, 482413047u, 278606661u, 2639740150u, 616052218u, 2673650827u,
    3663709947u, 2216154477u, 3550479716u, 2050025834u, 582030988u, 3803001230u, 1106083524u, 14241041u,
);;
fn $self.noise(px: vec2<u32>) -> f32 {
    let i = (px.y & 15u) * 16u + (px.x & 15u);
    let r = ($self.ranks[i >> 2u] >> ((i & 3u) * 8u)) & 255u;
    return (f32(r) + 0.5) / 256.0;
}
fn $self.channel(c: f32, n: f32) -> u32 {
    return u32(min(floor(clamp(c, 0.0, 1.0) * 255.0 + n), 255.0));
}
fn $self.dithered(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> u32 {
    let n = $self.noise(px);
    return $self.channel(c.x, n) | ($self.channel(c.y, n) << 8u) | ($self.channel(c.z, n) << 16u);
}
";

pub struct Node;

/// `dithered` per pixel, for scalar code built together.
#[inline]
pub fn dithered(_: &Node, px: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb8 {
    level(px, c)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let (w, rows) = (io.extent[0], io.rows);
        let out = Field::from_fn(io.extent, rows, |px| level(px, &colours.values[(px[1] * w + px[0]) as usize]));
        io.put::<field::Value<Rgb8>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb8>("dithered")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("dithered", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{dithered}"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "Ordered dithering by a 16x16 blue-noise matrix: each channel in [0, 1] to the level floor(255 c + (R + 1/2) / 256) (lossy: the reference thresholds by the 4x4 Bayer matrix).",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{level, noise, RANKS};

    /// The table is a permutation of 0..256; every level is floor(255 c) or one above; over a
    /// flat 16x16 tile of c = (k + 0.5) / 255 half the pixels take the upper level, and the
    /// pixel of rank r takes it exactly when frac(255 c) >= 1 - (r + 1/2) / 256.
    #[test]
    fn a_permutation_giving_half_the_upper_levels() {
        let mut seen = [false; 256];
        for &r in &RANKS {
            seen[r as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
        for k in [0, 1, 100, 127, 254] {
            let c = (k as f32 + 0.5) / 255.0;
            let mut up = 0;
            for y in 0..16 {
                for x in 0..16 {
                    let got = level([x, y], &[c, c, c]).levels()[0] as i32;
                    assert!(got == k || got == k + 1, "k {k} at {x}, {y}: {got}");
                    let r = RANKS[(y * 16 + x) as usize] as f64;
                    let frac = (c as f64) * 255.0 - k as f64;
                    assert_eq!(got == k + 1, frac >= 1.0 - (r + 0.5) / 256.0, "k {k} rank {r}");
                    up += (got == k + 1) as i32;
                }
            }
            assert_eq!(up, 128, "k {k}");
        }
        assert_eq!(noise([16, 32]), noise([0, 0]));
    }
}
