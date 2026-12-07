//! Every shipped world feeds pictures (by the library's list of worlds): each material in use
//! has a picture on each side, or the world says it leaves some none. (That graphs reading
//! pictures show every such world as their reference does: own_references.rs.)

/// The type of `name` in the library.
fn ty(name: &str) -> std::any::TypeId {
    mr_core::input::stored_type(&mr_parts::library(), name).unwrap_or_else(|e| panic!("{name}: {e:?}")).ty
}

/// The first value `world`'s feed of type `t` gives at its default settings.
fn fed(world: &mr_parts::World, t: std::any::TypeId) -> Option<Vec<u32>> {
    let defaults: Vec<f64> = world.settings.iter().map(|s| s.1).collect();
    world.feeds.iter().find(|f| f.0 == t).map(|f| f.1(&defaults)())
}

/// The cells set by a world's first changes (cell, material), 0 left out.
fn cells(world: &mr_parts::World) -> Vec<([i32; 3], u32)> {
    let words = fed(world, ty("Arc<Vec<Change>>")).expect("changes fed");
    words.chunks(4).map(|w| ([w[0] as i32, w[1] as i32, w[2] as i32], w[3])).filter(|c| c.1 != 0).collect()
}

#[test]
fn every_world_gives_each_material_in_use_a_picture_on_each_side() {
    for (name, world) in mr_parts::worlds() {
        let words = fed(&world, ty("Arc<Pictures>")).unwrap_or_else(|| panic!("{name}: no pictures fed"));
        // The stored form: the number of materials, six sides' words per material (0: none),
        // the number of pictures.
        let m = words[0] as usize;
        let count = words[1 + 6 * m];
        let mut used: Vec<u32> = cells(&world).into_iter().map(|c| c.1).collect();
        used.sort_unstable();
        used.dedup();
        assert!(!used.is_empty(), "{name}: no material in use");
        for k in used {
            let k = k as usize;
            assert!(k <= m, "{name}: material {k} in use, pictures for {m}");
            let sides = &words[1 + 6 * (k - 1)..1 + 6 * k];
            assert!(sides.iter().all(|&p| p <= count), "{name}: material {k}: {sides:?} of {count}");
            if sides.contains(&0) {
                assert!(world.doc.contains("none"), "{name}: material {k} has a side of none ({sides:?}) and its doc says nothing of it");
            }
        }
    }
}
