# Refusals

A program that cannot work is refused before it draws anything. The message names the place and
the reason, and nothing is quietly put in the place of what was asked for. The messages below are
what the program prints.

**A value handed to the wrong input.** A copy of `spine` gives `prim` the camera where the ray query
belongs. Both faults are listed, not only the first:

```text
cam.camera -> prim.query: mismatched types: cam.camera carries cameras, prim.query takes ray queries
prim: needs input `query`, which is not connected
```

**A technique put where it has no code.** `cell_map` runs on the CPU only.

```console
$ target/release/multirenderer run spine --world=forest store=cell_map store.place=gpu image=none
spine: world `forest` uses lighting
spine: making the program failed: spine is invalid:
  store.update: runs on `gpu` and has no `wgsl` code
  store.volume: invalid in scalar: this node's functions are asked to run in `scalar` on `cpu`, called natively by the node using them, but its state lives in `wgsl` on `gpu`, kept in a layout only its component knows, and the component has no code to rebuild that state here; so this connection is invalid
failed: spine
```

**A [feature](features.md) the renderer cannot give.** `spine` hands its shading no textures.

```console
$ target/release/multirenderer run spine --world=forest view.textures=1 image=none
spine: world `forest` uses lighting
spine: making the program failed: spine is invalid:
  image, view: its view `view` requests `textures`, which this output does not support: support is lost at `prim.hits -> shade.hits`, `view.value -> shade.view`, a reader neither supporting it nor carrying it on (its reader, of the output's type, asks for it: the type carries a kind of information the feature concerns)
failed: spine
```

**A component of another type.** `primary` makes hits; the node `walk` answers rays.

```console
$ target/release/multirenderer time spine 64x40 5 --world=forest walk=primary
spine: `walk=primary`: `primary` is of node type `query_hits`, the node of node type `volume_query`: a component of another type is another structure (those of its type: branchless_dda, brute_walk, dda, [...])
```

**A knob that is not there.**

```console
$ target/release/multirenderer run spine --world=forest walk.sied=1 image=none
spine: `walk.sied=1`: `dda` has no knob `sied` (its knobs: side)
failed: spine
```

**A choice left open.** Several worlds could feed `spine`, and none is assumed.

```console
$ target/release/multirenderer run spine image=none
input node `world` may be fed by several worlds (bars, canyons, caves, [...]) and none is chosen: choose one with --world=NAME
```

In the editor the reason stands [at the node it concerns](editor-tour.md#7-make-a-mistake), and the
last program that worked goes on running.

What counts as valid is said in
[validity and failure](../architecture/validity-and-failure.md). Next: [features](features.md).
