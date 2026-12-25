use super::super::pictures::Face;
use super::*;

/// A 3 by 2 texture: level 1 is 2 by 1 (the odd last column averaged alone), level 2 one texel;
/// the stored form read back is the same.
#[test]
fn levels_of_a_small_texture_are_the_means() {
    let t = |v: f32| [v, 2.0 * v, 0.0];
    let p = Picture { size: [3, 2], texels: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(t).to_vec() };
    let l = made(&Textures::packed(&[p], &[[Some(0), None, None, None, None, None]]));
    assert_eq!(l.textures[0].len(), 2);
    assert_eq!((l.textures[0][0].size, l.textures[0][0].texels.clone()), ([2, 1], vec![t(3.0), t(4.5)]));
    assert_eq!((l.textures[0][1].size, l.textures[0][1].texels.clone()), ([1, 1], vec![t(3.75)]));
    assert_eq!(Levels::of(&l.words()), l);
}

/// Two textures packed side by side: each one's levels are its own rectangle's, nothing of the
/// other's; level 0 reads the map as without levels.
#[test]
fn levels_of_packed_textures_are_each_its_own() {
    let a = Picture { size: [2, 2], texels: vec![[1.0; 3]; 4] };
    let b = Picture { size: [2, 1], texels: vec![[0.0; 3], [0.5; 3]] };
    let t = Textures::packed(&[a, b], &[[Some(0), Some(1), None, None, None, None]]);
    let l = made(&t);
    assert_eq!(l.textures[0], vec![Picture { size: [1, 1], texels: vec![[1.0; 3]] }]);
    assert_eq!(l.textures[1], vec![Picture { size: [1, 1], texels: vec![[0.25; 3]] }]);
    assert_eq!(l.texel(t.whole(), 1, 1, [0.9, 0.0], |_| 0.5), t.texel(1, 1, [0.9, 0.0]));
    assert_eq!(l.texel(t.whole(), 1, 1, [0.9, 0.0], |_| 2.0), Some([0.25; 3]));
    assert_eq!(l.texel(t.whole(), 1, 2, [0.9, 0.0], |_| 2.0), None);
}

/// A level is read through the face's mapping as the texture is: mirrored, the left of the face
/// shows the right of the level.
#[test]
fn a_level_of_a_mirrored_picture_is_mirrored() {
    let p = Picture { size: [4, 2], texels: (0..8).map(|i| [(i % 4) as f32; 3]).collect() };
    let mut t = Textures::packed(&[p], &[[Some(0), None, None, None, None, None]]);
    t.faces[0][0] = Some(Face::of(0, [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]));
    let l = made(&t);
    let at = |u, foot| l.texel(t.whole(), 1, 0, [u, 0.5], |_| foot);
    assert_eq!((at(0.1, 0.5), at(0.1, 2.0), at(0.9, 2.0)), (Some([3.0; 3]), Some([2.5; 3]), Some([0.5; 3])));
}

/// With fractional coordinates a level repeats and shows a part as the texture does.
#[test]
fn a_level_of_coordinates_past_the_edge_repeats() {
    let p = Picture { size: [4, 2], texels: (0..8).map(|i| [(i % 4) as f32; 3]).collect() };
    let mut t = Textures::packed(&[p], &[[Some(0), None, None, None, None, None]]);
    t.faces[0][0] = Some(Face::of(0, [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]));
    let l = made(&t);
    let at = |u, fractional| l.texel(Shown::of(&t, fractional), 1, 0, [u, 0.4], |_| 2.0).map(|c| c[0]);
    assert_eq!([0.1, 0.4, 0.6, 0.9].map(|u| at(u, true)), [Some(0.5), Some(2.5), Some(0.5), Some(2.5)]);
    assert_eq!([0.1, 0.4, 0.6, 0.9].map(|u| at(u, false)), [Some(0.5), Some(0.5), Some(2.5), Some(2.5)]);
}

/// A ray spreading 0.1 per unit of distance (a field of view of 90 degrees over 20 pixels):
/// straight on, 1 away, 0.8 texels of a texture 8 wide (level 0); 10 away, 8 (level 3); 50 away
/// at 60 degrees off the normal (t 25 along a direction of length 2), twice 40: 80. In f64 alike.
/// A ray 0.1 wide spreading not at all covers 0.8 at every distance; one of zero width none.
#[test]
fn the_footprint_chooses_the_stated_level() {
    let n = [0.0, 0.0, -1.0];
    let cone = Cone { width: 0.0, spread: 0.1 };
    let f = |t: f32, dir: [f32; 3]| footprint(8.0, t, dir, n, cone);
    let flat = Cone { width: 0.1, spread: 0.0 };
    for t in [1.0, 10.0, 1000.0] {
        assert!((footprint(8.0, t, [0.0, 0.0, 1.0], n, flat) - 0.8).abs() < 1e-6);
        assert_eq!(footprint(8.0, t, [0.0, 0.0, 1.0], n, Cone::POINT), 0.0);
    }
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4 * b;
    assert!(near(f(1.0, [0.0, 0.0, 1.0]), 0.8));
    assert!(near(f(10.0, [0.0, 0.0, 1.0]), 8.0));
    assert!(near(f(25.0, [0.0, 3f32.sqrt(), 1.0]), 80.0), "{}", f(25.0, [0.0, 3f32.sqrt(), 1.0]));
    assert!((footprint64(8.0, 25.0, [0.0, 3f64.sqrt(), 1.0], [0.0, 0.0, -1.0], cone) - 80.0).abs() < 1e-5);
    assert_eq!((level(0.8, 5), level(8.0, 5), level(7.9, 5), level(1e9, 5), level(f64::NAN, 5)), (0, 3, 2, 5, 0));
}

/// A face spanning two of its 4 by 2 texture each way shows 8 of its columns per unit, and turned a
/// quarter 4 down it (of its 2 rows); its picture whole, 4. A half of it spanning one, the other
/// two, each has its own.
#[test]
fn a_face_shows_the_texels_its_corners_span() {
    let p = Picture { size: [4, 2], texels: vec![[0.0; 3]; 8] };
    let mut t = Textures::packed(&[p], &[[Some(0), None, None, None, None, None]]);
    let mut texels = |corners, fractional, place| {
        t.faces[0][0] = Some(Face::of(0, corners));
        let mut got = 0.0;
        made(&t).texel(Shown::of(&t, fractional), 1, 0, place, |f| {
            got = f;
            f
        });
        got
    };
    let twice = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
    assert_eq!((texels(twice, true, [0.5, 0.1]), texels(twice, false, [0.5, 0.1])), (8.0, 4.0));
    assert_eq!(texels([[0.0, 0.0], [0.0, 2.0], [0.5, 2.0], [0.5, 0.0]], true, [0.5, 0.1]), 4.0);
    let uneven = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [-1.0, 1.0]];
    let [upper, lower] = [[0.9, 0.05], [0.1, 0.95]].map(|p| texels(uneven, true, p));
    assert_eq!((upper, lower), (4.0, 4.0 * 5f64.sqrt()));
}

/// A place a hit states is read at the level the texels per unit it says give: 1/2 per unit of a
/// 4 by 2 texture are 2 columns and 1 row, 1 of each 4, none 0; a texture there is not, nothing.
#[test]
fn a_stated_place_is_read_at_the_level_of_its_stretch() {
    let p = Picture { size: [4, 2], texels: (0..8).map(|i| [(i % 4) as f32; 3]).collect() };
    let t = Textures::packed(&[p], &[[Some(0), None, None, None, None, None]]);
    let l = made(&t);
    let at = |number, stretch| l.at(t.whole(), number, &InPicture { picture: 2, at: [0.1, 0.4], stretch }, |f| f).map(|c| c[0]);
    assert_eq!([[0.0; 2], [0.25; 2], [0.5; 2], [1.0; 2]].map(|s| at(0, s)), [Some(0.0), Some(0.0), Some(0.5), Some(1.5)]);
    assert_eq!(at(1, [1.0; 2]), None);
}
