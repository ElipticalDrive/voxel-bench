//! A day's light in a frame: the spine shaded by shadow rays under the sun and sky of the
//! generators of an hour (`day_sunlight`, `day_lights`) renders, and two hours give different
//! images. A world with a sky (one feeding lights and sky) feeds the sunlight of the same
//! generator at its settings of the same names.
use mr_core::Graph;
use mr_parts::image::Image;

const SCREEN: [u32; 2] = [64, 40];

/// The third frame's image of the spine shaded by shadow rays at `hour`, 45 degrees north.
fn at(hour: f64) -> Image {
    let text = format!(
        "input view : camera data w=320 h=200
node cam = pinhole_camera
edge view -> cam.view
input world : world
node store = dense_grid
node walk = dda
node prim = primary
node shade = shadow_rays
node sun = day_sunlight hour={hour} latitude=45
node sky = day_lights hour={hour} latitude=45
edge world -> store.changes
edge store.volume -> walk.volume
edge cam.camera -> prim.camera
edge walk.query -> prim.query
edge prim.hits -> shade.hits
edge world -> shade.materials
edge sky.lights -> shade.sky
edge sun.lights -> shade.lights
edge cam.camera -> shade.camera
edge walk.query -> shade.query
edge view -> prim.view
edge view -> shade.view
output image = shade.colour
"
    );
    let g = Graph::parse(&text).unwrap();
    let mut p = mr_testing::compile_feeding(&g, &mr_parts::library(), Default::default()).map(mr_testing::fed).unwrap_or_else(|e| panic!("{e:?}"));
    mr_parts::set_size(&mut p, SCREEN).unwrap();
    p.frame().unwrap();
    p.frame().unwrap();
    let out = p.frame().unwrap();
    mr_parts::images(&out, Some(SCREEN)).remove(0).1
}

#[test]
fn two_hours_of_a_day_give_two_images() {
    let _keep = mr_core::Keep::new();
    let (morning, noon) = (at(8.5), at(12.0));
    assert_eq!(morning.rgb.len(), (SCREEN[0] * SCREEN[1]) as usize);
    assert!(noon.rgb.iter().any(|&c| c != [0; 3]), "noon lights the frame");
    let changed = morning.rgb.iter().zip(&noon.rgb).filter(|(a, b)| a != b).count();
    eprintln!("changed {changed}/{} between hour 8.5 and noon", morning.rgb.len());
    assert!(changed > 0, "two hours give the same image");
}

/// The stored sunlight the generator gives at `hour`, `latitude`, `day`.
fn generated(hour: f64, latitude: f64, day: f64) -> Vec<u32> {
    let node = format!("node sun = day_sunlight hour={hour} latitude={latitude} day={day}");
    let g = Graph::parse(&format!("{node}\noutput sun = sun.lights\n")).unwrap();
    let p = mr_testing::compile_feeding(&g, &mr_parts::library(), Default::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let out = mr_testing::frame_stored(&mut mr_testing::fed(p), [8, 8]).unwrap();
    out[0].1.to_vec()
}

#[test]
fn a_world_with_a_sky_feeds_the_generators_sunlight_at_its_settings() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    // The types of the world's lighting as the graph lit by the world's sun reads them.
    let inputs = mr_parts::inputs_of(&mr_testing::graph("spine-sunlit-medium.graph"));
    let ty = |input: &str| {
        let shown = inputs.iter().find(|i| i.0 == input);
        let shown = &shown.unwrap_or_else(|| panic!("{input}: {inputs:?}")).1;
        mr_core::input::stored_type(&lib, shown).expect("a stored type").ty
    };
    let (sun, sky) = (ty("world.lighting.lights"), ty("world.lighting.sky"));
    let all = mr_parts::worlds();
    let lit: Vec<_> = all.iter().filter(|w| w.1.member_of(sky).is_some()).collect();
    assert!(!lit.is_empty(), "no world has a sky");
    for (name, w) in &all {
        let feeds = w.member_of(sun).is_some();
        assert_eq!(feeds, lit.iter().any(|l| l.0 == *name), "{name}: sunlight only with a sky");
    }
    let days = [(12.0, 45.0, 80.0), (8.5, 30.0, 172.0), (17.25, -20.0, 355.0), (2.0, 10.0, 0.0)];
    for (hour, latitude, day) in days {
        let want = generated(hour, latitude, day);
        for (name, w) in &lit {
            let mut values: Vec<f64> = w.settings.iter().map(|s| s.1).collect();
            for (setting, v) in [("hour", hour), ("latitude", latitude), ("day", day)] {
                let i = w.settings.iter().position(|s| s.0 == setting);
                let i = i.unwrap_or_else(|| panic!("{name}: no {setting}"));
                values[i] = v;
            }
            let feed = w.member_of(sun).unwrap();
            let mut fed = feed(&values);
            assert_eq!(fed(), want, "{name} at hour {hour}, latitude {latitude}, day {day}");
            assert_eq!(fed(), want, "{name}: the same the next value");
        }
    }
}
