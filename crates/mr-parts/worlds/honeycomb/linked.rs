//! The world's tests linked against the library as other crates link it (`tests/linked.rs`):
//! those reaching mr-testing, which the unit tests may not (`tests/one_library.rs`).

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("size", 24.0), ("hex", 8.0), ("thickness", 1.0), ("storey", 6.0)];
        match mr_testing::as_the_reference(graph, "honeycomb", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}
