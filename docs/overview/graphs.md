# Graphs kept as source

[`graphs/`](../../graphs/) holds renderers of many structures: rays, rasterisers, discovery, meshes,
heightfields, two worlds, two views, history kept over frames. They are Rust programs like the
[shipped ones](writing-a-renderer.md), to be opened, changed and built upon, but nothing is built of
them until one is opened, so they may be many.

## Finding and opening one

```sh
multirenderer graphs list                  # every graph: what it says of itself, and its kind
multirenderer graphs list raster shadows   # those having every word
multirenderer edit graphs/raster-lit.rs    # one opened in the editor, as a copy
```

The words are looked for in a graph's path, its leading comment, and what it is made of: node types,
components, inputs, devices. The editor's 📂 Open lists the same graphs, narrowed by the same words. Neither
list builds anything; opening one builds that one. It is opened as a copy, never written: Save as
makes it a program of your own.

## Adding one

A graph is one file, `graphs/NAME.rs`, whose leading comment says what it is, what it shows and what
of it is lossy. Then

```sh
multirenderer graphs index
```

builds all of them in one build and writes `graphs/index.txt`, which holds what each is made of, as
its structure says. Nothing is entered by hand. The test `graphs` fails where the index is not of the graphs
as they stand, where one no longer builds (naming its file and line) or fails to run, and where one
has the structure of another or of a shipped program: what differs by a component, a place or a
knob alone is a [setting](writing-a-renderer.md) of the other. No picture is given a score.
