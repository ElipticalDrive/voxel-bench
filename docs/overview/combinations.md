# Combinations

Any node can be given another component of its type, from the command line and without a build:
`NODE=COMPONENT`. In all the pictures here the program stays as it is and a word or two of the
command changes. No technique knows of the others.

They begin from `spine-sunlit`. Its node `share` casts rays from each point towards the lights and
says how much of each is seen there; its node `shade` lights the point by that:

```sh
target/release/multirenderer run spine-sunlit --world=forest \
    view.x=-15 view.y=27 view.z=-15 view.tx=15 view.ty=5 view.tz=15 480x300 image=file:sunlit.ppm
```

| `spine-sunlit` as it is | `cam=orthographic_camera` |
|---|---|
| ![The forest with lit and shaded sides](pictures/soft-shadows.webp) | ![The forest without perspective, filling the picture](pictures/orthographic-camera.webp) |

Other changes leave no trace in the picture, and that is their point. `walk=esvo_walk` and
`walk=distance_step` follow the rays by other algorithms and give the same picture, pixel for
pixel. So does moving the walk and the rays to the GPU, which is a setting as well:

```sh
target/release/multirenderer run spine-sunlit --world=forest \
    walk.place=gpu prim.place=gpu 480x300 image=file:gpu.ppm
```

What differs between them is speed, and `time` in place of `run` measures it.

Several places may change at once. This is `toned`, from [writing a renderer](writing-a-renderer.md),
with another camera, store, walk and tone curve, the last on the GPU:

```sh
target/release/multirenderer run toned --world=forest \
    view.x=-15 view.y=27 view.z=-15 view.tx=15 view.ty=5 view.tz=15 \
    cam=orthographic_camera store=octree_dag walk=octree_stack_walk \
    tone=aces_tone tone.place=gpu 480x300 image=file:changed.ppm
```

![The forest without perspective, in strong colours](pictures/four-techniques-changed.webp)

## Light found in other ways

What `shade` adds up is found by nodes of their own, so each part is exchanged alone. `share` says
how much of each light a point sees, by rays, or by shadow maps with `share=shadow_map`. Two more
are asked only when the view requests their [feature](features.md): `openness` says how much of the
sky the surfaces near a point leave open, and `arriving` what light other surfaces send there.

| `view.occlusion=1` | `view.bounces=1` |
|---|---|
| ![The forest with its corners and crevices darkened](pictures/ambient-occlusion.webp) | ![The forest brightened by light bounced between its surfaces](pictures/bounced-light.webp) |

`openness=corner_ao view.occlusion=1` finds the first from the corners of the cells instead. The
light arriving is itself lit by the shares of `share`, so `share=shadow_map view.bounces=1` bounces
light under shadow maps, though neither technique was written with the other in mind. With both
features asked, only the bounces are done, as occlusion is an approximation of them. With
`view.transparency=1` both go on through what lets light through, as the shares do: the bed of a
lake is open to the sky as far as the water lets its light through.

## Counting them

A choice for a node is a component and the device it runs on. In December 2026 the nine nodes of
`toned` had this many that ran, each tried alone in its place, those finding light and `shade` on
the CPU only:

| `cam` | `store` | `walk` | `prim` | `share` | `openness` | `arriving` | `shade` | `tone` | together |
|---|---|---|---|---|---|---|---|---|---|
| 9 | 29 | 26 | 7 | 3 | 3 | 2 | 2 | 81 | 162 |

Their product is about 139 million renderers from one program. Not every one of them is valid: of
200 drawn at random while `toned` still had seven nodes (`openness` and `arriving` came after), 189
passed the compiler's check, and the other 11 were [refused](refusals.md) because a part asked to
run on the GPU had no code for it. Of the valid ones 20 were run, and all gave a picture. The 162
are what had to be written; the millions are not work for anyone.

This lasts only while a new technique costs its own directory and nothing elsewhere. The
project counts that: over 56 components added in December 2026, a component took 145 lines
in its own directory and 0.6 outside it, on average
([`records/cost.tsv`](../../records/cost.tsv)).

`target/release/multirenderer parts` lists the components, the types of node and the types of value.

Next: [writing a technique](writing-a-technique.md), and [how it is checked](checking.md).
