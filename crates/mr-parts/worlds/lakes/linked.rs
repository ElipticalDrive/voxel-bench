//! The world's tests linked against the library as other crates link it (`tests/linked.rs`):
//! those reaching mr-testing, which the unit tests may not (`tests/one_library.rs`).

/// The lakes' sun, at hours and latitudes casting the hills' shadows on the water, lights the
/// graph shaded through a medium under it as it lights that graph's reference
/// ([`mr_testing::reference_of`]), every frame: every pixel's colour within the rounding bound
/// its components state ([`mr_testing::rounding_bound`]; the march in f32 against its f64).
#[test]
fn its_sun_lights_the_sunlit_graph_as_its_reference() {
    let _keep = mr_core::Keep::new();
    let g = mr_testing::graph("spine-sunlit-medium");
    let (name, r) = mr_testing::reference_of("spine-sunlit-medium", &g).unwrap_or_else(|e| panic!("{e}"));
    let steps = mr_testing::rounding_bound(&mr_parts::library(), &g);
    let shape = mr_parts::worlds().into_iter().find(|w| w.0 == "lakes").expect("the lakes").1.small;
    for (hour, latitude, day) in [(12.0, 45.0, 80.0), (8.5, 30.0, 172.0), (17.0, -20.0, 355.0)] {
        let sun = [("hour", hour), ("latitude", latitude), ("day", day)];
        // The day, a knob of each graph's world input.
        let at_the_day = |g: &mr_core::Graph| {
            let mut g = g.clone();
            for i in g.inputs.iter_mut().filter(|i| i.ty == "world") {
                i.fields.extend(sun.iter().map(|&(k, v)| (k.to_string(), v)));
            }
            g
        };
        let ran = mr_testing::as_reference_at(&at_the_day(&g), &at_the_day(&r), "lakes", shape, [64, 40], 3, steps);
        match ran {
            None => println!("its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("against {name} at hour {hour}: {e}")),
        }
    }
}
