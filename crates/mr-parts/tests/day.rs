//! A day's light in a frame: the spine shaded by shadow rays under the sun and sky of the
//! generators of an hour (`day_sunlight`, `day_lights`) renders, and two hours give different
//! images. A world with a sky (one feeding lights and sky) feeds the sunlight of the same
//! generator at its input's knobs of the same names.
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

/// `words`, a world's stored lights (of type `lights`), as its input node hands them on at the
/// world input's knobs `said` (by name, the rest at their defaults): the knobs the world's type
/// hands its member `lighting.lights`, acting as that member's input node prepares them.
fn at_the_day(w: &mr_parts::World, lights: &mr_core::Port, words: Vec<u32>, said: &[(&str, f64)]) -> Vec<u32> {
    let said: Vec<(String, f64)> = said.iter().map(|&(k, v)| (k.to_string(), v)).collect();
    let knobs = mr_core::input::knobs(&(w.port)("world"), &said);
    mr_core::input::prepared(lights, &mr_core::input::of_member(&knobs, "lighting.lights"), words)
}

#[test]
fn a_world_with_a_sky_feeds_the_generators_sunlight_at_its_knobs() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    // The types of the world's lighting as the graph lit by the world's sun reads them.
    let inputs = mr_parts::inputs_of(&mr_testing::graph("spine-sunlit-medium.graph"));
    let ty = |input: &str| {
        let shown = inputs.iter().find(|i| i.0 == input);
        let shown = &shown.unwrap_or_else(|| panic!("{input}: {inputs:?}")).1;
        mr_core::input::stored_type(&lib, shown).expect("a stored type")
    };
    let (lights, sky) = (ty("world.lighting.lights"), ty("world.lighting.sky").ty);
    let sun = lights.ty;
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
            let values: Vec<f64> = w.settings.iter().map(|s| s.1).collect();
            let mut fed = w.member_of(sun).unwrap()(&values);
            let knobs = [("hour", hour), ("latitude", latitude), ("day", day)];
            let at = at_the_day(w, &lights, fed(), &knobs);
            // The sun is the list's first light; a world may state more beside it.
            let sun = |words: &[u32]| words[..want.len()].to_vec();
            assert_eq!(sun(&at), want, "{name} at hour {hour}, latitude {latitude}, day {day}");
            assert_eq!(sun(&at_the_day(w, &lights, at.clone(), &knobs)), want, "{name}: made twice, the same");
        }
    }
}

/// The world input's knob `hour` moves the sun of a world with one: fed at two hours, its
/// light's two directions (words 1 to 3) differ, each that of the generator's sunlight at that
/// hour (the solar-position rule, `Day::sun`); a world with no sun (its lights a point light
/// alone, kind 0) is fed unchanged by the knob.
#[test]
fn the_world_inputs_hour_moves_its_sun_and_leaves_a_world_without_one() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let inputs = mr_parts::inputs_of(&mr_testing::graph("spine-sunlit-medium.graph"));
    let shown = &inputs.iter().find(|i| i.0 == "world.lighting.lights").expect("its lights").1;
    let lights = mr_core::input::stored_type(&lib, shown).expect("a stored type");
    let (n, all) = (lights.stored.expect("stored").words, mr_parts::worlds());
    let (name, w) = all.iter().find(|w| w.1.member_of(lights.ty).is_some()).expect("a world with a sun");
    let values: Vec<f64> = w.settings.iter().map(|s| s.1).collect();
    let fed = w.member_of(lights.ty).unwrap()(&values)();
    let at = |hour: f64| at_the_day(w, &lights, fed.clone(), &[("hour", hour)])[1..4].to_vec();
    let (morning, afternoon) = (at(9.0), at(15.0));
    assert_ne!(morning, afternoon, "{name}: two hours, one direction");
    for (hour, got) in [(9.0, morning), (15.0, afternoon)] {
        assert_eq!(got, generated(hour, 45.0, 80.0)[1..4], "{name} at hour {hour}");
    }
    let mut point = vec![0u32; n];
    point[1..7].copy_from_slice(&[1.0f32, 2.0, 3.0, 0.5, 0.5, 0.5].map(f32::to_bits));
    assert_eq!(at_the_day(w, &lights, point.clone(), &[("hour", 9.0)]), point, "a point light moved by the day");
}

/// The day's knobs move the light the day feeds, the first of a world's list, alone: a world
/// stating direction lights of its own beside it is fed them unmoved at an hour off the
/// default, its first light the day's sun at that hour.
#[test]
fn the_days_knobs_leave_the_worlds_own_direction_lights_unmoved() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let inputs = mr_parts::inputs_of(&mr_testing::graph("spine-shadow-rays.graph"));
    let shown = &inputs.iter().find(|i| i.0 == "world.lighting.lights").expect("its lights").1;
    let lights = mr_core::input::stored_type(&lib, shown).expect("a stored type");
    let n = lights.stored.expect("stored").words;
    let nine = generated(9.0, 45.0, 80.0);
    let direction = |l: &[u32]| l[0] == nine[0];
    let mut stating = 0;
    for (name, w) in mr_parts::worlds().iter() {
        let values: Vec<f64> = w.settings.iter().map(|s| s.1).collect();
        let Some(feed) = w.member_of(lights.ty) else { continue };
        let fed = feed(&values)();
        if !fed.chunks(n).skip(1).any(direction) {
            continue;
        }
        stating += 1;
        let at = at_the_day(w, &lights, fed.clone(), &[("hour", 9.0)]);
        assert_eq!(at[n..], fed[n..], "{name}: its own lights moved by the day");
        assert_eq!(at[1..4], nine[1..4], "{name}: the day's sun at hour 9");
    }
    assert!(stating > 0, "no world states a direction light of its own");
}

/// A world whose lights move by its feed (a light of its list differing from one value to the
/// next, the sun apart: it moves by the day's knobs): the lit frame of a shipped graph changes
/// from frame to frame with it, the world's geometry fixed, and agrees with its reference.
#[test]
fn a_world_feeding_a_light_that_moves_changes_the_lit_frame_as_the_reference() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let inputs = mr_parts::inputs_of(&mr_testing::graph("spine-shadow-rays.graph"));
    let shown = &inputs.iter().find(|i| i.0 == "world.lighting.lights").expect("its lights").1;
    let lights = mr_core::input::stored_type(&lib, shown).expect("a stored type");
    let n = lights.stored.expect("stored").words;
    let moving: Vec<&str> = mr_parts::worlds()
        .iter()
        .filter_map(|(name, w)| {
            let values: Vec<f64> = w.settings.iter().map(|s| s.1).collect();
            let mut feed = w.member_of(lights.ty)?(&values);
            let (a, b) = (feed(), feed());
            assert_eq!(a.len() % n, 0, "{name}: whole lights");
            let moved = a.chunks(n).zip(b.chunks(n)).filter(|(x, y)| x != y).count();
            (moved > 0).then_some(*name)
        })
        .collect();
    assert_eq!(moving.len(), 1, "one world's lights move by its feed: {moving:?}");
    let world = moving[0];
    let g = mr_testing::graph("spine-shadow-rays.graph");
    let options = mr_core::Options { builds: mr_core::Builds::Wait, ..Default::default() };
    if let Some(program) = mr_testing::compiled(&g, &lib, options) {
        let mut fed = mr_parts::Fed::with(program.unwrap_or_else(|e| panic!("{e:?}")), world).unwrap();
        mr_parts::set_size(&mut fed, SCREEN).unwrap();
        let mut frame = || mr_parts::images(&fed.frame().unwrap(), Some(SCREEN)).remove(0).1;
        let (_, second, third) = (frame(), frame(), frame());
        assert_ne!(second.rgb, third.rgb, "{world}: a light moved, the frame did not");
    }
    let pairs = [("shadow-rays", "shadow-rays"), ("soft-shadows", "soft-shadows"), ("sunlit-medium", "sunlit-medium")];
    for (name, reference) in pairs.map(|(n, r)| (format!("spine-{n}"), format!("reference-{r}"))) {
        let r = mr_testing::graph(&format!("{reference}.graph"));
        // Both fed the reference's camera: what is compared is the technique, within the bound
        // its own components state given equal inputs.
        let g = with_the_camera_of(&mr_testing::graph_text(&format!("{name}.graph")), &r);
        let steps = mr_testing::rounding_bound(&lib, &g);
        if let Some(ran) = mr_testing::as_reference_at(&g, &r, world, &[], SCREEN, 3, steps) {
            ran.unwrap_or_else(|e| panic!("{name} on {world}, within {steps} steps: {e}"));
        }
    }
}

/// The graph `text` with each node it feeds from its inputs alone that `reference` holds under
/// the same name (the point of view both render from) made the reference's component there.
fn with_the_camera_of(text: &str, reference: &Graph) -> Graph {
    let g = Graph::parse(text).unwrap();
    let sources = |g: &Graph| -> Vec<mr_core::graph::NodeSpec> {
        let fed_by_a_node = |n: &&mr_core::graph::NodeSpec| {
            g.edges.iter().any(|e| e.to.node == n.id && g.nodes.iter().any(|m| m.id == e.from.node))
        };
        g.nodes.iter().filter(|n| !fed_by_a_node(n)).cloned().collect()
    };
    let theirs = sources(reference);
    let mut made = text.to_string();
    for ours in sources(&g) {
        let Some(t) = theirs.iter().find(|t| t.id == ours.id) else { continue };
        let line = |c: &str| format!("node {} = {c}", ours.id);
        assert!(text.lines().any(|l| l == line(&ours.component)), "{}: not a line of its own", ours.id);
        made = made.replace(&line(&ours.component), &line(&t.component));
    }
    assert_ne!(made, text, "no source shared with the reference");
    Graph::parse(&made).unwrap()
}
