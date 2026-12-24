//! A light's size (the feature `extent`): soft shadows made without it are shadow rays bit for
//! bit, on the CPU and on the GPU, on the tests' world: a comparison of two structures, which
//! the world feeds alike (run on every world before, the others showed nothing more); a view asking it is refused for a graph whose
//! lit output a reader of lights without it gives, naming the output and the edges.
use mr_core::{Graph, Options};
use mr_core::graph::NodeSpec;
use mr_testing::{edge_mut, end, graph, on_gpu};

const SCREEN: [u32; 2] = [64, 40];


/// `g` with every node on the device (a unit `gpu` added).
fn all_on_gpu(g: &Graph) -> Graph {
    let mut g = g.clone();
    on_gpu(&mut g, |_| true);
    g
}

/// Whether the view of `g` asks the extent.
fn asks_extent(g: &Graph) -> bool {
    g.inputs.iter().any(|i| i.name == "view" && i.fields.iter().any(|f| f.0 == "extent"))
}

/// `g` with its view asking the extent, or not.
fn asking(g: &Graph, extent: bool) -> Graph {
    let mut g = g.clone();
    let view = g.inputs.iter_mut().find(|i| i.name == "view").expect("a view");
    view.fields.retain(|f| f.0 != "extent");
    if extent {
        view.fields.push(("extent".into(), 1.0));
    }
    g
}

/// `g` with its lights those of a sun 0.3 radians across.
fn sized_sun(g: &Graph) -> Graph {
    let mut g = g.clone();
    let knobs = vec![("hour".into(), 10.0), ("latitude".into(), 45.0), ("sun_size".into(), 0.3)];
    let (component, id) = ("day_sunlight".into(), "sun".into());
    g.nodes.push(NodeSpec { id, component, knobs, unit: None, api: None, on: vec![], places: Default::default() });
    edge_mut(&mut g, "world", "shade.lights").from = end("sun.lights");
    g
}

/// The words of the third frame of `g` fed `world`; `None` where its device is not here.
fn third(g: &Graph, world: &str) -> Option<Vec<u32>> {
    let lib = mr_parts::library();
    let options = Options { builds: mr_core::Builds::Wait, ..Default::default() };
    let program = mr_testing::compiled(g, &lib, options)?.unwrap_or_else(|e| panic!("{e:?}"));
    let mut fed = mr_parts::Fed::with(program, world).unwrap();
    mr_parts::set_size(&mut fed, SCREEN).unwrap();
    fed.frame().unwrap();
    fed.frame().unwrap();
    Some(mr_testing::frame_stored(&mut fed, SCREEN).unwrap().remove(0).1.to_vec())
}

/// The words of the third frame of `g`, its generators fed from outside (as the bench does).
fn third_fed(g: &Graph) -> Vec<u32> {
    let p = mr_testing::compile_feeding(g, &mr_parts::library(), Default::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let mut fed = mr_testing::fed(p);
    mr_parts::set_size(&mut fed, SCREEN).unwrap();
    fed.frame().unwrap();
    fed.frame().unwrap();
    mr_testing::frame_stored(&mut fed, SCREEN).unwrap().remove(0).1.to_vec()
}

#[test]
fn soft_shadows_made_without_the_extent_are_shadow_rays_bit_for_bit() {
    let _keep = mr_core::Keep::new();
    let soft = graph("spine-soft-shadows");
    assert!(asks_extent(&soft), "the soft graph asks the extent");
    let without = asking(&soft, false);
    let hard = graph("spine-shadow-rays");
    let world = mr_testing::tests_world();
    for (s, h) in [(without.clone(), hard.clone()), (all_on_gpu(&without), all_on_gpu(&hard))] {
        let Some(a) = third(&s, world) else { continue };
        assert_eq!(Some(a), third(&h, world), "{world}: soft shadows without the extent");
    }
    // Asked, the extent shows: a sun 0.3 radians across shades otherwise than its centre.
    let (asked, centre) = (third_fed(&sized_sun(&soft)), third_fed(&sized_sun(&hard)));
    let differs = asked.iter().zip(&centre).filter(|(a, b)| a != b).count();
    eprintln!("{differs} words of the extent asked differ from shadow rays");
    assert!(differs > 0, "the extent asked changes nothing under a sun 0.3 radians across");
}

#[test]
fn a_view_asking_the_extent_is_refused_for_a_graph_holding_a_hard_reader() {
    let lib = mr_parts::library();
    let spine = graph("spine-shadow-rays");
    // `spine` with its shading made by `component`.
    let shaded_by = |component: &str| {
        let mut g = spine.clone();
        let shade = g.nodes.iter_mut().find(|n| n.id == "shade").expect("the shading");
        shade.component = component.into();
        g
    };
    let reference = |g: &Graph| mr_parts::pipeline::reference_of(&lib, g).unwrap_or_else(|e| panic!("{e}"));
    let graphs = [
        ("shadow rays", spine.clone()),
        ("ambient occlusion", shaded_by("ambient_occlusion")),
        ("corner ambient occlusion", shaded_by("corner_ao")),
        ("the reference of shadow rays", reference(&spine)),
        ("a sunlit medium", graph("spine-sunlit-medium")),
        ("the reference of a sunlit medium", reference(&graph("spine-sunlit-medium"))),
    ];
    for (holding, g) in graphs {
        let g = asking(&g, true);
        let Some(made) = mr_testing::compiled(&g, &lib, Options::default()) else { continue };
        let Err(errors) = made else { panic!("{holding}: a view asking the extent compiled") };
        let refusal = errors
            .iter()
            .find(|e| e.at == "image" && e.reason.contains("`extent`"))
            .unwrap_or_else(|| panic!("{holding}: no refusal of the output for the extent: {errors:?}"));
        assert!(refusal.reason.contains(" -> "), "{holding}: no edge named: {}", refusal.reason);
        eprintln!("{holding}: {}", refusal.reason);
    }
}

