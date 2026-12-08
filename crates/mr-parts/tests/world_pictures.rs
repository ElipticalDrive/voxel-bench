//! Every shipped world feeds pictures (by the library's list of worlds): each material in use
//! has a texture on at least one face, its rectangle inside the world's one map. (A face of
//! none shows the material's flat colour: textures.rs and textured_shading.rs; that graphs reading pictures show every such world as
//! their reference does: own_references.rs.)

/// The type of the world's part `path` (`PART.SUB`, to any depth).
fn ty(path: &str) -> std::any::TypeId {
    let mut port = mr_core::input::stored_type(&mr_parts::library(), "world").unwrap_or_else(|e| panic!("world: {e:?}"));
    for part in path.split('.') {
        let k = port.parts.as_ref().and_then(|p| p.parts.iter().position(|p| p.name == part)).unwrap_or_else(|| panic!("no part {path}"));
        port = port.member(k);
    }
    port.ty
}

/// The first value `world`'s feed of type `t` gives at its default settings.
fn fed(world: &mr_parts::World, t: std::any::TypeId) -> Option<Vec<u32>> {
    let defaults: Vec<f64> = world.settings.iter().map(|s| s.1).collect();
    world.feeds.iter().find(|f| f.0 == t).map(|f| f.1(&defaults)())
}

/// The cells set by a world's first changes (cell, material), 0 left out.
fn cells(world: &mr_parts::World) -> Vec<([i32; 3], u32)> {
    let words = fed(world, ty("geometry")).expect("changes fed");
    words.chunks(4).map(|w| ([w[0] as i32, w[1] as i32, w[2] as i32], w[3])).filter(|c| c.1 != 0).collect()
}

#[test]
fn every_world_gives_each_material_in_use_a_picture_on_a_side() {
    for (name, world) in mr_parts::worlds() {
        let words = fed(&world, ty("materials.pictures")).unwrap_or_else(|| panic!("{name}: no pictures fed"));
        // The stored form: the number of materials, five words per material and face (the
        // texture's number plus one, 0: none; the rectangle), the map's width and height.
        let m = words[0] as usize;
        let map = [words[1 + 30 * m], words[2 + 30 * m]];
        let mut used: Vec<u32> = cells(&world).into_iter().map(|c| c.1).collect();
        used.sort_unstable();
        used.dedup();
        assert!(!used.is_empty(), "{name}: no material in use");
        for k in used {
            let k = k as usize;
            assert!(k <= m, "{name}: material {k} in use, pictures for {m}");
            let faces: Vec<&[u32]> = words[1 + 30 * (k - 1)..1 + 30 * k].chunks(5).collect();
            let inside = |f: &&[u32]| f[3] > 0 && f[4] > 0 && f[1] + f[3] <= map[0] && f[2] + f[4] <= map[1];
            assert!(faces.iter().filter(|f| f[0] != 0).all(inside), "{name}: material {k}: {faces:?} in {map:?}");
            assert!(faces.iter().any(|f| f[0] != 0), "{name}: material {k} has no texture on any face");
        }
    }
}
