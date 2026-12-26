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

/// The +z face of a block showing an 8 by 8 texture whose texel's red is its column, its green its row,
/// at its middle, seen by a ray 0.26 wide whose direction leans `lean` across the face for each 1 into it.
fn leaning(lean: [f32; 2]) -> (Textures, crate::spot::Spot) {
    let p = Picture { size: [8, 8], texels: (0..64).map(|i| [(i % 8) as f32, (i / 8) as f32, 0.0]).collect() };
    let t = Textures::packed(&[p], &[[None, None, None, None, Some(0), None]]);
    let (dir, cone) = ([lean[0], -lean[1], -1.0], Cone { width: 0.26, spread: 0.0 });
    (t, crate::spot::Spot { material: 1, side: 4, place: [0.5; 2], t: 1.0, dir, n: [0.0, 0.0, 1.0], cone, ..Default::default() })
}

/// What a read taking at most `most` samples shows at `s`.
fn read(t: &Textures, s: crate::spot::Spot, most: i64) -> Vec3 {
    let (t, l) = (Arc::new(t.clone()), Arc::new(made(t)));
    super::super::Seen::of(Some(&t), false, Some((&l, most))).surface(s, &[super::super::Material { colour: [0.0; 3] }])
}

/// Worked by hand: at a slope of 3.8 to 1 the footprint is 8.2 texels long and 2.08 wide, 3.9 times. By 4
/// samples they lie 2 apart, each of level 1, in columns 1, 3, 5, 7: 0.5, 2.5, 4.5, 6.5, their mean 3.5, and
/// across them the row under the middle alone, 4 and 5; leaning the other way the same of the rows. By 2
/// samples, 4.1 texels each: level 2, its columns 1.5 and 5.5, its lower row. By one, level 3: the mean of
/// all. Seen straight on, 2.08 texels each way, one sample of level 1 however many it may take; a ray of no
/// width reads the texel itself.
#[test]
fn a_read_aslant_takes_its_samples_along_the_footprint() {
    let lean = 3.8;
    for (lean, turn) in [([lean, 0.0], 0), ([0.0, lean], 1), ([-lean, 0.0], 0)] {
        let (t, s) = leaning(lean);
        let at = |most| {
            let [r, g, _] = read(&t, s, most);
            [[r, g], [g, r]][turn]
        };
        assert_eq!([1, 2, 4, 16].map(at), [[3.5, 3.5], [3.5, 5.5], [3.5, 4.5], [3.5, 4.5]], "{lean:?}");
    }
    let (t, s) = leaning([0.0; 2]);
    for most in [1, 2, 16] {
        assert_eq!(read(&t, s, most), [4.5, 4.5, 0.0], "straight on, {most}");
        assert_eq!(read(&t, crate::spot::Spot { cone: Cone::POINT, ..s }, most), [4.0, 4.0, 0.0], "no width, {most}");
    }
}

/// A side one and a half times the other takes 2 samples, one twice it 2, one just past that 3, none
/// more than let; no footprint one. A way passing the face's edge is cut there, on both its ends.
#[test]
fn samples_fill_the_longer_side_on_the_face() {
    let n = |long, short, most| samples(long, short, most);
    assert_eq!([n(3.0, 2.0, 16), n(4.0, 2.0, 16), n(4.1, 2.0, 16), n(2.0, 2.0, 16), n(8.0, 1.0, 4), n(8.0, 1.0, 1)], [2, 2, 3, 1, 4, 1]);
    assert_eq!([n(3.0, 0.0, 8), n(0.0, 0.0, 8), n(f64::NAN, 1.0, 8), n(f64::INFINITY, 1.0, 8)], [8, 1, 1, 8]);
    assert_eq!(within([0.5, 0.5], [1.0, 0.0]), [-0.5, 0.5]);
    assert_eq!(within([0.25, 0.5], [1.0, 0.0]), [-0.25, 0.5]);
    assert_eq!(within([0.25, 0.5], [-1.0, 0.0]), [-0.5, 0.25]);
    assert_eq!(within([0.25, 0.5], [4.0, -8.0]), [-0.0625, 0.0625]);
    assert_eq!(within([1.0, 0.5], [1.0, 0.0]), [-0.5, 0.0]);
}

/// The area of the unit disc the triangle of its middle, `p` and `q` covers, by its turning.
fn covered(p: [f64; 2], q: [f64; 2]) -> f64 {
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    let sector = |a, b| cross(a, b).atan2(dot(a, b)) / 2.0;
    let d = [q[0] - p[0], q[1] - p[1]];
    let (a, b, c) = (dot(d, d), dot(p, d), dot(p, p) - 1.0);
    let root = b * b - a * c;
    if a == 0.0 || root <= 0.0 {
        return sector(p, q);
    }
    let [from, to] = [-1.0, 1.0].map(|s| (-b + s * root.sqrt()) / a);
    if from >= 1.0 || to <= 0.0 {
        return sector(p, q);
    }
    let [i, o] = [from.max(0.0), to.min(1.0)].map(|t| [p[0] + d[0] * t, p[1] + d[1] * t]);
    sector(p, i) + cross(i, o) / 2.0 + sector(o, q)
}

/// What a read of a face showing its texture whole and unturned approximates: the mean of the texture
/// itself over the ellipse the ray covers there, each texel by the area of it inside, what lies past the
/// face's edge left out. Nothing of the read's is in it: the ellipse's sides are found in the world, and
/// the plane taken to where it is the unit disc.
fn footprint_mean(textures: &Textures, s: &crate::spot::Spot) -> Vec3 {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |a: [f64; 3]| a.map(|x| x / dot(a, a).sqrt());
    let (dir, n) = (s.dir.map(f64::from), s.n.map(f64::from));
    // The face's right and down as seen from outside, in the world.
    let [right, down] = [
        [[0.0, 0.0, -1.0], [0.0, -1.0, 0.0]], [[0.0, 0.0, 1.0], [0.0, -1.0, 0.0]], [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]], [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],
    ][s.side];
    let short = cross(n, dir);
    let short = if short == [0.0; 3] { right } else { unit(short) };
    let long = cross(short, n);
    let radius = s.cone.at(f64::from(s.t) * dot(dir, dir).sqrt()) / 2.0;
    let slope = dot(unit(dir), n).abs();
    let r = textures.mapped(s.material, s.side).expect("a texture").1;
    let size = r.size.map(f64::from);
    let to_disc = |[x, y]: [f64; 2]| {
        let (u, v) = (x / size[0] - f64::from(s.place[0]), y / size[1] - f64::from(s.place[1]));
        let p = [0, 1, 2].map(|k| u * right[k] + v * down[k]);
        [dot(p, long) * slope / radius, dot(p, short) / radius]
    };
    let (mut sum, mut all) = ([0.0; 3], 0.0);
    for y in 0..r.size[1] {
        for x in 0..r.size[0] {
            let (fx, fy) = (f64::from(x), f64::from(y));
            let c = [[fx, fy], [fx + 1.0, fy], [fx + 1.0, fy + 1.0], [fx, fy + 1.0]].map(to_disc);
            let area = (0..4).map(|k| covered(c[k], c[(k + 1) % 4])).sum::<f64>().abs();
            let texel = textures.map.texels[((r.at[1] + y) * textures.map.size[0] + r.at[0] + x) as usize];
            sum = [0, 1, 2].map(|k| sum[k] + area * f64::from(texel[k]));
            all += area;
        }
    }
    sum.map(|c| (c / all) as f32)
}

/// The mean over a footprint itself: an ellipse in one texel is that texel; over the middle of a picture
/// half 0 half 1, half; of one colour, that colour, also past the face's edge.
#[test]
fn the_mean_over_a_footprint_is_the_texels_by_their_area() {
    let near = |a: Vec3, b: Vec3| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6), "{a:?}, not {b:?}");
    let (t, s) = leaning([1.0, 0.5]);
    let thin = Cone { width: 1e-3, spread: 0.0 };
    near(footprint_mean(&t, &crate::spot::Spot { place: [0.3, 0.7], cone: thin, ..s }), [2.0, 5.0, 0.0]);
    let of = |f: fn(u32) -> f32| {
        let p = Picture { size: [8, 8], texels: (0..64).map(|i| [f(i); 3]).collect() };
        Textures::packed(&[p], &[[None, None, None, None, Some(0), None]])
    };
    near(footprint_mean(&of(|i| if i % 8 < 4 { 0.0 } else { 1.0 }), &s), [0.5; 3]);
    near(footprint_mean(&of(|_| 0.75), &crate::spot::Spot { place: [0.05, 0.9], ..s }), [0.75; 3]);
}

/// Over random spots on every side of a picture with random cells of 1 to 32 texels, each size as
/// strong, a read of more samples is nearer the mean over its footprint: how far each number of samples is
/// from it is printed, and of cells of one texel alone too, where it is not: the mean of many texels each
/// its own is the same all over, so the more a read blurs the nearer it is.
#[test]
fn more_samples_are_nearer_the_mean_over_the_footprint() {
    let mut seed = 7u64;
    let mut random = move || mr_seeded::below(&mut seed, 1 << 20) as f32 / (1 << 20) as f32;
    let spots: Vec<crate::spot::Spot> = (0..400).map(|k| {
        let (axis, back) = (k % 6 / 2, k % 2 == 1);
        let mut n = [0.0; 3];
        n[axis] = if back { -1.0 } else { 1.0 };
        let mut dir = [0; 3].map(|_| 2.0 * random() - 1.0);
        dir[axis] = -n[axis] * (0.05 + 0.95 * random());
        let cone = Cone { width: 0.01 + 0.05 * random(), spread: 0.01 };
        crate::spot::Spot { material: 1, side: k % 6, place: [random(), random()], t: random(), dir, n, cone, ..Default::default() }
    }).collect();
    let off = [1, 6].map(|sizes| {
        let mut texels = vec![[0.0f32; 3]; 64 * 64];
        for size in (0..sizes).map(|k| 1 << k) {
            let cells: Vec<Vec3> = (0..(64 / size) * (64 / size)).map(|_| [0; 3].map(|_| random())).collect();
            for (i, t) in texels.iter_mut().enumerate() {
                let c = cells[i / 64 / size * (64 / size) + i % 64 / size];
                *t = [0, 1, 2].map(|k| t[k] + c[k] / sizes as f32);
            }
        }
        let t = Textures::packed(&[Picture { size: [64, 64], texels }], &[[Some(0); 6]]);
        println!("cells of {sizes} sizes:");
        distances(&t, &spots)
    });
    let [one, two, four, .., sixteen] = off[1];
    assert!(two < one && four < two && sixteen <= four, "{off:?}");
}

/// The mean distance of a read of `t` by at most 1, 2, 4, 8 and 16 samples from the mean over its
/// footprint, over `spots`; each number's printed.
fn distances(t: &Textures, spots: &[crate::spot::Spot]) -> [f32; 5] {
    let l = Arc::new(made(t));
    let shown = Arc::new(t.clone());
    [1, 2, 4, 8, 16].map(|most| {
        let seen = super::super::Seen::of(Some(&shown), false, Some((&l, most)));
        let mut off: Vec<f32> = spots.iter().map(|s| {
            let (got, want) = (seen.surface(*s, &[super::super::Material { colour: [0.0; 3] }]), footprint_mean(t, s));
            got.iter().zip(want).map(|(a, b)| (a - b).abs()).sum::<f32>() / 3.0
        }).collect();
        off.sort_by(f32::total_cmp);
        let mean = off.iter().sum::<f32>() / off.len() as f32;
        println!("at most {most} samples: {mean:.4} from the mean over the footprint, half within {:.4}, all {:.4}", off[200], off[399]);
        mean
    })
}
