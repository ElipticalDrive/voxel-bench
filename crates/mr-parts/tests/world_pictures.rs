//! Every shipped world feeds pictures (by the library's list of worlds): each material in use
//! has a texture (its image or one it names as data) on at least one face, its rectangle inside
//! the world's one map. (A face of none shows the material's flat colour: textures.rs and textured_shading.rs; that graphs reading pictures show such a world as
//! their reference does, on one world: own_references.rs.)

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
    world.member_of(t).map(|f| f(&defaults)())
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
        // The stored form: a table of the faces' images (the number of materials, five words
        // per material and face: the texture's number plus one, 0: none; the rectangle), the
        // map's width, height and texels (three words each), then the number of textures named
        // as data and per one its name's key and a table as the images'.
        let table = |at: usize| (words[at] as usize, at + 1);
        let (m, first) = table(0);
        let map = [words[first + 30 * m], words[first + 30 * m + 1]];
        let mut at = first + 30 * m + 2 + 3 * (map[0] * map[1]) as usize;
        let mut tables = vec![(m, first)];
        for _ in 0..words[at] {
            let (n, start) = table(at + 2);
            tables.push((n, start));
            at = start + 30 * n - 1;
        }
        let mut used: Vec<u32> = cells(&world).into_iter().map(|c| c.1).collect();
        used.sort_unstable();
        used.dedup();
        assert!(!used.is_empty(), "{name}: no material in use");
        let inside = |f: &&[u32]| f[3] > 0 && f[4] > 0 && f[1] + f[3] <= map[0] && f[2] + f[4] <= map[1];
        for k in used {
            let k = k as usize;
            let of = |&(n, start): &(usize, usize)| if k <= n { &words[start + 30 * (k - 1)..start + 30 * k] } else { &[] };
            let faces: Vec<&[u32]> = tables.iter().flat_map(|t| of(t).chunks(5)).filter(|f| f[0] != 0).collect();
            assert!(faces.iter().all(inside), "{name}: material {k}: {faces:?} in {map:?}");
            assert!(!faces.is_empty(), "{name}: material {k} has no texture of any name on any face");
        }
    }
}
