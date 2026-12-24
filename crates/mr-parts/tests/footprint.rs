//! The ray's footprint: a part of hits given by whoever casts the rays, as the camera states it,
//! read by a texture's read by levels only with the feature footprint. Through the reference
//! shading of a world whose pictures differ by side, seen far away and aslant, the rays cast on
//! the CPU and on the GPU: without the feature no edge holds the footprint and no built source
//! names it, and with mip levels the image is word for word the one of textures alone (zero
//! width: the texel at a point); with it the hits out of the rays hold it, the image shows the
//! levels, and the GPU's image is the CPU's, through a pinhole and an orthographic camera alike.
//! (Each camera's footprint against the width its rays have: the cameras' own tests,
//! `camera::widths`.)
use mr_core::BuiltStructure;
use mr_parts::Fed;
use mr_testing::recorded;
use mr_testing::{built, placed};

const SIDE: u32 = 33;

/// The part's name, as the parts of hits state it.
const FOOTPRINT: &str = "footprint";

/// The reference shading with textures through camera `camera`, the view requesting the
/// features `asked` too (the levels fed with mip levels), the rays cast on the GPU when `gpu`.
fn scene(camera: &str, asked: &[&str], gpu: bool) -> BuiltStructure {
    built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let view = s.input("camera data").named("view").field("w", f64::from(SIDE)).field("h", f64::from(SIDE));
        let view = view.field("x", -30).field("y", 12).field("z", -40).field("tx", 2.5).field("ty", 0.5);
        let view = view.field("tz", 0.5).field("lighting", 1).field("textures", 1);
        let view = asked.iter().fold(view, |v, f| v.field(f, 1));
        let cells = s.input("world").named("cells");
        let cam = placed(s.node(camera).named("cam"), unit);
        let store = placed(s.node("dense_grid").named("store"), unit);
        let walk = placed(s.node("dda").named("walk"), unit);
        let prim = placed(s.node("primary").named("prim"), unit);
        let shade = s.node("material_shade").named("shade");
        mr_testing::spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("pictures", cells);
        if asked.contains(&"mip_levels") {
            let lv = s.node("picture_levels").named("lv");
            lv.read("pictures", cells);
            shade.read("levels", lv.out("levels"));
        }
    })
}

/// The image (r, g, b), the parts of each edge holding any and the sources built; `None` where
/// the device does not open here.
fn shown(g: &BuiltStructure) -> Option<recorded::Shown> {
    recorded::image(g, [SIDE, SIDE], |p| {
        let world = mr_testing::pictured_by_side().to_string();
        let chosen: Vec<(String, String)> = p.inputs().iter().map(|i| (i.0.clone(), world.clone())).collect();
        let feeder = mr_parts::feed::Feeder::among(&mr_parts::worlds(), &p.inputs(), &chosen);
        Fed::of(p, feeder.unwrap_or_else(|e| panic!("{e}")))
    })
}

/// The edges of hits holding the footprint (the view's edges state the features requested).
fn holding(edges: &[(String, Vec<&'static str>)]) -> Vec<String> {
    let hits = |e: &str| !e.starts_with("view.");
    edges.iter().filter(|(e, p)| hits(e) && p.contains(&FOOTPRINT)).map(|(e, _)| e.clone()).collect()
}

#[test]
fn without_the_feature_nothing_holds_or_names_it_and_a_texture_is_read_at_a_point() {
    let _keep = mr_core::Keep::new();
    for gpu in [false, true] {
        let Some((plain, ..)) = shown(&scene("pinhole_camera", &[], gpu)) else {
            eprintln!("gpu {gpu}: no device, skipped");
            continue;
        };
        let (pointed, edges, built) = shown(&scene("pinhole_camera", &["mip_levels"], gpu)).expect("opened before");
        assert!(holding(&edges).is_empty(), "gpu {gpu}: {edges:?}");
        let all = built.join("\n");
        // The camera's code holds its function `cone` (as it holds `bounds`), called by no one.
        for trace in [FOOTPRINT, "Footprint", ".fw", ".fs", "cone(screen)"] {
            assert!(!all.contains(trace), "gpu {gpu}: `{trace}` in a built source:\n{all}");
        }
        let bits = |i: &[[f32; 3]]| i.iter().flatten().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&pointed), bits(&plain), "gpu {gpu}: zero width is not the texel at a point");
    }
}

#[test]
fn with_it_the_rays_give_it_and_a_far_picture_shows_its_levels() {
    let _keep = mr_core::Keep::new();
    for camera in ["pinhole_camera", "orthographic_camera"] {
        let (plain, ..) = shown(&scene(camera, &[], false)).expect("the CPU");
        let (want, edges, _) = shown(&scene(camera, &["mip_levels", "footprint"], false)).expect("the CPU");
        assert_eq!(holding(&edges), ["prim.hits -> shade.hits"], "{camera}: {edges:?}");
        assert_ne!(want, plain, "{camera}: the levels change nothing far away");
        let Some((got, edges, built)) = shown(&scene(camera, &["mip_levels", "footprint"], true)) else {
            eprintln!("{camera}: no device, skipped");
            continue;
        };
        assert_eq!(holding(&edges), ["prim.hits -> shade.hits"], "{camera} gpu: {edges:?}");
        assert!(built.join("\n").contains(".fw"), "{camera}: no built source gives the footprint");
        let differ = got.iter().zip(&want).filter(|(a, b)| a != b).count();
        assert!(differ * 100 <= got.len(), "{camera}: {differ} of {} pixels differ on the GPU", got.len());
    }
}
