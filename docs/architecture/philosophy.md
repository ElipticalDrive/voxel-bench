## Philosophy

1. **A renderer is a structure of parts, built by a Rust program, and nothing else.** The
   program is ordinary Rust: it creates objects and hands them references to the objects they
   read or contain, so the system sees the structure as the code describes it (owner,
   2026-12-21). There is no fixed list of stages, no set of blessed shapes and no required
   step: some pipelines never have a step another has, because they blur the lines (owner,
   2026-12-21). Any valid structure from the inputs to the outputs is a pipeline, and every
   renderer fits it.
2. **Pipeline graphs are fully generic.** Something is not generic only when the owner says so,
   for that case.
3. **Generic rules always win.** No special cases and no code written for a pair of
   components, fusion included: with a thousand techniques to come, that cannot be kept up.
4. **A node never knows or cares what lies outside it.**
5. **Boundaries are abstract.** The lines between nodes exist in the description. They need not
   exist in the compiled program, as long as it behaves identically with respect to the whole
   system's inputs and outputs. Fusion is the use of that freedom.
6. **Composition costs nothing while a pipeline runs.** Work done before it runs is fine.
7. **A feature costs only the pipelines that use it.**
8. **Algorithms keep their advantage.** An algorithm must be able to exploit the data
   structures it is fast with, under all of the above. This does not conflict with 4: a node
   asks nothing of its neighbour except that it supply a specific interface, which is the
   whole point of typing.
9. **The graph is pure until compilation.** It keeps its logical purity under the strict rules
   of this document up to compilation, the only place where the rules may be bent, and only as
   long as correctness is guaranteed (owner, 2026-11-29).
