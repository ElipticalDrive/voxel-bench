# Writing a technique

A technique is a component: a directory in
[`crates/mr-parts/components/`](../../crates/mr-parts/components/), found by the build.
`edge_outline` darkens the pixels at edges, and it is one file,
[`edge_outline/mod.rs`](../../crates/mr-parts/components/edge_outline/mod.rs). Here are its parts.

**The algorithm**, in Rust: nine pixels in, one colour out.

```rust
/// The outlined colour of pixel `px` of `colours`, a frame `size` large, at `strength`.
#[inline]
fn outline(colours: &[Rgb], px: [u32; 2], size: [u32; 2], strength: f32) -> Rgb {
    let window = field::window::gather(colours, px, size);
    let c = window[4];
    let l = window.map(field::luma);
    let gx = ((l[2] - l[0]) + 2.0 * (l[5] - l[3])) + (l[8] - l[6]);
    let gy = ((l[6] - l[0]) + 2.0 * (l[7] - l[1])) + (l[8] - l[2]);
    let keep = 1.0 - strength * (gx.abs() + gy.abs()).min(1.0);
    Rgb(c.map(|v| v * keep))
}
```

**The same for the GPU**, in WGSL. `$self` and `$knob` are filled in per node, so two outlines in
one shader do not collide. Today each algorithm is written once per language, and the
[check](checking.md) is what holds the two texts together.

```wgsl
fn $self.outlined(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let c = $self.at(px, 0, 0, screen);
    let strength = f32($knob.strength);
    var l: array<f32, 9>;
    for (var i = 0; i < 9; i++) {
        l[i] = $self.luma(px, i % 3 - 1, i / 3 - 1, screen);
    }
    let gx = ((l[2] - l[0]) + 2.0 * (l[5] - l[3])) + (l[8] - l[6]);
    let gy = ((l[6] - l[0]) + 2.0 * (l[7] - l[1])) + (l[8] - l[2]);
    let r = c * (1.0 - strength * min(abs(gx) + abs(gy), 1.0));
    return Rgb(r.x, r.y, r.z);
}
```

**What it states of itself:**

```rust
pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::OUTLINE.to_vec(),
        functions: vec![field::window::function("outlined", &camera_data::PIXELS, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{outlined}"))],
        meta: &[("is", "technique"), ("effect", "outlining")],
        // Rounding: the measure of a strong edge is a sum in another order than the reference's,
        // its rounding scaled by the pixel: 40 steps seen on the CPU and llvmpipe, 44 on NVIDIA.
        loss: mr_core::Loss::Rounding(&[("cpu", 40), ("gpu", 44)]),
        ..Component::new(
            "Dark outlines: each pixel darkened by strength times its Sobel measure |gx| + |gy| of the lumas, at most 1.",
            mr_core::node_maker(|k| Box::new(Node { strength: k.get("strength").clamp(0.0, 1.0) as f32 })),
        )
    }
}
```

| Line | What it says | What comes of it |
|---|---|---|
| `Is` | its type of node, `Tone` | it fits wherever a node of that type stands |
| `inputs`, `outputs` | the name of each port and the type of its value | a wrong connection is refused by name |
| `knobs` | a name, a default, a range and a sentence each | a setting on the command line, a slider in the editor |
| `functions` | it runs once per pixel of the view and reads the colours anywhere | order, fusion, splitting, and skipping it when nothing changed |
| `code` | the WGSL text, and the name of the Rust function | it runs on both devices |
| `meta` | it is a technique, and its effect is outlining | it is checked against the reference of that effect |
| `loss` | how far its rounding may be from the reference's | a larger difference is reported |

There is no loop over the pixels here, no buffer, no transfer to the GPU and no test against the
reference. Those come with the library.

`toned` from [writing a renderer](writing-a-renderer.md), run with `tone=edge_outline`:

![The forest with a black line along every edge](pictures/edge-outline.webp)

## Its type of node

A type of node says what goes in and what comes out, as the signature of a function does. `Tone` is
declared in [`nodes/tone/mod.rs`](../../crates/mr-parts/nodes/tone/mod.rs):

```rust
mr_core::node_type! {
    Tone: "Maps a view's colours to shown ones.";
    takes { colour: field::Value<Rgb>, view: camera_data::View }
    gives { colour: field::Value<Rgb> }
    form: &[MetaField::IS_COMPARED, EFFECT],
}
```

An input or output only some techniques of the type have is named there too, as such: `may_take`
says that a technique may have an input, `may_give` that it may give an output. So another
technique can take its place, and what it lacks waits unread. `lists` names those of the inputs that
take several values: each value handed to one is a member of its own, and the technique's code goes
over the members, however many there are.

What the values are, a field of colours or a view, is declared the same way, a directory for each in
[`edges/`](../../crates/mr-parts/edges/README.md).

## Beginning one

```sh
python3 scripts/new_component.py my_outline --like edge_outline
python3 scripts/check.py component my_outline
```

The first copies a component that is like the new one and marks every place to rewrite. The second
runs every check the new one must meet, the cheapest first. A renderer may also define a component
in its own source, as [this one](../../crates/mr-parts/tests/sources/own.rs) does.

The details are in the [components' README](../../crates/mr-parts/components/README.md), the rules
in [nodes](../architecture/nodes.md) and [devices, APIs and
kernels](../architecture/devices-apis-and-kernels.md). Next: [checking](checking.md).
