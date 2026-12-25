# Overview

MultiRenderer is a research project and a toolkit for renderers of voxel worlds: worlds made of
small cubes, with meshes among them. It collects rendering techniques, lets them be combined
freely, checks each against a plain version of itself, and measures how fast the results are.
It is written in Rust and runs on the CPU and the GPU, on Linux and Windows.

## A renderer is a short program

This is a whole one, [`spine`](../../crates/mr-parts/programs/spine.rs):

```rust
//! The spine: a camera and a world, one voxel storage, a walk, primary rays, shading.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let walk = s.node("dda").named("walk");
        let prim = s.node("primary").named("prim");
        let shade = s.node("face_shade").named("shade");
        cam.read("view", view);
        store.read("changes", world);
        walk.read("volume", store.out("volume"));
        prim.read("camera", cam.out("camera"));
        prim.read("query", walk.out("query"));
        shade.read("hits", prim.out("hits"));
        shade.read("materials", world);
        shade.read("sky", world);
        prim.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
```

It places parts, hands each the values it reads, and says what comes out. `cam` turns the view
into a camera, `store` keeps the world's cells, `walk` follows a ray through them, `prim` casts a
ray for each pixel and `shade` colours what the rays hit. Each part is a *node*; the technique
it is made of is a *component*, named by a word such as `dda`.

![A small forest of cubes on a square of ground, seen from above a corner](pictures/forest.webp)

The [editor](editor-tour.md) draws the same program as a graph, a box per node and a wire per
value read. The drawing is made from the program, and an edit in it is an edit of the source.

![The editor with spine open: its seven boxes joined by wires, and beside them the forest it renders](pictures/spine-in-the-editor.webp)

The words on the wires say what the compiler made of them. `fused` and `compiled in` mean that two
nodes became one piece of code; `stored` means that the value is written to memory. So a
renderer may be described in small parts without running as small parts.

## What it is for

There are many ways to do each of these jobs, and their effects on each other are hard to
predict. Here each technique is written once, against the type of node it is. It then fits
wherever a node of that type stands, beside every other technique, so the work grows with the
number of techniques and the number of possible renderers grows as their product:
[one six-node program](combinations.md) already stands for millions.

That holds only if each technique can be trusted alone. So each is
[checked by itself](checking.md), against a slow and plain component doing the same job, and
whatever does not fit together is [refused](refusals.md) with a reason before it runs.

A slow technique, or one that gives up some quality, is as welcome as a fast one: the aim is to
learn how they behave.

## Where to go next

To see it run, [install it or build it](../../README.md#install), then follow the
[tour of the editor](editor-tour.md).

- [Writing a renderer](writing-a-renderer.md) and running it
- [Combinations](combinations.md): one program, many pictures
- [Writing a technique](writing-a-technique.md): what its author writes, and what comes with it
- [Checking](checking.md): how a technique is held against its reference
- [Refusals](refusals.md): what is said of a program that cannot work
- [Features](features.md), and what a frame costs when nothing changed
- [Pace, splitting and history](pace-splitting-history.md): parts at their own speed, one node on
  two devices, values of earlier frames
- [A tour of the editor](editor-tour.md)

The rules behind all this are in the [architecture](../architecture/README.md), beginning with its
[vision](../architecture/vision.md); the [editor's reference](../editor/README.md) describes every
pane and gesture.
