use super::*;
use crate::edges::ray_query::{Hit, Plain, Rules, nearest_cell_in};

/// Solid cells, each with its material.
type Solid = Vec<([i32; 3], u16)>;

/// A query over a list of solid cells, by the references' walk.
struct Cells(Solid);

impl RayQuery<Plain> for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
        nearest_cell_in(&self.0, ray, tmax, Rules::default(), Plain::NONE)
    }
}

/// The cells of the box from `low` to `high` (both in it) that `keep` keeps.
fn cells(low: [i32; 3], high: [i32; 3], keep: impl Fn([i32; 3]) -> bool) -> Solid {
    let span = |k: usize| low[k]..=high[k];
    span(0).flat_map(|x| span(1).flat_map(move |y| span(2).map(move |z| [x, y, z]))).filter(|&c| keep(c)).map(|c| (c, 1)).collect()
}

const UP: Light = Light::direction([0.0, 1.0, 0.0], [1.0; 3], 0.0);
const KNOBS: Knobs = Knobs { size: 64, filter: 0, bias: 1.0, search: 8 };
/// As far as a light reaches here.
const FAR: f32 = 1000.0;
/// How far a shaded point lies off its face.
const OFF: f32 = 1.0 / 1024.0;

/// A floor of 12 x 12 cells, its top at y = 0, and points all over it, `step` apart.
fn floor(step: f32) -> (Solid, Vec<[f32; 3]>) {
    let n = (12.0 / step) as i32;
    let at = move |i: i32| (i as f32 + 0.5) * step;
    let points = (0..n).flat_map(|i| (0..n).map(move |j| [at(i), OFF, at(j)])).collect();
    (cells([0, -1, 0], [11, -1, 11], |_| true), points)
}

/// Under a slab the floor is shadowed, the rest of it lit, but within a texel of its edge.
#[test]
fn a_slab_shadows_the_floor_under_it() {
    let (mut world, points) = floor(0.25);
    world.extend(cells([4, 3, 4], [7, 3, 7], |_| true));
    let map = Map::cast(&UP, false, FAR, &points, &Cells(world), &KNOBS);
    let Laid::Sheet { side, .. } = map.laid else { panic!("a direction light's sheet") };
    let (mut lit, mut dark) = (0, 0);
    for p in points {
        // How far inside the slab's outline, negative outside.
        let inside = [p[0], p[2]].map(|c| (c - 4.0).min(8.0 - c)).into_iter().fold(f32::MAX, f32::min);
        let share = map.share(p, &KNOBS).expect("cast for it");
        if inside.abs() > side {
            assert_eq!(share, if inside > 0.0 { 0.0 } else { 1.0 }, "{p:?}");
            *(if inside > 0.0 { &mut dark } else { &mut lit }) += 1;
        }
    }
    assert!(lit > 1000 && dark > 100, "{lit} lit, {dark} dark");
}

/// A point light in a closed box lights the faces inside it, none of those outside.
#[test]
fn a_light_in_a_closed_box_lights_its_inside_alone() {
    let shell = Cells(cells([0; 3], [6; 3], |c| c.iter().any(|&x| x == 0 || x == 6)));
    let light = Light::point([3.4, 3.6, 3.5], [1.0; 3]);
    let mut points = vec![];
    for a in 0..3 {
        for (i, j) in (1..6).flat_map(|i| (1..6).map(move |j| (i, j))) {
            for (at, inner) in [(1.0 + OFF, true), (6.0 - OFF, true), (-OFF, false), (7.0 + OFF, false)] {
                let mut p = [0.0; 3];
                (p[a], p[(a + 1) % 3], p[(a + 2) % 3]) = (at, i as f32 + 0.5, j as f32 + 0.5);
                points.push((p, inner));
            }
        }
    }
    let at: Vec<_> = points.iter().map(|&(p, _)| p).collect();
    let map = Map::cast(&light, false, FAR, &at, &shell, &KNOBS);
    for (p, inner) in points {
        assert_eq!(map.share(p, &KNOBS), Some(if inner { 1.0 } else { 0.0 }), "{p:?}");
    }
}

/// Seen across an extent of nothing, every kind of light is as one seen at its centre, bit for
/// bit, at every filter.
#[test]
fn an_extent_of_nothing_changes_nothing() {
    let (mut world, points) = floor(0.5);
    world.extend(cells([4, 3, 4], [7, 3, 7], |c| c != [5, 3, 5]));
    let world = Cells(world);
    let slanted = Light::direction(lights::unit([0.3, 1.0, 0.2]), [1.0; 3], 0.0);
    let point = Light::point([5.5, 7.0, 6.5], [1.0; 3]);
    for light in [UP, slanted, point, Light { kind: Kind::Area, ..point }] {
        for filter in 0..=3 {
            let k = Knobs { filter, ..KNOBS };
            let [with, without] = [true, false].map(|extent| Map::cast(&light, extent, FAR, &points, &world, &k));
            for &p in &points {
                assert_eq!(with.share(p, &k).map(f32::to_bits), without.share(p, &k).map(f32::to_bits), "{p:?}, filter {filter}");
            }
        }
    }
}

/// A half plane's edge above a floor: its penumbra along x is as wide as the light's disc makes
/// it, 2 tan(radius) times the height of the edge's top, within a texel.
#[test]
fn a_penumbra_is_as_wide_as_the_light_makes_it() {
    let (mut world, points) = floor(0.5);
    world.extend(cells([-20, 3, -20], [5, 3, 31], |_| true));
    let k = Knobs { size: 128, search: 16, ..KNOBS };
    for radius in [0.05f32, 0.1, 0.15] {
        let light = Light { size: 2.0 * radius.atan(), ..UP };
        let map = Map::cast(&light, true, FAR, &points, &Cells(world.clone()), &k);
        let Laid::Sheet { side, .. } = map.laid else { panic!("a direction light's sheet") };
        let steps = 16.0;
        let shares: Vec<f32> = (0..).map(|i| 1.0 + i as f32 * side / steps).take_while(|&x| x < 11.0).map(|x| map.share([x, OFF, 6.0], &k).expect("cast for it")).collect();
        assert!(shares[0] == 0.0 && shares[shares.len() - 1] == 1.0);
        let texels = shares.iter().filter(|&&s| s > 0.0 && s < 1.0).count() as f32 / steps;
        let wide = 2.0 * radius * 4.0 / side;
        assert!((texels - wide).abs() <= 1.0, "radius {radius}: {texels} texels, not {wide}");
    }
}

/// Under an area light over the edge, 8 above the floor and 4 above the half plane's top: the
/// penumbra is twice half the light's diagonal wide there, within a texel.
#[test]
fn an_area_lights_penumbra_is_as_wide_as_its_diagonal_makes_it() {
    let (mut world, points) = floor(0.5);
    world.extend(cells([-20, 3, -20], [5, 3, 31], |_| true));
    // The bias covers the slant of the floor seen from the light.
    let k = Knobs { size: 128, search: 16, bias: 4.0, ..KNOBS };
    for half in [0.25f32, 0.5] {
        let (u, v) = ([half, 0.0, 0.0], [0.0, 0.0, half]);
        let light = Light { kind: Kind::Area, u, v, ..Light::point([6.0, 8.0, 6.03], [1.0; 3]) };
        let map = Map::cast(&light, true, FAR, &points, &Cells(world.clone()), &k);
        let (side, steps) = (2.0 * 8.0 / 128.0, 16.0);
        let shares: Vec<f32> = (0..=384).map(|i| 4.5 + i as f32 * side / steps).map(|x| map.share([x, OFF, 6.0], &k).expect("cast for it")).collect();
        assert!(shares[0] == 0.0 && shares[384] == 1.0, "half {half}: {} to {}", shares[0], shares[384]);
        let texels = shares.iter().filter(|&&s| s > 0.0 && s < 1.0).count() as f32 / steps;
        let wide = 2.0 * half * 2.0f32.sqrt() / side;
        assert!((texels - wide).abs() <= 1.0, "half {half}: {texels} texels, not {wide}");
    }
}

/// Of a point it was not cast for a map says nothing: past the sheet's points to a side, under or
/// over them; towards a face of the cube none of them lies on.
#[test]
fn a_map_says_nothing_of_points_it_was_not_cast_for() {
    let (world, points) = floor(0.5);
    let world = Cells(world);
    let sheet = Map::cast(&UP, false, FAR, &points, &world, &KNOBS);
    for p in [[-1.0, OFF, 6.0], [6.0, OFF, 13.0], [6.0, -2.0, 6.0], [6.0, 2.0, 6.0]] {
        assert_eq!(sheet.share(p, &KNOBS), None, "{p:?}");
    }
    let cube = Map::cast(&Light::point([6.0, 20.0, 6.0], [1.0; 3]), false, FAR, &points, &world, &KNOBS);
    assert_eq!([[6.0, 5.0, 6.0], [6.0, 25.0, 6.0]].map(|p| cube.share(p, &KNOBS)), [Some(1.0), None]);
    assert_eq!(Map::cast(&UP, false, FAR, &[], &world, &KNOBS).share(points[0], &KNOBS), None);
}

/// A slab 1200 over half the floor shadows it once the light reaches as far, however much farther.
#[test]
fn a_slab_beyond_the_light_s_reach_shadows_nothing() {
    let (mut world, points) = floor(0.5);
    world.extend(cells([0, 1200, 0], [5, 1200, 11], |_| true));
    let world = Cells(world);
    for (far, shadowed) in [(1000.0, false), (2000.0, true), (65536.0, true)] {
        let map = Map::cast(&UP, false, far, &points, &world, &KNOBS);
        let Laid::Sheet { side, .. } = map.laid else { panic!("a direction light's sheet") };
        for p in points.iter().filter(|p| (p[0] - 6.0).abs() > side) {
            assert_eq!(map.share(*p, &KNOBS), Some(if shadowed && p[0] < 6.0 { 0.0 } else { 1.0 }), "{p:?}, reaching {far}");
        }
    }
}
