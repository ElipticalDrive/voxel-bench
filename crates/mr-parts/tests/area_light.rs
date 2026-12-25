//! An area light in a world's list, seen by one shipped structure: on the top of a block half the
//! height of the light's lower part away, the share of the light worked by hand. (That each
//! technique finds an area light's share, and each shading lights by it, as its type's reference
//! does is the component checks', whose lights hold one: `light_mix`.)
use mr_core::{Builds, BuiltStructure, Options};
use mr_testing::{all_on_gpu, compiled, set_field, structure};

const SIDE: u32 = 48;

/// The world's lights, as the input node of the world's member.
const LIGHTS: &str = "world.lighting.lights";

/// The shipped structure asking the lights' size, its view close above the top (at y = 1) of the
/// middle one of the blocks at x = 0, 2, 4 and wholly on it.
fn over_the_block() -> BuiltStructure {
    let mut g = structure("spine-sunlit view.extent=1");
    let eye = [("x", 2.5), ("y", 1.5), ("z", 0.49), ("tx", 2.5), ("ty", 1.0), ("tz", 0.5)];
    for (field, value) in eye.into_iter().chain([("w", f64::from(SIDE)), ("h", f64::from(SIDE))]) {
        set_field(&mut g, "view", field, Some(value));
    }
    g
}

/// One light of `kind` in its stored form (kind; place; strength; angular size; the half-edges
/// u, v): at (6, 1.5, 0.5), of `strength`, half-edges (0, 1, 0) and (0, 0, 1) (an area: kind 2; a
/// point at the area's centre: kind 0).
fn lamp(kind: u32, strength: f32) -> Vec<u32> {
    let s = strength;
    let fs = [6.0, 1.5, 0.5, s, s, s, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    std::iter::once(kind).chain(fs.map(f32::to_bits)).collect()
}

/// What `g` shows under each of `lights`, the colours of a pixel summed; `None` where its device
/// does not open.
fn shown<const N: usize>(g: &BuiltStructure, lights: [Vec<u32>; N]) -> Option<[Vec<f64>; N]> {
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = compiled(g, &mr_parts::library(), options)?.unwrap_or_else(|e| panic!("{e:?}"));
    let mut p = mr_parts::Fed::with(p, mr_testing::pictured_by_side()).unwrap_or_else(|e| panic!("{e}"));
    mr_parts::set_size(&mut p, [SIDE; 2]).unwrap();
    p.feeder.feed(&mut p.program).unwrap_or_else(|e| panic!("{e}"));
    let element = p.program.input_element(LIGHTS).unwrap_or_else(|e| panic!("{e}: {:?}", p.program.inputs())).clone();
    Some(lights.map(|light| {
        p.program.set_input(LIGHTS, &element, light).unwrap_or_else(|e| panic!("{e}"));
        let out = p.program.next_values().unwrap_or_else(|e| panic!("{e}"));
        let image = out.into_iter().find(|o| o.name == "image").expect("an output image");
        image.words.chunks(3).map(|c| c.iter().map(|w| f64::from(f32::from_bits(*w))).sum()).collect()
    }))
}

/// The light spans y from 0.5 to 2.5. From a point of the block's top, at y = 1, its part above
/// y = 1 is seen with nothing in between, its part below lies behind the block itself and the
/// next: 3/4 of it is seen, from every point alike. A light with no size at its centre, y = 1.5, is seen
/// whole; so, per pixel, what the area adds to the unlit picture over what the point adds is the
/// share seen. Each ray finds all or nothing, 3/4 of them all: over the n = 48 x 48 pixels, one ray
/// each at least, their mean is within 4 sqrt(3/16 / n) = 0.037 of 3/4. (A light taken for its
/// centre gives 1; its square taken for the disc within it, 0.80.)
#[test]
fn a_block_s_top_sees_three_quarters_of_a_light_reaching_below_it() {
    let _keep = mr_core::Keep::new();
    let here = over_the_block();
    let mut there = here.clone();
    all_on_gpu(&mut there);
    for (on, g) in [("cpu", here), ("gpu", there)] {
        let Some([dark, point, area]) = shown(&g, [lamp(0, 0.0), lamp(0, 2.0), lamp(2, 2.0)]) else {
            eprintln!("{on}: no device, skipped");
            continue;
        };
        assert!(dark.len() == (SIDE * SIDE) as usize && point.iter().zip(&dark).all(|(p, d)| p > d), "{on}: the point is not seen from everywhere");
        let shares: Vec<f64> = (0..dark.len()).map(|i| (area[i] - dark[i]) / (point[i] - dark[i])).collect();
        assert!(shares.iter().all(|s| (-1e-3..=1.001).contains(s)), "{on}: a share beyond none or all");
        let (n, mean) = (shares.len() as f64, shares.iter().sum::<f64>() / shares.len() as f64);
        eprintln!("{on}: {mean} of the light seen");
        assert!((mean - 0.75).abs() <= 4.0 * (3.0 / 16.0 / n).sqrt(), "{on}: {mean} of the light seen, 3/4 by hand");
    }
}
