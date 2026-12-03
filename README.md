# MultiRenderer

A research project and a toolkit for building and testing ultra-high-performance renderers of
voxel worlds: the range of rendering techniques, and how fast each of them renders. A renderer
is a graph of nodes; any valid path from the inputs to the image is a pipeline.

**State:** the foundation is being rebuilt from an empty skeleton to
[docs/target-architecture.md](docs/target-architecture.md). The previous tree (its renderers,
GUI, tools and documents) is kept under the git tag `old-tree`.

## Layout

- `crates/mr-core`: what every part shares; it names no component and no edge type.
- `crates/mr-parts`: the library. One directory per component (`components/<name>/`) and per
  edge type (`edges/<name>/`), found by its `build.rs`; adding one is adding its directory.
- `crates/mr-editor`: the editor (`multirenderer` alone, or `multirenderer edit [GRAPH...]`):
  graphs built on a canvas or as text, every edit and knob live, several graphs run side by side
  and flown, any value looked into, with the boundary, status, library and log in panes.
  Described in [docs/editor.md](docs/editor.md).
- `crates/mr-yardsticks`: one pipeline written by hand, the yardstick for speed.
- `graphs/`: renderers as graph files.
- `src/`: the command line: `multirenderer parts` lists the library; `run`, `show`, `compare`,
  `time` and `fly` take graph files (`fly` opens a window to fly in, its speeds and limits
  options: `--speed`, `--fast`, `--look`, `--mouse`, `--pitch-limit`; the compile options, each
  turning a default off or on, are `--unfused`, `--wait-builds`, `--swap-checks=N`,
  `--baseline-builds`, `--gates-async`, `--run-unchanged`, `--join-on-host`, `--write-whole`,
  listed with `multirenderer` alone); `builds` lists the
  builds kept on disk, `builds clear` removes them (`MR_BUILDS_LIMIT` sets their size limit,
  4 GB by default).

## Trying it

    cargo build --release
    target/release/multirenderer edit graphs/spine.graph

The graph opens on a canvas with its renderer running; the View shows what it gives. A first
few things to do: click a tile of the View and fly with W A S D and the mouse (Esc gives the
keyboard back); click a knob's value on a node, type a number and press Enter; drag from an
output port to an input port to rewire, or right-click the background to add a node; Ctrl+S
saves, Ctrl+Z undoes. The Keys pane lists every key and gesture.

## Checking

`python3 scripts/check.py` lints the architecture's symbolic form
([docs/target-architecture.spec](docs/target-architecture.spec); `scripts/spec.py ID` prints a
rule), builds, runs clippy and the tests, warnings counting as failures
(`all` adds the Windows cross-checks; full logs in `target/logs/`). Among the tests are the
binding tests: code outside a part's directory never names it, and a copy of the tree with
only new part directories added builds and lists them.

## License

MIT or Apache-2.0, at your option.
