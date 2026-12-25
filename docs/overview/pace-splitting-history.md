# Pace, splitting and history

Parts of a renderer may run at different speeds, share one node's work between devices, or use what
an earlier frame made. Each is said in the program, on a value read or on a node. The techniques
stay as they are. All three examples here are `spine` with a few lines changed.

## At its own pace

Some work takes longer than a frame, such as loading a world. A value read with `.asynchronous()` is
taken when it is there, and no frame waits for it. The program
[`spine-async`](../../crates/mr-parts/programs/spine-async.rs) reads its world so:

```rust
store.read("changes", world).asynchronous().knob("waiting", f64::INFINITY);
```

The knob says how many finished values may wait. Here it is any number, so that no change of the
world is lost. An input must say that it can take such a value; those that read changes of
the world do.

```sh
target/release/multirenderer fly spine-async --world=forest
```

## One node on two devices

A *unit* is a place to run, and a *work group* is several units sharing a node's work. In this
copy of `spine` one CPU core and the GPU shade the same frame, each its share of the picture. The
hits are cut before the shading and the colours joined after it:

```diff
 let prim = s.node("primary").named("prim");
-let shade = s.node("face_shade").named("shade");
+let core = s.unit(&["cpu"]).cores(1).named("core");
+let card = s.unit(&["gpu"]).named("card");
+let both = s.work_group(&[core, card]).named("both");
+let cut = s.node("split").named("cut");
+let shade = s.node("face_shade").named("shade").within(both);
+let joined = s.node("join").named("joined");
 cam.read("view", view);
@@
 prim.read("query", walk.out("query"));
-shade.read("hits", prim.out("hits"));
+cut.read("whole", prim.out("hits"));
+shade.read("hits", cut.out("pieces"));
 shade.read("materials", world);
@@
 shade.read("view", view);
-s.output(shade.out("colour")).named("image");
+joined.read("pieces", shade.out("colour"));
+s.output(joined.out("whole")).named("image");
```

Its picture is equal to that of `spine` in every pixel.

## The frame before

A value read with `.late()` is the one made in the frame before, so a node may read its own output.
Here the rays go through another point of each pixel in every frame, and `blend` mixes each picture
with the last mix:

```diff
 let walk = s.node("dda").named("walk");
-let prim = s.node("primary").named("prim");
+let prim = s.node("jittered_rays").named("prim");
 let shade = s.node("face_shade").named("shade");
@@
 shade.read("view", view);
-s.output(shade.out("colour")).named("image");
+let blend = s.node("temporal_accumulate").named("blend");
+blend.read("colour", shade.out("colour"));
+blend.read("last", blend.out("colour")).late();
+blend.read("view", view);
+s.output(blend.out("colour")).named("image");
```

Over a few frames the steps along the edges smooth out. A piece of the picture, enlarged:

| `spine` | With history, after 16 frames |
|---|---|
| ![Leaves with hard steps along their edges](pictures/edges-one-frame.webp) | ![The same leaves with softened edges](pictures/edges-sixteen-frames.webp) |

To try either, save the changed copy beside `spine.rs` and build, as in
[writing a renderer](writing-a-renderer.md), or open it in the [editor](editor-tour.md).

The rules are in [timing](../architecture/timing.md), [edge types](../architecture/edge-types.md)
and [devices, APIs and kernels](../architecture/devices-apis-and-kernels.md).
