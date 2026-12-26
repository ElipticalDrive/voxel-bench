# The repository

What stands where and how it is checked. What the project is: the [overview](overview/README.md);
installing and trying it: the [root README](../README.md).

**State:** the foundation is being rebuilt from an empty skeleton to
[docs/architecture/](architecture/README.md). The previous tree (its renderers,
GUI, tools and documents) is kept under the git tag `old-tree`.

## Layout

- `crates/mr-core`: what every part shares; it names no component and no edge type.
- `crates/mr-parts`: the library. One directory per component (`components/<name>/`) and per
  edge type (`edges/<name>/`), found by its `build.rs`; adding one is adding its directory. The
  shipped renderers are Rust programs, one file each (`programs/<name>.rs`), known by that name.
- `graphs/`: graphs kept as source, the same Rust programs, one file each, built into nothing: they
  stand beside the crates because no crate is made of them ([Graphs kept as
  source](overview/graphs.md)).
- `crates/mr-editor`: the editor (`multirenderer` alone, or `multirenderer edit [RENDERER...]`):
  its [tour](overview/editor-tour.md) and its [reference](editor/README.md).
- `crates/mr-yardsticks`: one pipeline written by hand, the yardstick for speed.
- `src/`: the command line: `multirenderer parts` lists the library; `run`, `show`,
  `time` and `fly` take a shipped renderer's name (`spine`; `fly` opens a window to fly in, its speeds and limits
  options: `--speed`, `--fast`, `--look`, `--mouse`, `--pitch-limit`; its window
  is HDR where the system offers it, `--headroom=BITS` saying how far above white the display goes
  where the system does not, a display the system says is in SDR staying so; the compile options are
  given as `--option=NAME=VALUE`, e.g. `--option=fuse=off`, listed with `multirenderer --help`); `pattern` shows a
  test pattern to judge a display by eye; `builds` lists the builds kept on disk,
  `builds clear` removes them (`MR_BUILDS_LIMIT` sets their size limit, 4 GB by default); beside
  them it lists the data nodes keep on disk, removed by `builds clear data` alone
  (`MR_DATA_LIMIT`, 4 GB by default; `MR_DATA_DIR` names a directory for it in place of the
  user's cache directory). `MR_GPU` says which GPUs a run has: a list separated by commas, an entry per
  device slot (`gpu`, `gpu2`, ..), each part of a GPU's name, or empty for the best not taken yet
  (`MR_GPU=nvidia,intel`; `MR_GPU=,` for the two best; not set: `gpu` alone, the best).

## Checking

`python3 scripts/check.py` lints the architecture's symbolic form
([docs/target-architecture.spec](target-architecture.spec); `scripts/spec.py ID` prints a
rule), builds, runs clippy and the tests, warnings counting as failures
(one Windows target is
cross-checked with clippy; `all` checks both and makes the release build; full logs in
`target/logs/`). Among the tests are the
binding tests: code outside a part's directory never names it, and a copy of the tree with
only new part directories added builds and lists them.
