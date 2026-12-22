//! The renderer of `graphs/mesh.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/mesh.graph DIR`.
use mr_core::structure::Structure;

/// Builds it in `s`.
pub fn program(s: &Structure) {
    let view = s.input("camera data")
        .named("view")
        .field("w", 320)
        .field("h", 200)
        .field("lighting", 1);
    let mesh = s.input("triangles")
        .named("mesh")
        .field("ax", 6)
        .field("ay", 1)
        .field("az", 6)
        .field("bx", 14)
        .field("by", 9)
        .field("bz", 4)
        .field("cx", 4)
        .field("cy", 7)
        .field("cz", 14)
        .field("material", 6);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_camera").named("cam");
    let tris = s.node("triangle_query").named("tris");
    let prim = s.node("primary").named("prim");
    let shade = s.node("face_shade").named("shade");
    cam.read("view", view);
    tris.read("triangles", mesh);
    prim.read("camera", cam.out("camera"));
    prim.read("query", tris.out("query"));
    shade.read("hits", prim.out("hits"));
    shade.read("materials", world);
    shade.read("lights", world);
    prim.read("view", view);
    shade.read("view", view);
    s.output(shade.out("colour")).named("image");
}
