# Writing a renderer

A renderer is a Rust struct named `Renderer` with one function, `build`, which places nodes in the
structure `s` it is given. The [overview](README.md) shows a whole one, `spine`. Being plain Rust,
it may use loops, conditions and functions like any other program.

## Running one

The programs in [`crates/mr-parts/programs/`](../../crates/mr-parts/programs/) are built into the
binary and known by their file names. After `cargo build --release`:

```sh
target/release/multirenderer run spine --world=forest 480x300 image=file:forest.ppm
target/release/multirenderer fly spine --world=forest
```

The first writes one picture; `image` is the name the program gave its output. The second opens a
window to fly in. Here the camera is placed too, which gives the overview's picture:

```sh
target/release/multirenderer run spine --world=forest \
    view.x=-15 view.y=27 view.z=-15 view.tx=15 view.ty=5 view.tz=15 480x300 image=file:forest.ppm
```

`view` is the name of an input, and `x` to `tz` are fields of it: where the eye is and what it looks
at. The knobs of nodes are set the same way, as `NODE.KNOB=VALUE`. `target/release/multirenderer
--help` lists the rest.

Renderers of many other structures are kept as source, to open, change and build upon: [Graphs kept
as source](graphs.md).

## Making your own

Copy `spine-lit.rs`, which is `spine` with a shading lit by the world's lights and a node casting
rays to find how much of each a point sees, to a new file `toned.rs` in the same directory. Then give the picture a tone curve before it leaves:

```diff
 shade.view(view);
-s.output(shade.colour).named("image");
+let tone = s.add(ToneCurve).named("tone");
+tone.colour(shade.colour);
+tone.view(view);
+s.output(tone.colour).named("image");
```

`ToneCurve` joins the names in the `use` line. There is no list to add the file to: the build finds
it, and `toned` can be run like the others.

```sh
cargo build --release
target/release/multirenderer run toned --world=forest \
    view.x=-15 view.y=27 view.z=-15 view.tx=15 view.ty=5 view.tz=15 480x300 image=file:toned.ppm
```

![The forest with muted colours and a grey sky](pictures/tone-curve.webp)

A file kept anywhere else opens in the editor, which builds it and runs it:
`target/release/multirenderer edit path/to/toned.rs`. The [tour](editor-tour.md) does that.

## What the compiler made of it

```sh
target/release/multirenderer show spine --world=forest
```

prints the program and then, for each value read, how it travels and why. Some of its lines:

```text
// edge store.volume -> walk.volume: compiled into its caller; [...]
// edge cam.camera -> prim.camera: compiled into its caller
// edge prim.hits -> shade.hits: fused; holds orientation
// edge view.value -> shade.view: stored: `shade` reads it other than at its own index; holds lighting
```

The program does not choose these; it can ask for them, by a mark on the value read (`.fuse()`,
`.apart()`). Marks also say [when a value arrives](pace-splitting-history.md).

## Names or Rust values

`s.add(Primary)` places a component as a Rust value: its inputs are methods and its outputs fields,
so the Rust compiler finds a wrong name. `s.node("primary")` places the same one by its name as
text, which a program may choose while it runs; `.read("camera", ..)` and `.out("hits")` then name
its ports. This piece of [a test](../../crates/mr-parts/tests/sources/wrong_typed.rs) is wrong in its last three
lines:

```rust
let view = s.input("camera data").holding::<View>();
let prim = s.add(Primary).view(view);
let shade = s.add(FaceShade).view(view);
prim.camra(view);
shade.sky(view);
shade.hits(prim.hit);
```

| Written | The Rust compiler says |
|---|---|
| `prim.camra(view)` | no method named `camra` found for struct `QueryHits<'s>` in the current scope |
| `shade.sky(view)` | an input taking `Lights` is given `View` |
| `shade.hits(prim.hit)` | no field `hit` on type `QueryHits<'_>` |

Both ways mix freely. What neither shows Rust, such as an input left unconnected, the library
[refuses](refusals.md) when it compiles the structure.

The rules are in the architecture: [the program](../architecture/program.md) and
[the structure](../architecture/structure.md). Next: [combinations](combinations.md).
