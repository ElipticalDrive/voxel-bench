## Control and compilation

**Control.**

- Control lies outside the nodes. **◇** The system decides what is called, when, in what order
  and where results are held.
- What calls the renderer is in charge: the system's choices are made inside what it is given
  (owner, 2026-12-21).
- The compiled program may erase, merge or reorder across node boundaries as long as the
  system's outputs for its inputs are unchanged.

**Compile-time options.**

- Any technique that does not significantly affect the deterministic functions of a graph's
  execution (fusion, when and how code is built, caching, the order and placement of work the
  system chooses, and the like) is taken during compilation as an optional feature that the
  user can control if they wish (owner, 2026-11-29). **◇** Each such option has a default, and
  turning it off still runs every valid graph.

**Fusion.**

- Fusion is not a back end or an API: it is an input to the compiler, given on the graph and
  shown there (owner, 2026-11-29). An edge may ask to be fused or kept apart; unmarked, the
  general rules decide. A request the rules cannot meet is refused with their reason. The
  compiled graph shows every edge's outcome (fused, stored and why, or an open function
  compiled into or called by its caller).
- **◇** Fusion rules speak only of properties a node states about itself, so a new node fuses
  without anyone writing code for it. Where no rule applies, the boundary stays.
- **◇** The first rule: a function over a grid reading an input at its own index computes that
  value in place, calling its writer compiled in, when the writer is pure, over the same grid,
  writes only that one value and reads nothing but at its own index or by calling, both run on
  the same one back end, and its API states that its code can be compiled together. The value
  is still stored for any other reader; a writer whose every read is fused is not run.
- An output read by a part that is fused and by one that is not stays fused where it is fused
  and is also written to a buffer for the other reader.
- Whether two parts are fused may make no difference to the result's speed, because the
  existing compilers optimise across the boundary either way; the graph may later also carry
  overrides of those compilers' own choices (owner, 2026-11-29; not designed yet).
- Fused and unfused outputs need not be identical bit for bit (a GPU driver, for one, may merge
  a multiply and an add differently once code is merged). No tolerance is fixed: the user
  controls the degree of fusion, and so exactly how things look and work.
- Hand-written fusions may exist, but outside the architecture: everything runs and works
  properly without them. As they accumulate they show how to write a better general fuser,
  which is known, ongoing upkeep.

**Compilers.**

- Existing compilers (`rustc`, the GPU driver) are used, and no compiler or JIT of our own is
  written, **except** where performance or another rule here makes it necessary.
- **◇** To start, node functions are written in Rust and WGSL and our machinery generates the
  control around them, looking inside functions only when a measured gap demands it.

**Builds.**

- Every component ships compiled once in a dynamic form, its inputs called indirectly and
  every output stored. Any valid graph runs from it at once; the optimised build, checked
  against it, replaces it when ready.
- **◇** A function with element code for the scalar API has its dynamic form made by the
  system from that code and its facts, as its built forms are: it writes no loop over its
  domain, no reading of its inputs and no writing of its outputs.
- **◇** Optimised code is built in the background by default: the graph runs at once in its
  dynamic form, and the built form replaces it between two frames when every build is ready; a
  failed build is shown and the dynamic form runs on. Waiting for the builds before the first
  frame is the other choice.
- Before built code replaces other code, it is run beside what it replaces and their outputs
  compared, the result shown; how many comparisons are made is a lever the operator controls,
  none included (owner, 2026-11-29). This holds wherever built code replaces other code: also
  when the builds were waited for before the first frame, and when code is rebuilt for a knob
  change (owner, 2026-11-30). **◇** One comparison by default; a difference is shown, not
  refused.
- Builds are made for the user's machine and cached. A build of native code is loaded into the
  running program and replaces the dynamic form there, without a restart (owner, 2026-11-29):
  the core and the parts are themselves shared libraries, and the build is linked against
  those very files.
- A build for the machine uses the machine's own instruction set, as a compile option that is
  on by default. The builds kept on disk have a size limit the user sets (4 GB by default),
  and a command clears them (owner, 2026-11-30). The limit is one for all builds on disk,
  whichever API keeps them; single builds can be deleted by a user who wants more control
  (owner, 2026-11-30).
- An API whose driver already caches compiled code keeps no cache of the bench's own (owner,
  2026-11-30).
