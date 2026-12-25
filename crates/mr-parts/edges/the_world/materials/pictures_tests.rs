//! The decoder of PNG files on each form it reads (RGB, RGBA, grey, grey with alpha, a palette,
//! grey of 1 bit), each texel the file's sRGB sample made linear, alpha dropped; a file of 16
//! bits per sample and bytes that are no PNG refused, saying what. Pictures packed into one map,
//! read through the faces' mappings; the way a whole picture lies that corners choose.
use super::*;

/// The PNG file of `ty` at `depth`, `size`, `palette` (RGB triples, empty for none) and `data`
/// (rows packed as PNG packs them).
fn png(ty: png::ColorType, depth: png::BitDepth, size: [u32; 2], palette: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, size[0], size[1]);
    e.set_color(ty);
    e.set_depth(depth);
    if !palette.is_empty() {
        e.set_palette(palette.to_vec());
    }
    let mut w = e.write_header().expect("header");
    w.write_image_data(data).expect("data");
    w.finish().expect("finished");
    out
}

/// An 8-bit sRGB sample made linear, as the decoder states it.
fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// A 2 by 2 picture of `ty` (8 bits a sample) from `data`.
fn small(ty: png::ColorType, palette: &[u8], data: &[u8]) -> Picture {
    decoded(&png(ty, png::BitDepth::Eight, [2, 2], palette, data)).unwrap_or_else(|e| panic!("{ty:?}: {e}"))
}

#[test]
fn every_form_read_gives_its_samples_made_linear_alpha_dropped() {
    use png::ColorType::*;
    let (a, b, c, d) = ([255, 0, 0], [0, 128, 0], [0, 0, 64], [10, 20, 30]);
    let want = vec![a.map(linear), b.map(linear), c.map(linear), d.map(linear)];
    let p = small(Rgb, &[], &[a, b, c, d].concat());
    assert_eq!((p.size, &p.texels), ([2, 2], &want));
    assert!((p.texels[1][1] - 0.21586).abs() < 1e-5, "128 made linear: {:?}", p.texels[1]);
    let p = small(Rgba, &[], &[a, b, c, d].iter().flat_map(|c| [c[0], c[1], c[2], 7]).collect::<Vec<_>>());
    assert_eq!(p.texels, want, "RGBA");
    let p = small(Indexed, &[a, b, c, d].concat(), &[0, 1, 2, 3]);
    assert_eq!(p.texels, want, "palette");
    let grey = |v: u8| [linear(v); 3];
    let p = small(Grayscale, &[], &[0, 50, 128, 255]);
    assert_eq!(p.texels, vec![grey(0), grey(50), grey(128), grey(255)], "grey");
    let p = small(GrayscaleAlpha, &[], &[0, 0, 50, 255, 128, 3, 255, 99]);
    assert_eq!(p.texels, vec![grey(0), grey(50), grey(128), grey(255)], "grey with alpha");
    // Grey of 1 bit, 3 wide (a row padded to a byte), rows from the top: 1 0 1, then 0 1 1.
    let p = decoded(&png(Grayscale, png::BitDepth::One, [3, 2], &[], &[0b1010_0000, 0b0110_0000])).expect("1 bit");
    let (w, k) = ([1.0; 3], [0.0; 3]);
    assert_eq!((p.size, p.texels), ([3, 2], vec![w, k, w, k, w, w]), "grey of 1 bit");
}

#[test]
fn sixteen_bits_and_no_png_are_refused_saying_what() {
    let e = decoded(&png(png::ColorType::Rgb, png::BitDepth::Sixteen, [1, 1], &[], &[0; 6])).expect_err("16 bits read");
    assert!(e.contains("16 bits") && e.contains("Rgb"), "{e}");
    let e = decoded(b"not a picture").expect_err("no PNG read");
    assert!(e.contains("PNG"), "{e}");
}

#[test]
fn pictures_packed_side_by_side_keep_their_texels_and_a_rectangle_outside_the_map_gives_none() {
    let a = Picture { size: [2, 1], texels: vec![[0.1; 3], [0.2; 3]] };
    let b = Picture { size: [1, 2], texels: vec![[0.3; 3], [0.4; 3]] };
    let mut t = Textures::packed(&[a, b], &[[Some(1), Some(0), None, None, None, None]]);
    assert_eq!(t.map.size, [3, 2]);
    assert_eq!(t.map.texels, vec![[0.1; 3], [0.2; 3], [0.3; 3], [0.0; 3], [0.0; 3], [0.4; 3]]);
    assert_eq!((t.faces[0][0], t.rects[1]), (Some(Face::of(1, SQUARE)), Rect { at: [2, 0], size: [1, 2] }));
    assert_eq!((t.texel(1, 0, [0.9, 0.9]), t.texel(1, 1, [0.9, 0.9]), t.texel(1, 2, [0.5; 2])), (Some([0.4; 3]), Some([0.2; 3]), None));
    assert_eq!(Textures::of(&t.words()), t);
    t.rects[1] = Rect { at: [2, 1], size: [2, 2] };
    assert_eq!((t.texel(1, 0, [0.1, 0.1]), t.texel(1, 0, [0.9, 0.1]), t.texel(1, 0, [0.1, 0.9])), (Some([0.4; 3]), None, None));
}

#[test]
fn a_texture_used_as_data_is_read_by_its_name_through_its_own_mapping_and_kept_in_the_stored_form() {
    let image = Picture { size: [1, 1], texels: vec![[0.7; 3]] };
    let share = Picture { size: [2, 1], texels: vec![[0.25; 3], [0.5; 3]] };
    let t = Textures::packed_with(&[image, share], &[[Some(0); 6]], &[("share", &[[Some(1), None, None, None, None, None]])]);
    assert_eq!(t.texel(1, 0, [0.9, 0.5]), Some([0.7; 3]), "the image is read as without data");
    assert_eq!((t.whole().datum("share", 1, 0, [0.1, 0.5]), t.whole().datum("share", 1, 0, [0.9, 0.5])), (Some([0.25; 3]), Some([0.5; 3])));
    assert_eq!((t.whole().datum("share", 1, 1, [0.5; 2]), t.whole().datum("other", 1, 0, [0.5; 2]), t.whole().datum("share", 2, 0, [0.5; 2])), (None, None, None));
    assert_eq!(Textures::of(&t.words()), t);
    // Without data the stored form ends with no datum, and reads back the same.
    let plain = Textures::packed(&[Picture { size: [1, 1], texels: vec![[0.1; 3]] }], &[[Some(0); 6]]);
    assert_eq!((plain.words().last(), Textures::of(&plain.words())), (Some(&0), plain));
}

/// Corners lying as one of the eight ways choose it, wherever they lie and however large they are;
/// the eight ways are eight, and each takes the corners of the square to corners of it.
#[test]
fn corners_choose_the_way_they_lie_whatever_their_place_and_size() {
    let mut ways: Vec<[[f32; 2]; 4]> = vec![];
    for turn in 0..8 {
        let way = SQUARE.map(|p| turned(turn, p));
        assert!(way.iter().all(|c| SQUARE.contains(c)) && !ways.contains(&way), "{turn}: {way:?}");
        ways.push(way);
        for (size, at) in [(1.0, [0.0, 0.0]), (0.2, [0.2, 0.2]), (0.01, [0.9, -3.0]), (2.0, [0.0, 0.0]), (3.0, [100.0, 7.5])] {
            let f = Face::of(0, way.map(|c| [at[0] + size * c[0], at[1] + size * c[1]]));
            assert_eq!(f.turn, turn, "of size {size} at {at:?}");
            assert_eq!(SQUARE.map(|p| f.coordinates(p)), way);
        }
    }
}

/// Between two ways the first, the unturned one first: turned by an eighth, and all corners at one
/// point; a trapezoid is the square it is nearest.
#[test]
fn corners_between_two_ways_choose_the_first() {
    let turn = |corners| Face::of(0, corners).turn;
    assert_eq!(turn([[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]]), 0);
    assert_eq!(turn([[0.7, 0.3]; 4]), 0);
    assert_eq!(turn([[0.3, 0.0], [0.6, 0.0], [1.0, 1.0], [0.0, 1.0]]), 0);
    assert_eq!(turn([[0.6, 0.0], [0.3, 0.0], [0.0, 1.0], [1.0, 1.0]]), 2);
}

/// A picture of 2 by 3 turned by a quarter, its top left at the face's top right: read so, the same
/// from its stored form, and 3 texels lie across the face; a number past the last texture: none.
#[test]
fn a_turned_mapping_reads_its_picture_turned_and_is_kept_in_the_stored_form() {
    let p = Picture { size: [2, 3], texels: (0..6).map(|i| [i as f32; 3]).collect() };
    let mut t = Textures::packed(&[p], &[[Some(0), Some(0), None, None, None, None]]);
    let f = Face::of(0, [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
    t.faces[0][0] = Some(f);
    t.faces[0][1] = Some(Face::of(1, SQUARE));
    let shown = [0.1, 0.5, 0.9].map(|u| [0.2, 0.8].map(|v| t.texel(1, 0, [u, v]).map(|c| c[0])));
    assert_eq!(shown, [[Some(4.0), Some(5.0)], [Some(2.0), Some(3.0)], [Some(0.0), Some(1.0)]]);
    assert_eq!((f.across([2, 3]), t.texel(1, 1, [0.5; 2])), ([3, 2], None));
    assert_eq!(super::super::sheet::cell(&t), [4, 4]);
    assert_eq!(Textures::of(&t.words()), t);
}

/// Corners stated as the unit square, however it lies, show the picture as without the feature at
/// every place, to the bit, on every side; corners elsewhere are met at their own coordinates, a
/// place between two on an edge between theirs, and past the picture's edge it repeats.
#[test]
fn fractional_coordinates_go_between_the_corners_and_repeat_past_the_edge() {
    let at = |k: u32| (0..=64).map(move |i| (i * k % 65) as f32 / 64.0 * 0.999_999);
    let places: Vec<[f32; 2]> = at(1).zip(at(7)).chain(SQUARE.map(|[u, v]| (u, v))).map(|(u, v)| [u, v]).collect();
    let part = Face::of(0, [[0.2, 0.25], [0.45, 0.2], [0.4, 0.4], [0.25, 0.5]]);
    let twice = Face::of(0, SQUARE.map(|c| c.map(|x| 2.0 * x - 0.5)));
    let t = Textures::default();
    let on = Shown::of(&t, true);
    for side in 0..6 {
        for turn in 0..8 {
            let f = Face::of(0, SQUARE.map(|p| turned(turn, p)));
            assert!(f.is_whole());
            for &p in &places {
                assert_eq!(on.coordinates(&f, side, p), f.coordinates(p), "side {side}, way {turn}, {p:?}");
            }
        }
        let near = |a: [f32; 2], b: [f32; 2]| assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6), "side {side}: {a:?}, {b:?}");
        for k in 0..4 {
            near(on.coordinates(&part, side, SQUARE[k]), part.corners[k]);
            let half = |c: [[f32; 2]; 4]| [0, 1].map(|i| (c[k][i] + c[(k + 1) % 4][i]) / 2.0);
            near(on.coordinates(&part, side, half(SQUARE)), half(part.corners));
        }
        near(on.coordinates(&twice, side, [0.125, 0.875]), [0.75, 0.25]);
        assert!(!part.is_whole() && !twice.is_whole());
    }
}

/// A world whose faces show their pictures whole uses textures alone; one with a face of other
/// corners fractional coordinates too.
#[test]
fn corners_not_covering_the_picture_once_use_fractional_coordinates() {
    let p = Picture { size: [1, 1], texels: vec![[0.7; 3]] };
    let mut t = Textures::packed(&[p], &[[Some(0); 6]]);
    let used = |t: &Textures| (uses().features)(&t.words());
    t.faces[0][1] = Some(Face::of(0, SQUARE.map(|p| turned(3, p))));
    assert_eq!(used(&t), [TEXTURES.name]);
    t.faces[0][2] = Some(Face::of(0, SQUARE.map(|p| p.map(|x| 2.0 * x))));
    assert_eq!(used(&t), [TEXTURES.name, FRACTIONAL_COORDINATES.name]);
}
