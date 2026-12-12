//! Post-processing: the AgX tone mapping (Troy Sobotka's AgX in its common minimal form, the
//! sigmoid a sixth-degree polynomial fit) over a field of colour. The colour is taken into AgX's
//! inset space by a 3x3 matrix, each channel there (at least 1e-10) encoded as log2 within
//! [-12.47393, 4.026069] stops and scaled into [0, 1], put through the polynomial
//! 15.5 x⁶ - 40.14 x⁵ + 31.96 x⁴ - 6.868 x³ + 0.4298 x² + 0.1191 x - 0.00232, taken back by the
//! inset's inverse and, each channel at least 0, raised to the power 2.2 (from the display's
//! encoding back to linear). Bright colours lose their saturation toward white; black stays
//! black. Worked in f32 in this order (each matrix row and the polynomial one sum in a fixed
//! order, no comparison but clamps of continuous values); it differs from its f64 reference,
//! rounded once, by rounding steps, more where the polynomial cancels and log2, exp2 and the
//! power are the GPU's approximations.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

/// The least and the most stops the encoding keeps.
const STOPS: [f32; 2] = [-12.47393, 4.026069];

/// The rows of the matrix into AgX's inset space.
const INSET: [[f32; 3]; 3] = [
    [0.84247905, 0.0784336, 0.079223745],
    [0.042328242, 0.87846863, 0.07916613],
    [0.042375654, 0.0784336, 0.879143],
];

/// The rows of the matrix back from it.
const OUTSET: [[f32; 3]; 3] = [
    [1.196879, -0.09802088, -0.09902974],
    [-0.052896854, 1.1519032, -0.098961174],
    [-0.052971635, -0.09804345, 1.1510737],
];

/// Colour `c` by the rows of `m`, each row one sum in order.
#[inline]
fn times(m: &[[f32; 3]; 3], c: [f32; 3]) -> [f32; 3] {
    m.map(|r| r[0] * c[0] + r[1] * c[1] + r[2] * c[2])
}

/// One inset channel through the encoding and the sigmoid.
#[inline]
fn sigmoid(v: f32) -> f32 {
    let x = (v.max(1e-10).log2().clamp(STOPS[0], STOPS[1]) - STOPS[0]) / (STOPS[1] - STOPS[0]);
    let (x2, x4) = (x * x, x * x * (x * x));
    15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x
        - 0.00232
}

/// The colour `c` tone mapped.
#[inline]
fn agx(c: Rgb) -> mr_core::Vec3 {
    let s = times(&INSET, *c).map(sigmoid);
    times(&OUTSET, s).map(|v| if v > 0.0 { v.powf(2.2) } else { 0.0 })
}

const WGSL: &str = concat!(
    crate::image::at_wgsl!(),
    "
fn $self.row(r: vec3<f32>, c: vec3<f32>) -> f32 {
    return r.x * c.x + r.y * c.y + r.z * c.z;
}
fn $self.sigmoid(v: f32) -> f32 {
    let lo = -12.47393;
    let hi = 4.026069;
    let x = (clamp(log2(max(v, 1e-10)), lo, hi) - lo) / (hi - lo);
    let x2 = x * x;
    let x4 = x * x * (x * x);
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x
        - 0.00232;
}
fn $self.power(v: f32) -> f32 {
    if v > 0.0 { return pow(v, 2.2); }
    return 0.0;
}
fn $self.toned(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    let k = vec3<f32>(c.x, c.y, c.z);
    let s = vec3<f32>(
        $self.sigmoid($self.row(vec3<f32>(0.84247905, 0.0784336, 0.079223745), k)),
        $self.sigmoid($self.row(vec3<f32>(0.042328242, 0.87846863, 0.07916613), k)),
        $self.sigmoid($self.row(vec3<f32>(0.042375654, 0.0784336, 0.879143), k)),
    );
    return $self.at(vec3<f32>(
        $self.power($self.row(vec3<f32>(1.196879, -0.09802088, -0.09902974), s)),
        $self.power($self.row(vec3<f32>(-0.052896854, 1.1519032, -0.098961174), s)),
        $self.power($self.row(vec3<f32>(-0.052971635, -0.09804345, 1.1510737), s)),
    ));
}
"
);

pub struct Node<const H: u32>;

/// `toned` per pixel, for scalar code built together.
impl<const H: u32> Node<H> {
    #[inline]
    pub fn toned(_: &Self, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
        Rgb::at::<H>(agx(*c))
    }
}

impl<const H: u32> DynNode for Node<H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |px, c: &Rgb| Self::toned(self, px, px, c));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::<$knob.headroom>::toned}"))],
        meta: &[("is", "technique"), ("effect", "agx")],
        // Rounding on a GPU: 135 steps seen on NVIDIA, 143 on llvmpipe.
        loss: mr_core::Loss::Rounding(&[("cpu", 124), ("gpu", 143)]),
        ..Component::new(
            "AgX tone mapping: into the inset space, log2 within 16.5 stops, a polynomial sigmoid, back out and to linear by the power 2.2.",
            mr_core::node_maker(|k| crate::image::formed!(k, H => Box::new(Node::<H>))),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::agx;

    /// Black and colours below the encoding's floor give black; past its ceiling every channel
    /// gives the same white; the curve rises with the brightness of a grey.
    #[test]
    fn black_stays_and_the_bright_end_is_white() {
        assert_eq!(agx(Rgb([0.0; 3])), [0.0; 3]);
        assert_eq!(agx(Rgb([-1.0, -2.0, -3.0])), [0.0; 3]);
        let white = agx(Rgb([1e4; 3]));
        let (red, cyan) = (agx(Rgb([1e4, 0.0, 0.0])), agx(Rgb([0.0, 1e4, 1e4])));
        assert_eq!(red.map(f32::to_bits), cyan.map(f32::to_bits));
        assert!(white.iter().all(|&w| (0.99..=1.0).contains(&w)), "{white:?}");
        let greys: Vec<f32> = (0..64).map(|i| agx(Rgb([i as f32 / 8.0; 3]))[1]).collect();
        assert!(greys.windows(2).all(|w| w[0] <= w[1]), "{greys:?}");
    }
}
