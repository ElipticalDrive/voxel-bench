//! The world's tests linked against the library as other crates link it (`tests/linked.rs`):
//! those reaching mr-testing, which the unit tests may not (`tests/one_library.rs`).

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("extent", 32.0), ("islands", 4.0), ("small", 2.0), ("large", 4.0), ("bridges", 1.0)];
        match mr_testing::as_the_reference(graph, "islands", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}
