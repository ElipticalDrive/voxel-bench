//! Post-processing: quantising a view's colours to 8 bits by error diffusion (Floyd and
//! Steinberg 1976), serpentine, in one serial pass over the frame. Per channel, in levels, in
//! f64: the pixel's value is `255 c` (c taken into [0, 1]) plus the error `e` it was passed,
//! taken into [0, 255]; its level is that value rounded, halves up, and the rest is passed on:
//! 7/16 to the next pixel of the row, and on the row below 3/16 behind, 5/16 below and 1/16
//! ahead, "next", "behind" and "ahead" in the row's direction. Rows run top to bottom, even
//! rows left to right and odd rows right to left; shares falling outside the frame are
//! dropped. A colour field of another size than the frame is read by index in the frame, black
//! past its end. A pixel is passed at most 16/16 of errors of at most 1/2, so |e| <= 1/2 and each
//! level is `floor(255 c)` or one above. Lossy: the reference thresholds each pixel alone. A
//! NaN channel is outside the accepted inputs.
use crate::edges::{
    camera_data,
    colour8::Rgb8,
    field,
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The levels of the frame `w` by `h` of `colours`, row by row; a pixel past the colours' end
/// is black.
fn diffuse(w: usize, h: usize, colours: &[Rgb]) -> Vec<[u8; 3]> {
    let mut levels = vec![[0; 3]; w * h];
    // The errors passed to the row being quantised and to the one below it.
    let (mut here, mut below) = (vec![[0.0f64; 3]; w], vec![[0.0f64; 3]; w]);
    for (y, out) in levels.chunks_exact_mut(w.max(1)).enumerate() {
        let step: isize = if y % 2 == 0 { 1 } else { -1 };
        for k in 0..w {
            let x = if step == 1 { k } else { w - 1 - k };
            let colour = colours.get(y * w + x).copied().unwrap_or_default();
            // The neighbour `by` pixels ahead, where the frame has it.
            let ahead = |by: isize| x.checked_add_signed(by * step).filter(|&n| n < w);
            for c in 0..3 {
                let v = (255.0 * f64::from(colour[c]).clamp(0.0, 1.0) + here[x][c]).clamp(0.0, 255.0);
                let q = (v + 0.5).floor();
                out[x][c] = q as u8;
                let e = v - q;
                if let Some(n) = ahead(1) {
                    here[n][c] += e * (7.0 / 16.0);
                    below[n][c] += e * (1.0 / 16.0);
                }
                if let Some(n) = ahead(-1) {
                    below[n][c] += e * (3.0 / 16.0);
                }
                below[x][c] += e * (5.0 / 16.0);
            }
        }
        std::mem::swap(&mut here, &mut below);
        below.fill([0.0; 3]);
    }
    levels
}

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let view: &camera_data::View = io.input(1);
        let extent @ [w, h] = [view.w, view.h];
        let colour: &field::Value<Rgb> = io.input(0);
        let levels = diffuse(w as usize, h as usize, &colour.values);
        let out = field::collect(extent, [0, h], |[x, y]| Rgb8::of(levels[y as usize * w as usize + x as usize]));
        io.put::<field::Value<Rgb8>>(0, out);
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb8>("dithered")],
        // Once a run, not over the grid: a grid's rows are split, and each piece would start
        // without the errors of the rows above it.
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("dithered", Domain::Once)
        }],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Floyd-Steinberg error diffusion, serpentine, to 8 bits per channel in one serial pass (lossy: the reference thresholds each pixel by the 4x4 Bayer matrix).",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::diffuse;
    use crate::image::Rgb;

    /// The levels of a frame `w` wide whose pixels are greys of `levels` (255 c).
    fn greys(w: usize, levels: &[f64]) -> Vec<u8> {
        let colours: Vec<Rgb> = levels.iter().map(|&l| Rgb([(l / 255.0) as f32; 3])).collect();
        diffuse(w, levels.len() / w, &colours).into_iter().map(|c| {
            assert!(c[0] == c[1] && c[1] == c[2]);
            c[0]
        }).collect()
    }

    /// By hand. Half a level along a row: the errors are -0.5, then 0.28125 and -0.376953125
    /// of the values 0.28125 and 0.623046875. The odd row runs right to left: its right pixel
    /// stays 0 and passes 0.175 to the left one, 0.575, which rounds to 1.
    #[test]
    fn errors_pass_along_serpentine_rows() {
        assert_eq!(greys(4, &[0.5; 4]), [1, 0, 1, 0]);
        assert_eq!(greys(2, &[0.0, 0.0, 0.4, 0.4]), [0, 0, 1, 0]);
    }

    /// A colour field shorter than the frame is black past its end, a longer one not seen there.
    #[test]
    fn another_size_is_black_past_its_end() {
        let white = [Rgb([1.0; 3]); 3];
        assert_eq!(diffuse(2, 2, &white[..1]), [[255; 3], [0; 3], [0; 3], [0; 3]]);
        assert_eq!(diffuse(2, 1, &white), [[255; 3]; 2]);
    }

    /// Out of range is taken into [0, 1], and every level is floor(255 c) or one above, over
    /// frames of many shapes and colours.
    #[test]
    fn levels_stay_within_one() {
        assert_eq!(diffuse(3, 2, &[Rgb([-1.0, 0.0, 1.0]); 6]), [[0, 0, 255]; 6]);
        assert_eq!(diffuse(2, 2, &[Rgb([2.0, 1.0, -0.0]); 4]), [[255, 255, 0]; 4]);
        for w in [1, 2, 7, 64] {
            let colours: Vec<Rgb> = (0..w * 9).map(|i| Rgb([0, 1, 2].map(|c| ((i * 37 + c * 91) % 1021) as f32 / 1021.0))).collect();
            for (c, got) in colours.iter().zip(diffuse(w, 9, &colours)) {
                for k in 0..3 {
                    let floor = (255.0 * f64::from(c[k])).floor() as i32;
                    assert!((floor..=floor + 1).contains(&i32::from(got[k])), "width {w}: {} of {}", got[k], c[k]);
                }
            }
        }
    }
}
