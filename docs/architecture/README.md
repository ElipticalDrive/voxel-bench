# Target architecture

For what the project is, with pictures, begin with the [overview](../overview/README.md).

**Accepted by the project owner, 2026-11-29; amended with the owner's answers and reorganised
2026-11-30.** This is what the bench is meant to be. The code is being rebuilt to it from an
empty skeleton; the earlier tree, with its own documents, is kept under the git tag `old-tree`.

**How to read it.** Lines marked **◇** are the agent's: they hold as the others do, and the
owner may overrule them at any time. Who changes the document, and how, is said in [Keeping to
this document](keeping-to-this-document.md). Unmarked lines are the owner's statements, put into
other words (dated where the date is known); the grouping and headings are editorial. Each
statement is made once, in the section it belongs to. The document states the target only:
plans, progress, measurements and the differences of today's code live elsewhere.

**Symbolic form.** [target-architecture.spec](../target-architecture.spec) restates every statement
here as a numbered rule over declared symbols, in the same sections and order, so that a design
or a piece of code can be held against a rule by its id. This text is the authority: where the
two disagree the symbolic form is wrong, and a change of meaning is made here first.
`scripts/spec.py` checks its form and prints rules by id.

**Revision of 2026-12-21.** The owner moved the architecture from a graph run in frames to a
structure built by a Rust program, run asynchronously over a topology described through the
same API. The new statements stand in [Philosophy](philosophy.md) 1, the
[Vocabulary](vocabulary.md), [The program](program.md), [Timing](timing.md),
Splitting under [Edge types](edge-types.md), Topology under
[Devices, APIs and kernels](devices-apis-and-kernels.md) and Control. Older lines are kept as
they were said. **◇** Until each is restated, an older line is read thus: *a kernel* is a unit of
the topology; *a frame* is one value of the group the line's outputs travel in, and *the previous
frame* that group's value before it; a line that holds only because frames are system-wide falls.
The text before the revision is under the git tag `pre-rust-api`.

Files, in the document's order (`scripts/spec.py` reads this list):

- [Vision](vision.md): what the bench is for: the two directions of exploration
- [Values](values.md): what the project weighs, and in which order
- [Philosophy](philosophy.md): the principles every design is held against
- [Derived principles](derived-principles.md): the owner's general way of judging the work, as the agent reads it from the owner's words (a reading; the owner corrects it)
- [Vocabulary](vocabulary.md): what each term means
- [The program](program.md): the Rust program that builds and runs the structure
- [The structure](structure.md): what a program builds: how its nodes are wired
- [The boundary](boundary.md): input and output nodes, and what enters and leaves by them
- [Post-processing](post-processing.md): the post effects the program runs after the structure
- [The world's input](world-input.md): the world as one edge: geometry, materials, lighting, media
- [Loading a world in parts](world-loading.md): how regions are asked for and provided while the renderer runs
- [Colour](colour.md): the one form colour leaves the renderer in
- [Timing](timing.md): when an edge's value arrives: groups, late and asynchronous edges
- [Edge types](edge-types.md): data types on edges, their storage, splitting and conversion
- [Nodes](nodes.md): node types, components, what a function states, work that creates work
- [Devices, APIs and kernels](devices-apis-and-kernels.md): devices, APIs, the topology and kernels
- [Control and compilation](control-and-compilation.md): control, compile-time options, fusion, builds
- [Speed](speed.md): what speed demands
- [Correctness and ideal-ness](correctness-and-ideal-ness.md): the scale outputs are judged on, and its two levels
- [Node types and references](node-references.md): what a node type is and what its nodes are held against
- [Checking a component](component-checks.md): generators, rounding bounds, regions and settings
- [Corner cases](corner-cases.md): a technique's policy, and how the reference follows it
- [Checking a pipeline](pipeline-checks.md): what holds a pipeline, no pipeline being judged by another
- [Validity and failure](validity-and-failure.md): refusals before code is made, failures while running
- [Gates and isolation](gates-and-isolation.md): gates, what they connect and what stays isolated
- [Features](features.md): optional capabilities: supported, requested, never paid for unused
- [The editor](the-editor.md): what the editor is to the architecture
- [Keeping to this document](keeping-to-this-document.md): how the code is held to these rules
- [Open questions](open-questions.md): what is not decided
