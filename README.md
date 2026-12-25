# MultiRenderer

A research project and a toolkit for building and testing ultra-high-performance renderers of
voxel worlds: the range of rendering techniques, and how fast each of them renders. A renderer
is a structure of nodes joined by edges, built by a Rust program; any valid path from the inputs
to the image is a pipeline.

**State:** the foundation is being rebuilt from an empty skeleton to
[docs/architecture/](docs/architecture/README.md). The previous tree (its renderers,
GUI, tools and documents) is kept under the git tag `old-tree`.

## Layout

- `crates/mr-core`: what every part shares; it names no component and no edge type.
- `crates/mr-parts`: the library. One directory per component (`components/<name>/`) and per
  edge type (`edges/<name>/`), found by its `build.rs`; adding one is adding its directory. The
  shipped renderers are Rust programs, one file each (`programs/<name>.rs`), known by that name.
- `crates/mr-editor`: the editor (`multirenderer` alone, or `multirenderer edit [RENDERER...]`):
  programs shown as graphs, built on a canvas or typed as Rust source,
  every edit and knob live, several programs run side by side
  and flown, any value looked into, with the boundary, status, library and log in panes.
  Described in [docs/editor/](docs/editor/README.md).
- `crates/mr-yardsticks`: one pipeline written by hand, the yardstick for speed.
- `src/`: the command line: `multirenderer parts` lists the library; `run`, `show`, `compare`,
  `time` and `fly` take a shipped renderer's name (`spine`; `fly` opens a window to fly in, its speeds and limits
  options: `--speed`, `--fast`, `--look`, `--mouse`, `--pitch-limit`; the compile options are
  given as `--option=NAME=VALUE`, e.g. `--option=fuse=off`, listed with `multirenderer` alone); `builds` lists the
  builds kept on disk, `builds clear` removes them (`MR_BUILDS_LIMIT` sets their size limit,
  4 GB by default).

## Install

Linux and Windows, with Python 3.9+ (on Windows from python.org, e.g. `winget install
Python.Python.3.13`, run as `py`: the Microsoft Store's Python hides what it writes under
AppData, and the installer stops on it).

    python3 install.py              # a wizard: install, update, reinstall or uninstall
    python3 install.py install --yes
    python3 install.py update       # new sources, rebuild
    python3 install.py reinstall    # uninstall, keeping the prerequisites, then install
    python3 install.py uninstall    # --purge also removes your files and the prerequisites

It asks before installing what is missing: the Rust toolchain (rustup) and a C compiler (on
Windows, Visual Studio Build Tools with C++ and a Windows SDK; `install.py status` lists what is
missing). It builds from this checkout (or `--source <git URL or directory>`) into
`~/.local/share/multirenderer` (Windows: `%LOCALAPPDATA%\multirenderer`) and puts the program
in its `bin` with the shared libraries it runs on (the core, the parts and Rust's std), on your
PATH, with a desktop or Start menu entry. The sources and the toolchain stay installed:
generated builds are compiled against them.

An install made before 2026-12-08 copied only the program, which no longer runs alone (on
Windows it exits at once, missing DLLs); its `update` does the same. Run this checkout's
`install.py update` once.

## Trying it

    cargo build --release
    target/release/multirenderer edit spine

On Windows, `target\release\multirenderer.exe` runs as built too: the build puts Rust's std DLL
beside it.

The program opens on a canvas with its renderer running; the View shows what it gives. Click a
tile of the View and fly with W A S D and the mouse (Esc gives the keyboard back). A shipped
program is read only: press `open as my own copy` in the Text pane and give a file name. In your
copy, click a knob's value on a node, type a number and press Enter; drag from an output port to
an input port to rewire, or right-click the background to add a node; Ctrl+S saves, Ctrl+Z
undoes. The Keys pane lists every key and gesture.

## Checking

`python3 scripts/check.py` lints the architecture's symbolic form
([docs/target-architecture.spec](docs/target-architecture.spec); `scripts/spec.py ID` prints a
rule), builds, runs clippy and the tests, warnings counting as failures
(one Windows target is
cross-checked with clippy; `all` checks both and makes the release build; full logs in
`target/logs/`). Among the tests are the
binding tests: code outside a part's directory never names it, and a copy of the tree with
only new part directories added builds and lists them.

## License

MIT or Apache-2.0, at your option.
