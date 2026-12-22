## The program

- A renderer is set up by a program: plain Rust calling the library through a formal API. It
  creates objects (parts, values, units) and gives each references to the objects it reads or
  contains, so the system sees the structure as the code describes it (owner, 2026-12-21).
- The API is the description, not a graph format. Being Rust, the program is never limited
  by what a graph can say, and problems such as worlds larger than memory are solved in it as
  in any Rust program (owner, 2026-12-21). **◇** What a program builds is the structure the
  rest of this document calls the graph; graph files and graph text, once ways of writing it, are
  retired (owner, 2026-12-21).
- A program may be written by hand or generated (owner, 2026-12-21).
- A program needs no shape: no renderer function with fixed steps; some pipelines never have
  a step explicitly because they blur those lines (owner, 2026-12-21). **◇** The library names
  no such step: a camera, an image and rays are types and parts that some programs use.
- A hard-compiled program of the system runs on the CPU of each machine in the topology and
  manages the renderer there: setting programs up and running them, compiling, swapping
  built code, logging failures (owner, 2026-12-21).
- What calls the renderer is in charge. The system may place work inside what it is given,
  never beyond it (owner, 2026-12-21).
- **◇** Rust the system cannot see into (streaming from disk, talking to a server) may stand
  among the parts as an opaque part, joined to them by edges like any other: it is scheduled
  but not looked into, so it is neither fused, nor checked part by part, nor moved to another
  device.
- **◇** A program may rebuild parts of its structure between values, as a knob needing
  recompilation does; a decision inside the making of one value belongs to a part.
