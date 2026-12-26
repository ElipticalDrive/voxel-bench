## The program

- A renderer is set up by a program: plain Rust calling the library through a formal API. It
  creates objects (parts, values, units) and gives each references to the objects it reads or
  contains, so the system sees the structure as the code describes it (owner, 2026-12-21).
- The Rust program is the primary way to describe a whole pipeline. A graph is no
  concept of the architecture or of the APIs (owner, 2026-12-24).
- The API is the description, not a graph format. Being Rust, the program is never limited
  by what a graph can say, and problems such as worlds larger than memory are solved in it as
  in any Rust program (owner, 2026-12-21). Graph files and graph text are retired (owner,
  2026-12-21).
- A program may be written by hand or generated (owner, 2026-12-21).
- A program needs no shape: no renderer function with fixed steps (owner, 2026-12-21;
  why: [Philosophy](philosophy.md) 1). **◇** The library names
  no such step: a camera, an image and rays are types and parts that some programs use.
- A hard-compiled program of the system runs on the CPU of each machine in the topology and
  manages the renderer there: setting programs up and running them, compiling, swapping
  built code, logging failures (owner, 2026-12-21).
- What calls the renderer is in charge. The system may place work inside a unit it is
  given, never beyond it (owner, 2026-12-21; on moving work:
  [Devices, APIs and kernels](devices-apis-and-kernels.md)).
- A program may define components of its own: the structure takes a component the program
  defines, a value of the form the library's components have, which the host adds to the library
  it compiles with; it meets the same checks as a library component (owner, 2026-12-22).
- A program may define a node type of its own, as a struct in its Rust, and use its nodes like
  any other (owner, 2026-12-24). **◇** Such a type may come without a reference; its nodes are
  then shown as unchecked, never as correct.
- **◇** Rust the system cannot see into (streaming from disk, talking to a server) stands
  among the parts as such a node, an opaque part, joined to them by edges like any other: it is scheduled
  but not looked into, so it is neither fused nor checked part by part, and can stand on no other
  device.
- One program stands for one structure; which component a node runs and where it runs are named
  settings given to the program (on a command line, `share=light_rays walk.place=gpu`), not
  another program (owner, 2026-12-23). **◇** Two programs build the same structure when they
  hold the same nodes, by name and node type, joined by the same edges; **◇** an edge's marks
  (late, asynchronous, not fused) say when and how its value travels, so they belong to the
  edge, and two programs differing in marks are two structures. The component of a node,
  its unit, its knobs' values and the fields of an input node are not part of the structure, nor
  is which of its node type's inputs the chosen component reads: an input nothing reads costs
  nothing. A node more or less, another node type or another edge is another structure, and
  another program.
- **◇** A program may rebuild parts of its structure between values, as a knob needing
  recompilation does; a decision inside the making of one value belongs to a part.

**The renderer, its worker and the viewer.**

- A renderer's code holds no entry point. It holds a struct of one fixed name, which a separate
  Rust project linking the renderer instantiates; so renderers are loaded and unloaded without
  recompiling anything (owner, 2026-12-22). **◇** The struct implements a trait of the
  library that builds the structure from its fields; the project linking it is a small host
  made for each renderer, and unloading the renderer ends its process.
- The viewer (the GUI) does the work facing the user. One or more background worker processes,
  running persistently, are responsible for the renderers linked into them and manage their
  state; a worker is the go-between for its renderer's inputs and outputs. So renderers can be
  run in containers, and running statistics are collected per process (owner, 2026-12-22).
  **◇** A worker is the hard-compiled program of the system for the renderers it links.
  **◇** The statistics of a process tell the renderer's own time apart from the transfers.
- A hot swap swaps processes, not a renderer's pieces: a new renderer process is started and
  given the old one's connections (owner, 2026-12-22). No internal state and no GPU memory passes
  from one to the other, their layouts may differ; what passes are the connections by which
  inputs and outputs travel, such as the stream to the viewer's display widget, the incoming view
  data and file handles. Only those that the contracts of both workers with the viewer state pass
  over; those of the old worker that the new one cannot receive are deleted, and those the new
  one needs that the old one lacks are created (owner, 2026-12-22).
- A swap is warm, mostly hot: the new worker renders a few values of its outputs before it is
  swapped in, so the output shows no large hitch (owner, 2026-12-22).
- **◇** The contract between the viewer and a worker is the program's declared boundary (its
  input and output nodes and their edge types); there is no second schema of it.
