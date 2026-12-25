# Pace, splitting and history

Parts of a renderer may run at different speeds, share one node's work between devices, or use what
an earlier frame made. Each is said in the program, on a value read or on a node. The techniques
stay as they are. All three examples here are `spine` with a few lines changed.

## At its own pace

Some work takes longer than a frame, such as loading a world. A value read with `.asynchronous()` is
taken when it is there, and no frame waits for it. The program
[`spine-async`](../../crates/mr-parts/programs/spine-async.rs) reads its world so:

```rust
store.changes(world.asynchronous().knob("waiting", f64::INFINITY));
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
 let prim = s.add(Primary).named("prim");
-let shade = s.add(FaceShade).named("shade");
+let core = s.unit(&["cpu"]).cores(1).named("core");
+let card = s.unit(&["gpu"]).named("card");
+let both = s.work_group(&[core, card]).named("both");
+let cut = s.node("split").named("cut");
+let shade = s.add(FaceShade).named("shade").within(both);
+let joined = s.node("join").named("joined");
 cam.view(view);
@@
 prim.query(walk.query);
-shade.hits(prim.hits);
+cut.read("whole", prim.hits);
+shade.hits(cut.out("pieces"));
 shade.materials(world);
@@
 shade.view(view);
-s.output(shade.colour).named("image");
+joined.read("pieces", shade.colour);
+s.output(joined.out("whole")).named("image");
```

`split` and `join` have no Rust type of their own, so they and their ports are named as text. The
picture is equal to that of `spine` in every pixel.

## The frame before

A value read with `.late()` is the one made in the frame before, so a node may read its own output.
Here the rays go through another point of each pixel in every frame, and `blend` mixes each picture
with the last mix:

```diff
 let walk = s.add(Dda).named("walk");
-let prim = s.add(Primary).named("prim");
+let prim = s.add(JitteredRays).named("prim");
 let shade = s.add(FaceShade).named("shade");
@@
 shade.view(view);
-s.output(shade.colour).named("image");
+let blend = s.add(TemporalAccumulate).named("blend");
+blend.colour(shade.colour);
+blend.last(blend.colour.late());
+blend.view(view);
+s.output(blend.colour).named("image");
```

`JitteredRays` and `TemporalAccumulate` take the place of `Primary` in the `use` line. Over a few
frames the steps along the edges smooth out. A piece of the picture, enlarged:

| `spine` | With history, after 16 frames |
|---|---|
| ![Leaves with hard steps along their edges](pictures/edges-one-frame.webp) | ![The same leaves with softened edges](pictures/edges-sixteen-frames.webp) |

To try either, save the changed copy beside `spine.rs` and build, as in
[writing a renderer](writing-a-renderer.md), or open it in the [editor](editor-tour.md).

The rules are in [timing](../architecture/timing.md), [edge types](../architecture/edge-types.md)
and [devices, APIs and kernels](../architecture/devices-apis-and-kernels.md).
