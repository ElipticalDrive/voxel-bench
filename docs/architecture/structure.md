## The structure

In files of their own: [The boundary](boundary.md) · [Post-processing](post-processing.md) ·
[The world's input](world-input.md) · [Loading a world in parts](world-loading.md) ·
[Colour](colour.md) · [Timing](timing.md).

**Wiring.**

- Any output of a type may be bound to any input accepting that type. The user adds nodes and
  wires them freely; nothing is dropped, rewritten or filled in behind their back.
- An input takes one edge. A node reading several values of one type declares a list input:
  each member is an input of its own, taking one edge with its own timing, and the node's code
  decides what it does with them. A node of its own may merge several edges into one (owner,
  2026-12-25).
- Every place rays are cast (primary, discovery, shadow, bounce, mesh shadows, later others)
  chooses its own method and data structure, independently or shared.
- Alternative mechanisms for one job are components that fit the same node. Several ways of
  implementing a technique are all built: as knobs where the difference lies at the level of
  the technique, generic down to the level of the node; a node grown unwieldy is split into
  nodes (owner, 2026-11-29).
- Starting points are Rust programs: the shipped renderers are programs (owner, 2026-12-21).
  There are no presets, bases or kinds of pipeline known to the code.
