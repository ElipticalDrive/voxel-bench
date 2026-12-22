## Vision

A research project, and a toolkit for building and testing ultra-high-performance renderers of
voxel worlds. It explores in two directions at once:

- **breadth**: the range of algorithms. Basically any technique under the sun, in time,
  including ones that will not be the fastest;
- **depth**: how fast each of them renders.

Performance means speed and the quality reached at that speed. The point is understanding how
techniques behave, not picking a winner: a slow technique or a negative result is still a
useful result.

**In scope.** Voxel worlds plus meshes: very large, mostly static worlds, with fair amounts of
mesh animation. Renderers that are lossy or cut corners, that have no meshes or no lighting,
that are not real-time, or that need the disk or the network because their data exceeds
memory.

Worlds larger than memory are in scope (owner, 2026-12-13): a world need not be held whole
by the renderer or by any one machine. How such a world reaches a renderer (in blocks around
a viewer, from a server) is an
[open question](open-questions.md).

**Out of scope.** Other scene representations as the world (splats, signed distance fields,
neural fields).

**Platforms.** Intel and AMD CPUs, NVIDIA and AMD GPUs, Windows and Linux, X11 and Wayland.
Intel integrated graphics through the standard APIs, with no Intel-specific work. Code is not
hostile to other instruction sets or platforms without a technical reason.

**Longer range.** The architecture must not rule these out:

- use as a rendering library behind a simple interface (secondary: fine if it never happens);
- a model that learns the user's own machine, exploring it for as long as the user allows,
  stoppable and schedulable, and picking pipelines from what it learned;
- every pipeline compiled on the user's machine (the compiler ships with the product), a
  common subset shipped precompiled, and a user-started mode that spends as long as it needs
  on the best build;
- one node's work split over several devices.
