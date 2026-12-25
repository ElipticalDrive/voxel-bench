# A tour of the editor

The tour uses `toned`, the program made in [writing a renderer](writing-a-renderer.md). Save it
anywhere as `toned.rs`, and add this as the first line inside `build`, so that there is a place on
the GPU to put nodes on:

```rust
        let card = s.unit(&["gpu"]).named("card");
```

Build and start, from the checkout:

```sh
cargo build --release
target/release/multirenderer edit path/to/toned.rs
```

The first start builds the program's own host and takes a while. Each step names what to do and
what to see. The [editor's reference](../editor/README.md) describes every pane and gesture.

## 1. Open the renderer

Press Ctrl+W and pick `forest`. A double click on the canvas's background fits the graph.

![The source on the left, its graph in the middle, the forest on the right](pictures/editor-opened.webp)

There is a box for each node the program names. `📄 text` above the canvas shows the source and
`✏ graph` the canvas again: [two views of one program](../editor/editing.md).

## 2. Fly

Click the picture. W A S D, Space and Shift move, dragging looks around, Esc gives the keyboard
back. When you stop, the boxes are marked `unchanged`: [nothing runs](features.md) until something
changes.

## 3. Swap the walk

On the node `walk`, click the component's name, `dda`, pick `esvo_walk`, and save with Ctrl+S. One
word of the source changes. The old program runs on until the new one is built, and the picture
stays the same.

## 4. Swap the tone curve and the shading

On `tone`, change `tone_curve` to `aces_tone`. The shading that darkens corners is of another type
of node than `lit_shade` and casts its shadow rays itself, so it goes in as text: under `📄 text`,
make [this edit](combinations.md#where-the-programs-text-changes), `AmbientOcclusion` joining the
names in the `use` line. Then save. The box `share` is gone and the colours change. `occlusion` is
now among the features `left out`.

## 5. Move nodes to the GPU

Right-click `walk`, choose its unit, and pick `card`. Do the same for `prim` and `tone`, then
save. The three boxes carry a `card` chip.

Leave `shade` on the CPU: a shading that casts rays, put on the GPU, can hang it with some walks and
stores.

## 6. Ask for a feature

Open the rows of the output node `image` with `⏵` and tick `occlusion`. Corners and crevices darken.
The rows offer what the wired nodes [support](features.md).

![The output's features in the Inspector, occlusion ticked, and the forest with dark crevices](pictures/editor-feature.webp)

## 7. Make a mistake

Drag the end of the wire at `prim`'s input `camera` away, drop it on the background, and save.
`prim` turns red, with the reason under its name, and the last program that worked keeps running.
Ctrl+Z and Ctrl+S put it right.

![The node prim in red, saying that it needs its input camera](pictures/editor-mistake.webp)

## 8. Turn a knob

In the Knobs pane, drag `occlusion_rays` of `shade` down to 1. The soft darkening becomes hard black
patches, at once and without a build, and the value is written into the source. Drag it back to 4.
See [knobs](../editor/knobs.md).

## 9. Look inside an edge

Right-click the wire from `prim` to `shade` and choose `show in the view`. In the menu at the new
tile's upper right corner, pick the field `t`: the distance each ray travelled, as colours. Any
value that can be stored can be [looked at](../editor/the-view.md) so.

![A second tile below the picture, showing distances as colours from blue to red](pictures/editor-inside-an-edge.webp)

## 10. See what a frame costs

Press Ctrl+K, type `show cost`, and fly a little. The Cost pane lists each function with its
milliseconds. What runs on the GPU is marked `not measured` here, and what could not be assigned
stands as `unaccounted`.

![The Cost pane listing functions by their time, the costliest node coloured on the canvas](pictures/editor-cost.webp)

## 11. Add an effect after the picture

Press Ctrl+K, type `show chain`, then choose `add an effect` and `edge_outline`. The picture gets
outlines, and a second tile shows it without them. The [chain of effects](../editor/post-effects.md)
is a setting of the editor; the program's source is not touched.

![The picture with outlines, and a tile with the picture without them](pictures/editor-post-effect.webp)

Back to the [overview](README.md).
