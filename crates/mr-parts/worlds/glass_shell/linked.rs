//! The world's tests linked against the library as other crates link it (`tests/linked.rs`):
//! those reaching mr-testing, which the unit tests may not (`tests/one_library.rs`).

/// The graph shaded through panes shows the shell as its reference graph
/// ([`mr_testing::reference_of`]) shows it, every frame, the cube's edge 1 and 2 and cells edited: every pixel's colour within
/// the rounding bound its components state ([`mr_testing::rounding_bound`]; the front-to-back
/// sums in f32 against the back-to-front ones in f64).
#[test]
fn the_transparent_graph_shows_it_as_its_reference() {
    let _keep = mr_core::Keep::new();
    let graph = "spine-transparency.graph";
    let (name, r) = mr_testing::reference_of(graph, &mr_testing::graph(graph)).unwrap_or_else(|e| panic!("{e}"));
    let plain = [("size", 1.0), ("edits", 0.0), ("seed", 0.0)];
    for settings in [plain, [("size", 2.0), ("edits", 3.0), ("seed", 5.0)]] {
        match mr_testing::as_reference(graph, &r, "glass_shell", &settings, [64, 40], 3) {
            None => println!("its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("against {name} at {settings:?}: {e}")),
        }
    }
}
