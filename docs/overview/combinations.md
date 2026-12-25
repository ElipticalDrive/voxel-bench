# Combinations

Any node can be given another component of its type, from the command line and without a build:
`NODE=COMPONENT`. In all the pictures here the program stays as it is and a word or two of the
command changes. No technique knows of the others.

They begin from `spine-sunlit`, which casts rays from each point towards the lights:

```sh
target/release/multirenderer run spine-sunlit --world=forest \
    view.x=-15 view.y=27 view.z=-15 view.tx=15 view.ty=5 view.tz=15 480x300 image=file:sunlit.ppm
```

| `shade=soft_shadows`, as the program has it | `shade=ambient_occlusion view.occlusion=1` |
|---|---|
| ![The forest with lit and shaded sides](pictures/soft-shadows.webp) | ![The forest with its corners and crevices darkened](pictures/ambient-occlusion.webp) |
| **`shade=bounce_rays view.bounces=1`** | **`cam=orthographic_camera`** |
| ![The forest brightened by light bounced between its surfaces](pictures/bounced-light.webp) | ![The forest without perspective, filling the picture](pictures/orthographic-camera.webp) |

`view.occlusion=1` and `view.bounces=1` ask for a [feature](features.md) the new shading can give.
Today each of these shadings finds its shadows or its bounced light by itself, so a renderer
picks one of them.

Other changes leave no trace in the picture, and that is their point. `walk=esvo_walk` and
`walk=distance_step` follow the rays by other algorithms and give the same picture, pixel for
pixel. So does moving the walk and the rays to the GPU, which is a setting as well:

```sh
target/release/multirenderer run spine-sunlit --world=forest \
    walk.place=gpu prim.place=gpu 480x300 image=file:gpu.ppm
```

What differs between them is speed, and `time` in place of `run` measures it.

Several places may change at once. This is `toned`, from [writing a renderer](writing-a-renderer.md),
with another store, walk, shading and tone curve, the last on the GPU:

```sh
target/release/multirenderer run toned --world=forest \
    view.x=-15 view.y=27 view.z=-15 view.tx=15 view.ty=5 view.tz=15 \
    store=octree_dag walk=octree_stack_walk shade=ambient_occlusion view.occlusion=1 \
    tone=aces_tone tone.place=gpu 480x300 image=file:changed.ppm
```

![The forest with bright colours and dark crevices](pictures/four-techniques-changed.webp)

## Counting them

A choice for a node is a component and the device it runs on. In December 2026 the six nodes of
`toned` had this many that ran, each tried alone in its place:

| `cam` | `store` | `walk` | `prim` | `shade` | `tone` | together |
|---|---|---|---|---|---|---|
| 9 | 29 | 26 | 7 | 6 (CPU only) | 81 | 158 |

Their product is about 23 million renderers from one program. Not every one of them is valid: of
200 drawn at random, 192 passed the compiler's check, and the other 8 were
[refused](refusals.md) because a part asked to run on the GPU had no code for it. Of the valid
ones 20 were run, and all gave a picture. The 158 are what had to be written; the millions are
not work for anyone.

This lasts only while a new technique costs its own directory and nothing elsewhere. The
project counts that: over 56 components added in December 2026, a component took 145 lines
in its own directory and 0.6 outside it, on average
([`records/cost.tsv`](../../records/cost.tsv)).

`target/release/multirenderer parts` lists the components, the types of node and the types of value.

Next: [writing a technique](writing-a-technique.md), and [how it is checked](checking.md).
