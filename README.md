# MultiRenderer

MultiRenderer is a research project and a toolkit for building and testing ultra-high-performance
renderers of voxel worlds. A renderer is a short Rust program that joins techniques; each technique
is written once, checked by itself and freely combined with the others, on the CPU and the GPU.
**The [overview](docs/overview/README.md) shows what that means, with pictures.** How the repository
is laid out and checked is in [docs/development.md](docs/development.md).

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

The program opens as its source, what each line makes beside it, its renderer running; the View
shows what it gives. Click a tile of the View and fly with W A S D and the mouse (Esc gives the
keyboard back). The first edit of a shipped program makes your own copy of it, a `.rs` file where the editor was started.
The [tour of the editor](docs/overview/editor-tour.md) goes on from there; the Keys pane lists every
key and gesture.

## License

MIT or Apache-2.0, at your option.
