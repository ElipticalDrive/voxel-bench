//! A light's size (the feature `extent`): soft shadows made without it are shadow rays bit for
//! bit, on every world, on the CPU and on the GPU; a view asking it is refused for a graph whose
//! lit output a reader of lights without it gives, naming the output and the edges.
use mr_core::{Graph, Options};
use mr_testing::graph_text;

const SCREEN: [u32; 2] = [64, 40];
/// The view's line of the shipped graphs, which state no extent but those of the soft pair.
const VIEW: &str = "input view : camera data w=320 h=200";

/// `text` with every node on the device (a kernel `gpu` added).
fn on_gpu(text: &str) -> String {
    let lines = text.lines().map(|l| if l.starts_with("node ") { format!("{l} in gpu\n") } else { format!("{l}\n") });
    "kernel gpu = gpu\n".to_string() + &lines.collect::<String>()
}

/// The words of the third frame of `text` fed `world`; `None` where its device is not here.
fn third(text: &str, world: &str) -> Option<Vec<u32>> {
    let lib = mr_parts::library();
    let g = Graph::parse(text).unwrap();
    let options = Options { builds: mr_core::Builds::Wait, ..Default::default() };
    let program = mr_testing::compiled(&g, &lib, options)?.unwrap_or_else(|e| panic!("{e:?}"));
    let mut fed = mr_parts::Fed::with(program, world).unwrap();
    mr_parts::set_size(&mut fed, SCREEN).unwrap();
    fed.frame().unwrap();
    fed.frame().unwrap();
    Some(mr_testing::frame_stored(&mut fed, SCREEN).unwrap().remove(0).1.to_vec())
}

/// The words of the third frame of `text`, its generators fed from outside (as the bench does).
fn third_fed(text: &str) -> Vec<u32> {
    let g = Graph::parse(text).unwrap();
    let p = mr_testing::compile_feeding(&g, &mr_parts::library(), Default::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let mut fed = mr_testing::fed(p);
    mr_parts::set_size(&mut fed, SCREEN).unwrap();
    fed.frame().unwrap();
    fed.frame().unwrap();
    mr_testing::frame_stored(&mut fed, SCREEN).unwrap().remove(0).1.to_vec()
}

#[test]
fn soft_shadows_made_without_the_extent_are_shadow_rays_bit_for_bit() {
    let _keep = mr_core::Keep::new();
    let soft = graph_text("spine-soft-shadows.graph");
    assert!(soft.lines().any(|l| l == format!("{VIEW} extent=1")), "the soft graph asks the extent");
    let without = soft.replace(&format!("{VIEW} extent=1"), VIEW);
    let hard = graph_text("spine-shadow-rays.graph");
    for (world, _) in mr_parts::worlds().iter() {
        for (s, h) in [(without.clone(), hard.clone()), (on_gpu(&without), on_gpu(&hard))] {
            let Some(a) = third(&s, world) else { continue };
            assert_eq!(Some(a), third(&h, world), "{world}: soft shadows without the extent");
        }
    }
    // Asked, the extent shows: a sun 0.3 radians across shades otherwise than its centre.
    let sized = |t: &str| t.replace("edge world -> shade.lights", "node sun = day_sunlight hour=10 latitude=45 sun_size=0.3\nedge sun.lights -> shade.lights");
    let (asked, centre) = (third_fed(&sized(&soft)), third_fed(&sized(&hard)));
    let differs = asked.iter().zip(&centre).filter(|(a, b)| a != b).count();
    eprintln!("{differs} words of the extent asked differ from shadow rays");
    assert!(differs > 0, "the extent asked changes nothing under a sun 0.3 radians across");
}

#[test]
fn a_view_asking_the_extent_is_refused_for_a_graph_holding_a_hard_reader() {
    let lib = mr_parts::library();
    let spine = graph_text("spine-shadow-rays.graph");
    let graphs = [
        ("shadow rays", spine.clone()),
        ("ambient occlusion", spine.replace("node shade = shadow_rays", "node shade = ambient_occlusion")),
        ("corner ambient occlusion", spine.replace("node shade = shadow_rays", "node shade = corner_ao")),
        ("the reference of shadow rays", graph_text("reference-shadow-rays.graph")),
        ("a sunlit medium", graph_text("spine-sunlit-medium.graph")),
        ("the reference of a sunlit medium", graph_text("reference-sunlit-medium.graph")),
    ];
    for (holding, text) in graphs {
        let view = text.lines().find(|l| l.starts_with(VIEW)).unwrap_or_else(|| panic!("{holding}: a view"));
        let asked = text.replace(view, &format!("{view} extent=1"));
        let g = Graph::parse(&asked).unwrap();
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

