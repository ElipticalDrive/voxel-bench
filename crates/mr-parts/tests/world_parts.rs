//! The world is one input node of a graph, its parts given where a node reads them: in a
//! shipped graph, a part no node reads (lighting where the view requests none, pictures
//! without textures) is no input of the program, so it is neither fed, stored nor bound.
use mr_core::{Graph, Program};

/// The inputs a program of `text` is fed.
fn inputs(text: &str) -> Vec<String> {
    let lib = mr_parts::library();
    let p = Program::compile(&Graph::parse(text).unwrap(), &lib).unwrap_or_else(|e| panic!("{e:?}"));
    p.inputs().into_iter().map(|(n, _)| n).collect()
}

#[test]
fn a_graph_reading_no_lighting_is_fed_none() {
    let lit = mr_testing::graph_text("spine.graph");
    let unlit = lit.replace("lighting=1", "lighting=0");
    assert_ne!(lit, unlit);
    let (lit, unlit) = (inputs(&lit), inputs(&unlit));
    assert!(lit.iter().any(|n| n == "world.lighting.sky"), "{lit:?}");
    assert!(unlit.iter().all(|n| !n.starts_with("world.lighting")), "{unlit:?}");
    assert!(unlit.iter().any(|n| n == "world.geometry") && unlit.iter().any(|n| n == "world.materials.colours"), "{unlit:?}");
}

#[test]
fn a_graph_without_textures_holds_no_pictures() {
    let textured = mr_testing::graph_text("textured.graph");
    let plain = textured.replace(" textures=1", "");
    assert_ne!(textured, plain);
    let (textured, plain) = (inputs(&textured), inputs(&plain));
    assert!(textured.iter().any(|n| n == "world.materials.pictures"), "{textured:?}");
    assert!(plain.iter().all(|n| n != "world.materials.pictures"), "{plain:?}");
    let spine = inputs(&mr_testing::graph_text("spine.graph"));
    assert!(spine.iter().all(|n| !n.contains("pictures")), "{spine:?}");
}
