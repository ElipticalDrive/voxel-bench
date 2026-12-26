# Features, and an unchanged frame

Lighting, textures, transparency, fog and the like are *features*. A renderer supports those its
nodes can carry through to the output, and the view asks for the ones wanted. Where the view says
nothing of a feature, it is asked for if the world shown uses it. Nothing is switched on inside a
technique.

## Asked for or not

The world `textured` has pictures on its cubes, and the world `glass_shell` a cube of glass around
another. The program is the same on both sides of each row; the feature is asked for on the left,
because the world uses it, and the view says no to it on the right.

| Asked for | Not asked for |
|---|---|
| ![Three cubes with bricks, coloured squares and a checkerboard on their faces](pictures/textures-requested.webp) | ![The same three cubes, each in one plain colour](pictures/textures-not-requested.webp) |
| ![A striped glass cube with a checkered cube visible inside](pictures/transparency-requested.webp) | ![The same cube, white and opaque](pictures/transparency-not-requested.webp) |

```sh
target/release/multirenderer run textured --world=textured \
    view.x=-0.3 view.y=4 view.z=-2 view.tx=3 view.ty=0.4 view.tz=2.7 480x300 image=file:textures.ppm
target/release/multirenderer run spine-transparency --world=glass_shell \
    view.x=-1 view.y=8 view.z=-3 view.tx=4 view.ty=3.5 view.tz=4 480x300 image=file:glass.ppm
```

`view.textures=0` and `view.transparency=0` give the right side. The world's pictures are then not
handed to the renderer at all. Either way the first line says what the world uses, and the next what
of it is left out:

```console
$ target/release/multirenderer run textured --world=textured view.textures=0 image=none
textured: world `textured` uses lighting, textures
textured: left out: textures, which `view` says it does without
[...]
```

A renderer that cannot give what the world uses is refused, never quietly run without it. `spine`
knows no transparency and no textures:

```console
$ target/release/multirenderer run spine --world=glass_shell image=none
spine: world `glass_shell` uses lighting, textures, transparency
[...]
  asked for as the world uses it; to go without: view.textures=0 view.transparency=0
failed: spine
```

What a renderer supports is worked out from its nodes. `target/release/multirenderer show spine
--world=forest` says it for `spine`:

```text
// output node image features: supported footprint, lighting, mesh_textures; left out footprint, mesh_textures; does not apply coloured_shadows; not supported bounces, extent, fractional_coordinates, media, media_between_surfaces, mip_levels, occlusion, textures, transparency
```

`footprint` and `mesh_textures` are supported and were not asked for, so they are named as left out.
Asking for one that is not supported is [refused](refusals.md).

## A frame in which nothing changed

A function runs again only when something it reads has changed. `time` says what the last frame ran:

```console
$ target/release/multirenderer time spine 64x40 5 --world=forest
[...]
  0 device waits per frame; the last frame ran: 
```

Nothing: the camera stood still, and so did the world. When 24 cells of the world change in every
frame, only what depends on them runs; the camera does not:

```console
$ target/release/multirenderer time spine 64x40 5 --world=forest world.edits=24
[...]
  0 device waits per frame; the last frame ran: world.geometry.give store.update shade.colour
```

`shade.colour` stands for the walk, the rays and the shading, which were compiled into one function.
This skipping is a feature too, asked for by the view unless it is told otherwise.

The rules are in [features](../architecture/features.md) and [speed](../architecture/speed.md).
Next: [pace, splitting and history](pace-splitting-history.md).
