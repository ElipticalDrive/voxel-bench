//! The world's tests linked against the library as other crates link it (`tests/linked.rs`):
//! those reaching mr-testing, which the unit tests may not (`tests/one_library.rs`).

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("size", 32.0), ("relief", 12.0), ("hill", 8.0), ("level", 6.0)];
        match mr_testing::as_the_reference(graph, "lakes", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

/// The lakes' sun, at hours and latitudes casting the hills' shadows on the water, lights the
/// graph shaded through a medium under it as it lights that graph's reference, every frame:
/// every pixel's colour within 3 rounding steps of the reference's (the march in f32 against
/// its f64).
#[test]
fn its_sun_lights_the_sunlit_graph_as_its_reference() {
    let _keep = mr_core::Keep::new();
    let g = mr_testing::graph("spine-sunlit-medium.graph");
    let references = mr_testing::references_at_the_ends_of(&g);
    assert!(!references.is_empty(), "no shipped reference graph has its ends");
    let shape = [("size", 32.0), ("relief", 12.0), ("hill", 8.0), ("level", 6.0)];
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
        for (name, r) in &references {
            let (graph, r) = (at_the_day(&g), at_the_day(r));
            let ran = mr_testing::as_reference_at(&graph, &r, "lakes", &shape, [64, 40], 3, 3);
            match ran {
                None => println!("its devices cannot be opened here"),
                Some(r) => r.unwrap_or_else(|e| panic!("against {name} at hour {hour}: {e}")),
            }
        }
    }
}
