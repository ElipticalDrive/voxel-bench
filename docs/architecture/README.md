# Target architecture

**Accepted by the project owner, 2026-11-29; amended with the owner's answers and reorganised
2026-11-30.** This is what the bench is meant to be. The code is being rebuilt to it from an
empty skeleton; the earlier tree, with its own documents, is kept under the git tag `old-tree`.

**How to read it.** Lines marked **◇** are proposals: they stand until the owner overrules
them, which may happen at any time. Unmarked lines are the owner's statements, put into other
words (dated where the date is known); the grouping and headings are editorial. Each statement
is made once, in the section it belongs to. The document states the target only: plans,
progress, measurements and the differences of today's code live elsewhere.

**Symbolic form.** [target-architecture.spec](../target-architecture.spec) restates every statement
here as a numbered rule over declared symbols, in the same sections and order, so that a design
or a piece of code can be held against a rule by its id. This text is the authority: where the
two disagree the symbolic form is wrong, and a change of meaning is made here first.
`scripts/spec.py` checks its form and prints rules by id.

**Revision of 2026-12-21.** The owner moved the architecture from a graph run in frames to a
structure built by a Rust program, run asynchronously over a topology described through the
same API. The new statements stand in [Philosophy](philosophy.md) 1, the
[Vocabulary](vocabulary.md), [The program](program.md), Timing under [The graph](graph.md),
Splitting under [Edge types](edge-types.md), Topology under
[Devices, APIs and kernels](devices-apis-and-kernels.md) and Control. Older lines are kept as
they were said. **◇** Until each is restated, an older line is read thus: *the graph* is the
structure a program builds (a graph file is one way of writing a program); *a kernel* is a
unit of the topology; *a frame* is one value of the group the line's outputs travel in, and
*the previous frame* that group's value before it; a line that holds only because frames are
system-wide falls. The text before the revision is under the git tag `pre-rust-api`.

Contents: [Vision](vision.md) · [Values](values.md) · [Philosophy](philosophy.md) ·
[Vocabulary](vocabulary.md) · [The program](program.md) · [The graph](graph.md) · [Edge types](edge-types.md) ·
[Nodes](nodes.md) · [Devices, APIs and kernels](devices-apis-and-kernels.md) ·
[Control and compilation](control-and-compilation.md) · [Speed](speed.md) ·
[Correctness and ideal-ness](correctness-and-ideal-ness.md) ·
[Validity and failure](validity-and-failure.md) · [Gates and isolation](gates-and-isolation.md) ·
[Features](features.md) · [The editor](the-editor.md) ·
[Keeping to this document](keeping-to-this-document.md) · [Open questions](open-questions.md)

Files, in the document's order (`scripts/spec.py` reads this list):

- [vision.md](vision.md): what the bench is for: the two directions of exploration
- [values.md](values.md): what the project weighs, and in which order
- [philosophy.md](philosophy.md): the principles every design is held against
- [vocabulary.md](vocabulary.md): what each term means
- [program.md](program.md): the Rust program that builds and runs the structure
- [graph.md](graph.md): the structure: nodes and edges, timing, state, the boundary
- [edge-types.md](edge-types.md): data types on edges, their storage, splitting and conversion
- [nodes.md](nodes.md): node types, components, opaque nodes, work that creates work
- [devices-apis-and-kernels.md](devices-apis-and-kernels.md): devices, APIs, the topology and kernels
- [control-and-compilation.md](control-and-compilation.md): knobs, control of a running structure, compiling it
- [speed.md](speed.md): what speed demands
- [correctness-and-ideal-ness.md](correctness-and-ideal-ness.md): how outputs are judged: exactness, scores, records
- [validity-and-failure.md](validity-and-failure.md): refusals before code is made, failures while running
- [gates-and-isolation.md](gates-and-isolation.md): gates, what they connect and what stays isolated
- [features.md](features.md): optional capabilities: supported, requested, never paid for unused
- [the-editor.md](the-editor.md): what the editor is to the architecture
- [keeping-to-this-document.md](keeping-to-this-document.md): how the code is held to these rules
- [open-questions.md](open-questions.md): what is not decided
