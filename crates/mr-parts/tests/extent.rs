//! A light's size (the feature `extent`): the shares of lights by rays across them, made without
//! it, are those one ray each finds bit for bit, on the CPU and on the GPU, on the tests' world: a
//! comparison of two structures, which the world feeds alike (run on every world before, the
//! others showed nothing more); a view asking it is refused for a structure whose lit output a
//! reader of lights without it gives, naming the output and the edges.
use mr_core::{BuiltStructure, Library, Options};
use mr_core::structure::NodeSpec;
use mr_testing::{edge_mut, end, structure, on_gpu};

const SCREEN: [u32; 2] = [64, 40];

/// `g` with every node on the device (a unit `gpu` added).
fn all_on_gpu(g: &BuiltStructure) -> BuiltStructure {
    let mut g = g.clone();
    on_gpu(&mut g, |_| true);
    g
}

/// Whether the view of `g` asks the extent.
fn asks_extent(g: &BuiltStructure) -> bool {
    g.inputs.iter().any(|i| i.name == "view" && i.fields.iter().any(|f| f.0 == "extent"))
}

/// `g` with its view asking the extent, or not.
fn asking(g: &BuiltStructure, extent: bool) -> BuiltStructure {
    let mut g = g.clone();
    let view = g.inputs.iter_mut().find(|i| i.name == "view").expect("a view");
    view.fields.retain(|f| f.0 != "extent");
    if extent {
        view.fields.push(("extent".into(), 1.0));
    }
    g
}

/// `g` with its lights those of a sun 0.3 radians across.
fn sized_sun(g: &BuiltStructure) -> BuiltStructure {
    let mut g = g.clone();
    let knobs = vec![("hour".into(), 10.0), ("latitude".into(), 45.0), ("sun_size".into(), 0.3)];
    let (component, id) = ("day_sunlight".into(), "sun".into());
    g.nodes.push(NodeSpec { id, component, knobs, unit: None, api: None, on: vec![], by: None, places: Default::default() });
    for reader in ["share", "shade"] {
        edge_mut(&mut g, "world", &format!("{reader}.lights")).from = end("sun.lights");
    }
    g
}

/// The library with `one_ray` beside its components: the shares of lights by one ray towards each
/// light's centre, which the type of shares has as a generator, as a node of a structure.
fn with_one_ray() -> Library {
    let mut lib = mr_parts::library();
    let made = lib.component("hard_shares").expect("in the library");
    let node = move || mr_core::Component { meta: &[], ..made.clone() };
    lib.components_mut().push(("one_ray", mr_core::component_maker(node)));
    lib
}

/// The words of the third frame of `g` fed `world`; `None` where its device is not here.
fn third(g: &BuiltStructure, world: &str) -> Option<Vec<u32>> {
    let lib = with_one_ray();
    let options = Options { builds: mr_core::Builds::Wait, ..Default::default() };
    let program = mr_testing::compiled(g, &lib, options)?.unwrap_or_else(|e| panic!("{e:?}"));
    let mut fed = mr_parts::Fed::with(program, world).unwrap();
    mr_parts::set_size(&mut fed, SCREEN).unwrap();
    fed.frame().unwrap();
    fed.frame().unwrap();
    Some(mr_testing::frame_stored(&mut fed, SCREEN).unwrap().remove(0).1.to_vec())
}

/// The words of the third frame of `g`, its generators fed from outside (as the bench does).
fn third_fed(g: &BuiltStructure) -> Vec<u32> {
    let p = mr_testing::compile_feeding(g, &with_one_ray(), Default::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let mut fed = mr_testing::fed(p);
    mr_parts::set_size(&mut fed, SCREEN).unwrap();
    fed.frame().unwrap();
    fed.frame().unwrap();
    mr_testing::frame_stored(&mut fed, SCREEN).unwrap().remove(0).1.to_vec()
}

#[test]
fn rays_across_lights_made_without_the_extent_shade_as_one_ray_each_bit_for_bit() {
    let _keep = mr_core::Keep::new();
    let soft = structure("spine-sunlit view.extent=1");
    assert!(asks_extent(&soft), "the soft structure asks the extent");
    let without = asking(&soft, false);
    // One ray towards each light's centre, by another component.
    let mut hard = without.clone();
    mr_testing::node_mut(&mut hard, "share").component = "one_ray".into();
    let world = mr_testing::tests_world();
    for (s, h) in [(without.clone(), hard.clone()), (all_on_gpu(&without), all_on_gpu(&hard))] {
        let Some(a) = third(&s, world) else { continue };
        assert_eq!(Some(a), third(&h, world), "{world}: rays across lights without the extent");
    }
    // Asked, the extent shows: a sun 0.3 radians across shades otherwise than its centre.
    let (asked, centre) = (third_fed(&sized_sun(&soft)), third_fed(&sized_sun(&hard)));
    let differs = asked.iter().zip(&centre).filter(|(a, b)| a != b).count();
    eprintln!("{differs} words of the extent asked differ from shadow rays");
    assert!(differs > 0, "the extent asked changes nothing under a sun 0.3 radians across");
}

#[test]
fn a_view_asking_the_extent_is_refused_for_a_structure_holding_a_hard_reader() {
    let lib = mr_parts::library();
    let spine = structure("spine-sunlit");
    // `spine` with its shading made by `component`, which casts its shadow rays itself.
    let shaded_by = |component: &str| {
        let mut g = spine.clone();
        mr_testing::node_mut(&mut g, "shade").component = component.into();
        g.nodes.retain(|n| n.id != "share");
        g.edges.retain(|e| e.to.node != "share");
        let shares = edge_mut(&mut g, "share.share", "shade.share");
        (shares.from, shares.to) = (end("walk.query"), end("shade.query"));
        g
    };
    let structures = [
        ("ambient occlusion", shaded_by("ambient_occlusion")),
        ("corner ambient occlusion", shaded_by("corner_ao")),
        ("a sunlit medium", structure("spine-sunlit-medium")),
    ];
    for (holding, g) in structures {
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

