# Target architecture

**Accepted by the project owner, 2026-11-29; amended with the owner's answers and reorganised
2026-11-30.** This is what the bench is meant to be. The code is being rebuilt to it from an
empty skeleton; the earlier tree, with its own documents, is kept under the git tag `old-tree`.

**How to read it.** Lines marked **◇** are proposals: they stand until the owner overrules
them, which may happen at any time. Unmarked lines are the owner's statements, put into other
words (dated where the date is known); the grouping and headings are editorial. Each statement
is made once, in the section it belongs to. The document states the target only: plans,
progress, measurements and the differences of today's code live elsewhere.

**Symbolic form.** [target-architecture.spec](target-architecture.spec) restates every statement
here as a numbered rule over declared symbols, in the same sections and order, so that a design
or a piece of code can be held against a rule by its id. This text is the authority: where the
two disagree the symbolic form is wrong, and a change of meaning is made here first.
`scripts/spec.py` checks its form and prints rules by id.

**Revision of 2026-12-21.** The owner moved the architecture from a graph run in frames to a
structure built by a Rust program, run asynchronously over a topology described through the
same API. The new statements stand in [Philosophy](#philosophy) 1, the
[Vocabulary](#vocabulary), [The program](#the-program), Timing under [The graph](#the-graph),
Splitting under [Edge types](#edge-types), Topology under
[Devices, APIs and kernels](#devices-apis-and-kernels) and Control. Older lines are kept as
they were said. **◇** Until each is restated, an older line is read thus: *the graph* is the
structure a program builds (a graph file is one way of writing a program); *a kernel* is a
unit of the topology; *a frame* is one value of the group the line's outputs travel in, and
*the previous frame* that group's value before it; a line that holds only because frames are
system-wide falls. The text before the revision is under the git tag `pre-rust-api`.

Contents: [Vision](#vision) · [Values](#values) · [Philosophy](#philosophy) ·
[Vocabulary](#vocabulary) · [The program](#the-program) · [The graph](#the-graph) · [Edge types](#edge-types) ·
[Nodes](#nodes) · [Devices, APIs and kernels](#devices-apis-and-kernels) ·
[Control and compilation](#control-and-compilation) · [Speed](#speed) ·
[Correctness and ideal-ness](#correctness-and-ideal-ness) ·
[Validity and failure](#validity-and-failure) · [Gates and isolation](#gates-and-isolation) ·
[Features](#features) · [The editor](#the-editor) ·
[Keeping to this document](#keeping-to-this-document) · [Open questions](#open-questions)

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
a viewer, from a server) is an open question below.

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

## Values

- **Exploration.** The space of techniques is the subject. Nothing is left out because it is
  expected to lose.
- **Creative freedom.** What is wired to what is the user's business. Powerful tools are
  preferred to safeguards: state what a choice costs, and let it run.
- **Generality.** The next thousand techniques arrive without special cases. Components are
  generic as graphs are: what several of them share is written once and drawn on, never
  copied from one into the next (owner, 2026-12-04).
- **Speed.** Half the point, and pursued by general means.
- **No opinion on hardware.** The user controls the use of system resources. Defaults may be
  chosen; arbitrary thresholds are never built into rules.
- **Nothing silent.** No substituting a different pipeline from the one asked for; what is
  left out is named; failures are shown.
- **Correctness is tested,** never guessed or judged in advance.
- **Correct first, then fast.** Everything is built correctly before anything is optimised,
  and optimisation goes to what future additions will share (owner, 2026-11-29).
- **Learning by trying.** Live tools, immediate feedback, views that show how a renderer runs.
- **No limits built in for later.** The architecture is settled properly before it is built on.
- **Reuse without redundancy.** Redundancy is the same algorithm written again to accommodate
  a combination of features. The same algorithm once per device, API or mechanism, or in
  versions that differ in something essential (precision, layout, a trade-off), is not
  redundant.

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

## Vocabulary

One word per thing and no word for two things (owner, 2026-12-21: a concrete vocabulary for
every piece, approved as set). In older lines, *part* reads as node, *kernel* as unit,
*frame* as the revision note says.

**What a program builds**

| Term | Meaning |
|---|---|
| **Program** | Rust code that builds a graph through the library's API, written by hand or generated; the system sets it up and runs it (owner, 2026-12-21). Never the compiler's output. |
| **Builder** | The API object a program calls to make nodes and edges. |
| **Graph** | Nodes, edges and knobs: the whole structure a program builds, the description of a renderer. A graph file is one way of writing a program. |
| **Component** | A kind of reusable unit: its state, its functions, its typed inputs and outputs, its knobs. Like a struct type. |
| **Node** | An instance of a component in a graph, like an instance of a struct: it owns state and has callable functions. It has no control of its own. (*Part* in older lines.) |
| **Port** | A named input or output of a node. |
| **Edge** | A binding of one node's output port to another's input port, with a timing. |
| **Edge type** | The contract of what an edge carries: an interface, not one piece of data. |
| **Edge mark** | A property of one edge: fuse or apart, iterated, late, async. |
| **Value** | One piece of data an edge carries. |
| **Group** | Values marked as arriving together: synchronous with respect to each other, asynchronous with respect to everything else, and compiled so (owner, 2026-12-21). |
| **Split, piece** | A type's own way of dividing a value into pieces, joining pieces back, and running work on pieces (owner, 2026-12-21). |
| **Input node, output node** | Named nodes marking the boundary between the graph and its caller, which connects each to whatever it chooses. |
| **Opaque node** | Rust code the system schedules but does not see into (see [The program](#the-program)). |
| **Knob** | A setting of a node or an edge from outside it. A *live knob* changes without recompilation; a *build knob* needs it (owner, 2026-12-08: a different kind of knob and no less a knob). |
| **Gate** | A simulated gap between units, placed on an edge. A gate and a unit are separate concepts: a unit places control, a gate simulates a gap for data; either can exist without the other. |

**What the caller states**

| Term | Meaning |
|---|---|
| **Caller** | Whatever calls the renderer. It is in charge: the system may place work inside what it is given, never beyond it (owner, 2026-12-21). |
| **View** | The caller's statement of what it wants: camera, image, the colour leaving the renderer, and the features requested. |
| **World** | The data rendered, held in world parts (voxels, meshes, lights, materials, textures). |
| **Feature** | An optional capability (lighting, textures, media, transparency, ...). *Supported*: a node or graph can give it. *Requested*: asked by the view, a build knob (see [Features](#features)). |
| **Technique** | A way of rendering or of doing part of it. Often several nodes in a graph; never a unit the system knows. |

**Where it runs**

| Term | Meaning |
|---|---|
| **Topology** | The machines and units a program uses, how they are connected and what crosses between them, described through the API (owner, 2026-12-21). |
| **Machine** | One computer of the topology. |
| **Device** | A slot of the run's device configuration (`cpu`, `gpu`, `gpu1`, ...). Devices are generic: a CPU and a GPU are just different devices, told apart only by the APIs each supports. |
| **API** | The interface by which software speaks to a device's hardware (scalar code, WGSL through wgpu, AVX2, AVX-512). Rasterisation is a technique, not an API: it is a node type or a group of them, whose code uses the hardware rasteriser through an API that reaches it (owner, 2026-11-29); **◇** likewise hardware ray queries. |
| **Back end** | A pairing of device and API, nothing more; it is not a structure of execution. |
| **Unit** | A domain of control in the topology: a CPU or a group of CPUs, or a GPU's domain of control (owner, 2026-12-21). Replaces *kernel*, the word of older lines. |
| **Shader** | Code run on a GPU. (*Kernel* is not used for it, nor for anything else: a node walking rays through a structure is a *walk*.) |

**The system**

| Term | Meaning |
|---|---|
| **System** | Everything outside the nodes that drives them. |
| **Host** | The hard-compiled program of the system on each machine's CPU: sets programs up and runs them, compiles, swaps built code, logs failures (owner, 2026-12-21). |
| **Compiler** | What turns a graph into a compiled program. |
| **Compiled program** | The compiler's output. Always named in full, never *program* alone. |
| **Fused region** | Nodes compiled together into one piece of code. |
| **Folding** | The compiler removing everything the current request does not need. |
| **Scheduler** | The part of the system deciding what runs when and on which unit. |
| **Check** | A test of a graph's validity before compilation; a failed check is a refusal. |

**Correctness and people**

| Term | Meaning |
|---|---|
| **Reference** | A guaranteed-correct technique a result is compared with. |
| **Ideal-ness** | The degree, as a percentage, to which a result matches what a guaranteed-correct reference gives. |
| **Record** | Stored results that tests compare against. |
| **Role** | A group of node types (storage, shading, walk, ...) for people: menus, documents, the editor. It belongs to the node type, so every component of that type shares it (owner, 2026-12-01). Roles have no behaviour in the system. |
| **Frame** | Retired: no concept of the system (owner, 2026-12-21); nothing is aware of timing except what actually uses it. Before 2026-12-21: one output set of data, a new one requested when the previous one finished. **◇** Older lines' frames are read as the revision note above says. |

## The program

- A renderer is set up by a program: plain Rust calling the library through a formal API. It
  creates objects (parts, values, units) and gives each references to the objects it reads or
  contains, so the system sees the structure as the code describes it (owner, 2026-12-21).
- The API is the description, not a graph format. Being Rust, the program is never limited
  by what a graph can say, and problems such as worlds larger than memory are solved in it as
  in any Rust program (owner, 2026-12-21). **◇** What a program builds is the structure the
  rest of this document calls the graph; a graph file is one way of writing a program.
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

## The graph

**Wiring.**

- Any output of a type may be bound to any input accepting that type. The user adds nodes and
  wires them freely; nothing is dropped, rewritten or filled in behind their back.
- Every place rays are cast (primary, discovery, shadow, bounce, mesh shadows, later others)
  chooses its own method and data structure, independently or shared.
- Alternative mechanisms for one job are components that fit the same node. Several ways of
  implementing a technique are all built: as knobs where the difference lies at the level of
  the technique, generic down to the level of the node; a node grown unwieldy is split into
  nodes (owner, 2026-11-29).
- Starting points are Rust programs: the shipped renderers are programs, and no graph file is
  shipped (owner, 2026-12-21). There are no presets, bases or kinds of pipeline known to the
  code.

**The boundary.**

- The graph meets the rest of the program only at named **input nodes** and **output nodes**,
  which mark its boundary. The program around it (the editor) lets the user connect its own
  functions to them: the render coordinates come in from the editor; a screen output goes to
  one display or to several (the first by default), to a file, to nothing (headless) or to
  something else. The renderer is agnostic to where its inputs come from and what its outputs
  are used for; everything beyond the boundary is the editor's to decide (owner, 2026-11-30).
- Analysis happens inside the graph, ahead of the output node (owner, 2026-11-30).
- Post-processing is no part of the renderer's graph (owner, 2026-12-09, replacing
  post-processing inside the graph of 2026-11-30), so the graph is the same whatever
  post-processing follows it. Every post effect (tone curves, depth of field, anti-aliasing,
  history clamps, sharpening and the like) is a library component, checked against its
  reference as every component is; the program runs them after the graph, in the order the
  user chose, on what the graph gives out at its output nodes (colour, hits, distances).
  History is the post effects' own state, not the graph's.
- Post-processing refines the constructed image and is no part of generating it (anti-aliasing,
  tone mapping, motion blur and the like). Compositing constructs the frame, so it is rendering,
  inside the graph. A post effect needs either the present frame's outputs alone or also
  information over time: temporal refinement is post-processing, its history held as below
  (owner, 2026-12-09).
- The same aim reached by taking more samples while the image is made (multisampling: several
  rays per pixel, rays through a lens, rays spread over the frame's time) is generating, so a
  component of the graph; reached by working on the finished image, it is a post effect (owner,
  2026-12-09).
- One post-processing step is always there: bringing the renderer's output to the display's
  resolution by resampling. So a graph may give an image of another resolution or sample count,
  and that step brings it to the display's; the resolve of a multisampled image is this step
  (owner, 2026-12-09).
- **◇** The resampling step is a post effect like any (a checked library component,
  exchangeable), the one that cannot be absent.
- The divisions the description states (graph, post effect, mapping to a display) are of the
  description, as the lines between nodes are ([Philosophy](#philosophy), boundaries are
  abstract): what is compiled may merge across them, whichever is faster, as long as it is
  functionally identical (owner, 2026-12-09).
- **◇** That it is functionally identical is shown as fusing is: the merged form against the
  divided one; the checking of a graph stays at its outputs in the divided form.
- A post effect is a component under the same rules as any other (typed inputs, devices,
  knobs, a reference), only run by the program instead of the graph (owner, 2026-12-09).
- The chain of post effects (which ones, in what order, their knobs) is a setting of the
  program (the editor), outside the renderer: no graph file and no format of the renderer
  holds it, and the program may keep it with its own local state (owner, 2026-12-09).
- **◇** The boundary hands the chain the program's whole view: the view's type with every
  part given on demand, not only the parts the graph reads, so a post effect reading a part
  no node of the graph reads (the frame's number) is not refused for it.
- **◇** The chain's output replaces, in the view, the graph output it refined; the bare
  output stays selectable beside it, by the means that choose any other output shown.
- A temporal post effect's history is held by the program, one per post effect, and restarted
  when the view or the world jumps (owner, 2026-12-09).
- **◇** The boundary or the program says a jump: the next frame does not continue the last (the
  camera is set to a pose, not flown; the world's setting is changed). The program then
  restarts every history of the chain, so the first frame after equals a fresh chain's first;
  the effects know nothing of it.
- An output node is named for what it gives (colour, distance, the hit), never for a post
  effect that reads it: no graph is made for a post-processing technique, and one graph serves
  every chain of post effects (owner, 2026-12-09).
- A graph may hold output nodes nobody reads. Such an output, and whatever only it needs, is
  inactive: not compiled in, costing nothing. So turning a post effect on or off changes no
  graph file; it is settled at compile, as a requested feature is (owner, 2026-12-09).
  The check of a graph's validity made before compilation covers the whole graph, the outputs
  nobody reads and what only they need included; an inactive output that passes it is taken
  as valid, and nothing is compiled for it (owner, 2026-12-09).
- Where a post effect needs an output the graph lacks, the editor finds the edge by its type,
  as inputs are matched to worlds: where one edge could give it, the editor offers to add the
  output (a general output, named for what it gives, kept from then on); where several could,
  it names them and the user picks; where none can, the post effect is refused, naming what is
  missing. Nothing edits a graph silently (owner, 2026-12-09, replacing the refusal of every
  post effect whose input no output node gives).
- The renderer only renders (owner, 2026-12-09). The program that uses it talks to it through
  the input nodes and receives its results through the output nodes; the renderer does no
  post-processing, generates nothing and requests no loading.
- The world's input only provides information: it states what exists and selects nothing for
  a view (owner, 2026-12-09). Choosing what matters for a view (which lights reach a pixel,
  how much detail) is rendering, done by components in the graph. When a part of a world is
  loaded is never chosen by the graph: at most it gives out, at an output node, information
  the decision uses.
- Camera, time and the world with its changes enter through the boundary, and nothing
  reaches a node by another route. A graph cannot and should not generate its own world: the
  world and the camera data are inputs to the renderer (owner, 2026-11-30). A renderer graph
  changes neither the world nor the view: it converts them into another form (owner,
  2026-12-07).
- **◇** Which world feeds an input is chosen by the program around the graph (the editor, a
  command, a test), never by the graph. There is no default world: where several worlds could
  feed an input and none is chosen, the input is refused, naming it and those worlds; where
  one could, it does.
- The world keeps the data of what it ideally looks like (the colours of its materials, its
  sky, its lights), itself or in an entity it owns; it is a shading node's contract to
  render that accurately. A world may hold whatever kinds of data it wants; where it lacks
  some, the nodes that need them cannot be supported, since nothing provides their inputs
  (owner, 2026-11-30).
- The world is one edge, its value in three parts: geometry, materials and lighting (owner,
  2026-12-07). A graph has one world input, the world's changes arriving with it; a node
  states which parts it reads, as with any type's parts given on demand, and a part no node
  reads costs nothing. What the world uses of each part it states itself, by the rule of
  features.
  Lighting is one thing (owner, 2026-12-08): the part is what the world stores and gives of
  its light, and the feature lighting requested with the view is what makes a node read it,
  so a world stating no lighting part supports no lit graph. Light reaches a node only as
  this part of the world edge: there is no edge type for lights or lighting of any kind. The
  part holds a list of lights; a sun is a direction light with an angular size in it, and
  sunlight is no concept within the graph.
  A light's size is one feature, extent, stated by the view beside lighting and read only by
  the lights input of a shading that casts rays across a light (owner, 2026-12-13). Without
  it every light is seen at its centre, one ray along the one reduction of a light to a
  point. A view asking it is refused for a graph holding any reader that sees lights only at
  their centre, a medium included.
  Media are a job of their own (owner, 2026-12-10): the lighting part also describes the
  world's media, as data of the world beside its lights: each a participating medium fully
  described, where it lies (a box), what it takes away of the light per unit of distance and
  which share of that it scatters (each per colour channel), the light it gives of its own,
  its phase's anisotropy, the height over which it halves and the height that is stated at,
  and its index of refraction (owner, 2026-12-11: widened to all a medium may later need),
  each field with a value meaning nothing; whether a frame shows media is a feature
  requested with the view, a knob of the view input as lighting and textures are; and a
  medium node type realises it, taking the shaded colour, the camera's rays, the query and
  the world's lighting part, and giving the colour seen through the media, in the form. So media combine with any surface technique,
  and no surface technique has a medium variant of its own. **◇** A technique is of the
  medium type only where its meaning is the colour behind it changed along the ray to the
  eye; one that fits only by a special case stays of the type it is of. **◇** The world
  describes more than its techniques render: a technique reads only the fields it uses, and a
  reference of a technique (or of the medium type) meeting a medium whose field it does not
  render, away from its value meaning nothing, refuses that world rather than ignore it. Today
  the emission, the anisotropy, the thinning with height and the index of refraction are
  described by the world and rendered by no technique.
- An input node is code outside the graph handing data in (owner, 2026-12-07): the program's
  way of talking to the renderer, in the graph's own representation. Each is typed, and its
  value is set by the caller of the renderer. Compilation may reduce the distinction to a much
  lower-level interface (owner, 2026-11-30).
  Neither an input node nor an output node is a part of the graph (owner, 2026-12-08): that it
  looks like a node from inside is an appearance, kept so the graph's nodes know nothing of
  what lies outside. It is the interface between the outside and the inside of the renderer,
  and the compiled output need hold no such detour. **◇** So an input node may hold knobs that
  are no part of the value it hands in: they are read only by the code outside the graph, and
  the graph never receives them.
  **◇** An input node carries a plain value (a pose, a size, a time, a set of world changes);
  the nodes behind it make of it what they like (a camera node makes rays of a pose).
- An input tells what it holds: its type and the parts of it its readers read. A value is set
  with what it is made of; one of another type or other parts is refused, naming the input,
  what it holds and what was given (owner, 2026-12-02).
- The camera data describes everything the renderer needs to know about what it is to
  render, given the world. The lens shift and every other property of the camera itself are
  part of it and arrive at its input node, never as a knob of a node inside the graph
  (owner, 2026-12-01).
- A world neither contains nor offers views (owner, 2026-12-07). What restricts or prepares a
  view (only level or only orthographic views, for a component accepting no other; lights
  placed for the viewer's convenience from what is in view) is a knob of the view input, work
  of the editor's side, never a node of the renderer: the view input describes which view
  inside the world is rendered. The day (hour, latitude, day of the year) describes the world
  to be rendered, so it is a knob of the world input (owner, 2026-12-08); a world's sky and
  lights following it are the editor setting the graph's inputs by itself, no part of the
  graph.
- The size of the display output is a knob, and it belongs to the camera, being a
  description of the rendered output: it arrives with the camera data at its input node.
  Changing it may require a rebuild. The screen is no domain of the core, only a grid sized
  by that value (owner, 2026-11-30). **◇** So the core knows no image, colour or screen.
- An output node carries any stored type (a field of colour, a field of hits, a set of
  items); the program outside decides how to show or save it (owner, 2026-11-30), a colour
  on a display by its own mapping (owner, 2026-12-08).
- An output is handed to its reader as words by default. A reader sharing the device the output
  lives on may ask for it where it lives (the device's buffer, laid out in its type's stored
  form), and then it is not read back; an output nobody asked for is not read (owner,
  2026-12-07).
- Colour leaves the renderer in one form (owner, 2026-12-07): linear signed fixed point, 1.0
  being the full white of SDR. Values below zero are colours outside the primaries, kept for
  the mapping to a display of wider gamut (owner, 2026-12-08). A renderer solving for more
  accuracy than is asked of it is slowed down, and a fixed point lets free choices at compile
  time (smaller numbers) take the rest. The form is stated by the colour type, so the core
  still knows no colour: **◇** as the form its values are written in (see [Edge
  types](#edge-types)), so every colour written is in it and no component makes it so itself. A precedent is scRGB's 16-bit form (linear and signed, 1.0 at 8192:
  13 bits after the point, up to about 7.5).
  - The view carries three knobs for it: the white point (a default of 203 cd/m², BT.2408's
    reference white, and the user's offset from it); the headroom above white, in whole bits (none:
    SDR; h bits: up to 2^h times white); the precision, in bits after the point. The precision is a
    request, met or exceeded, never missed: a component is free to use smaller numbers wherever they
    still meet it, chosen at compile time, so it costs nothing while running.
  - The precision is 8 bits after the point unless the user chose otherwise, a floor a carrier
    may exceed (working data holds more); the final rounding to a display's codes is the mapping
    to the display's, not the form's (owner, 2026-12-10).
  - The headroom and the precision are knobs of the view needing recompilation (owner,
    2026-12-08): a change of either is complete only once every node whose code it changes is
    recompiled (see [Features](#features) on such knobs).
  - **◇** The headroom has a largest value, 4 bits (16 times white), the highest code is
    compiled for: a view stating more is refused, naming the knob, when its graph is compiled,
    not clipped to it in silence.
  - Light becomes the form inside the graph, as part of the shading and lighting (owner,
    2026-12-08): the form is the working data wherever it is pertinent, and the common form of
    the colour the graph gives out.
  - There is one graph in a renderer, agnostic to what its outputs go to (owner, 2026-12-08).
    The mapping to a display is done by the program (the editor) after the graph: it applies
    the display's curve, clips to the headroom the display states and rounds to its codes, SDR
    or HDR (owner, 2026-12-08).
  - The mapping to a display only converts to the display's codes and does no tone mapping: a
    tone curve is a post effect, working in the common form of the colour (owner, 2026-12-09).
    The resampling to the display's resolution stands before it (owner, 2026-12-09).
  - That the precision is met is a check, not a hope: a component's declared rounding loss
    (the largest difference it was seen at, in steps of floating point, per device) is held
    against the requested precision by measuring the scored output's difference in the
    form's own steps (2^-precision) at the top of the headroom range: at most half a step
    (owner, 2026-12-08).
- **◇** What counts as an output: the image, state that affects later images, and whatever the
  user asks to observe. Observing or gating an edge makes it exist; otherwise it may vanish in
  compilation. Timings are measurements, not outputs.

**Timing.** Edges may run in both directions and form cycles.

- Everything is made asynchronous as far as possible, so that nothing is aware of timing
  except the things that actually use it, and everything timing-critical assumes nothing of
  the timing of anything outside itself (owner, 2026-12-21). A frame is no system-wide
  concept, and no part is given the role of providing a clock (owner, 2026-12-21).
- Data that should arrive associated, and can be guaranteed to, is marked and compiled so:
  several pieces of information are assigned to one group, everything in it synchronous with
  respect to each other and asynchronous with respect to everything else (owner,
  2026-12-21). **◇** A group is a type whose members travel together. Where its members are
  made by different parts, one joining part assembles it, and that is the only place that
  waits.
- Readers wait as little as possible: only where a reader actually needs a value it does not
  have. Several parts may share a process, where only one has execution at a time (owner,
  2026-12-21). **◇** The runtime is the scheduler: a part runs when the inputs it needs are
  there, on the cores its unit owns. Rust's async serves the waiting kinds of work (network,
  disk, a device finishing); a part's own code is an ordinary function.
- A chain whose parts provably run in lockstep (each reader waiting for exactly the value its
  writer makes from the same inputs) is collapsed by the compiler into one synchronous block,
  fused by the rules of fusion, so asynchrony in the description costs nothing where it is
  not used (◇, agreed by the owner 2026-12-21).
- **◇** A deterministic schedule is a run option: the same inputs give the same order, for
  tests and for finding faults. Checks compare values matched by what they were made from;
  that they hold may be shown empirically (owner, 2026-12-21).
- The kinds of edge below (iterated, from the previous frame, asynchronous) are the older
  lines' timings, read by the revision note; *in this frame* was the default before
  2026-12-21 and is none now (owner, 2026-12-21).
- *Iterated*: see work that creates work, under [Nodes](#nodes).
- *From the previous frame*: the edge carries the value its output held at the end of the
  frame before; in the first frame, and in the first frame after the extent of its value's
  own grid changes (a grid of another size cannot be carried), the input takes the empty
  value of its type (no items, a grid of empty elements) (owner, 2026-11-30). A value with
  no grid extent of its own (an open function, a set of items, an input value) is carried
  across any change of size. Inputs such as the world and the view are set from outside the
  graph and never change during a frame, so they are read as they are at every point, late
  or not (owner, 2026-12-02). The frame's number (which frame this one is, counted from the
  first) belongs to the view and is fed with it from outside; no node keeps a count of its own
  for it (owner, 2026-12-07).
  - Last frame's value of an open function is the function over its node's state as it stood
    at the end of the frame before; the system keeps that state, paying a copy only where
    the state is written before the caller runs (owner, 2026-11-30).
  - The empty value of an open type is stated by the edge type, as code per API (a query:
    every ray misses; a volume: no cell). A type that states none, or has neither it nor a
    stored form, cannot be carried late or asynchronously: a type mismatch, not a gap
    (owner, 2026-11-30).
- *Asynchronous*: an edge whose arrival cannot be known at compile time relative to frames
  (loading from disk or the network, a slow rebuild). Only certain nodes can take one in,
  storage nodes among them. The node sees nothing different in the input itself; it is invoked
  to process that input at a time that cannot be known in advance. The nondeterminism this
  brings is fundamental to nondeterministic features such as networking and disk access, and
  accepted.
  - **◇** Taking an asynchronous edge is a property a node's input declares; binding one to an
    input that does not declare it is a type mismatch.
  - The producer is the part of the graph joined to the edge's source by edges that are not
    asynchronous. It runs under control of its own, as a program on a thread of its own, so
    the frame never waits for it. Each value it finishes reaches the input in exactly one
    frame, oldest first; in a frame in which none arrived the input holds the empty value of
    its type. A producer that fails fails the program with its failure (owner, 2026-11-30).
  - The producer starts its next value only once the frame took the last, so by default it is
    one value ahead and nothing queues. How many values may wait is a knob of the edge: the
    use of memory is the user's to control (owner, 2026-11-30).
  - Where the source of an asynchronous edge is joined to the graph's outputs, the frame
    itself is the producer: each value it finishes reaches the input in the next frame (as
    over a late edge, without the reset on a change of size) (owner, 2026-11-30).
  - On a cycle made only of asynchronous edges, a reading producer counts as having taken a
    value when it starts its next run (a queue of one inside the cycle), and its first run
    reads the empty value; so such cycles exist without waiting on themselves for ever
    (owner, 2026-11-30).
  - Where the frame is the source and a producer the reader, both earlier rules stand: the
    frame never waits, and the edge's knob bounds how many values wait. So when that many
    wait untaken, the frame's newest value replaces the oldest of them; the number replaced
    is shown, never silent. With the knob unbounded none is replaced, at the cost of memory
    (owner, 2026-11-30, accepting the proposal on condition that it follows from the rest
    without contrivance: it is what the two rules leave).

## Edge types

A new edge type is defined when there is a **class of data structures an algorithm requires to
work at all**, and keeping it as that algorithm's own state would break the generic rules.
Otherwise the structure stays the node's state.

**The types of nodes and edges are never complete.** More techniques will need more of both,
and scaling is expected to add them. Whatever is listed or built at any time is what has been
needed so far.

- **◇** Adding a type of node or edge is ordinary work, not a change of architecture: it touches
  the new type and the components that use it, never the core or unrelated components.
- **◇** The core and the compiler hold no list of types. What they need to know of a type, it
  declares.
- **◇** If a new type cannot be handled by the existing general rules, the missing rule is added
  in general terms, speaking of declared properties and never of that type.

**What a type is.**

- Every edge type is a set of functions, each over a domain: once per frame, a finite grid, a
  finite set of items, or open arguments such as a ray. A grid or item function can be stored
  in a buffer or run inside its reader; an open one can only be called, compiled into its
  caller. There is no separate kind of "code" edge.
- An edge type is an interface, not one piece of data (owner, 2026-11-29). One node may give
  several outputs, of several types, from one state; what no edge uses is optimised out at
  compilation. **◇** Each API names a node's functions per output, so two of its types may
  name the same function.
- **◇** A type has one meaning. If a consumer would have to ask who produced a value, there are
  two types.
- **◇** A type is stated as what any future producer must provide, never as what today's one
  producer happens to do.
- Screen fields are one generic type with the value type as a parameter; each value type makes
  a distinct type, and what is written once per type is written once for all of them.
- **◇** Delay by a frame, transfer between devices, gating and conversion are written once per
  type (or once for all types) and work on every edge carrying it.
- **◇** A type may state the form its values are written in: a function of one value per API,
  reading knobs needing recompilation that reach the writer, which leaves a value already in
  the form unchanged. The type states once, beside itself, that it has a form and its knobs,
  naming no API; the function's code for each API stands in an extension of that API, which
  to the rest of the code is part of the API, so shared code holds no API's language for it. A
  type stating a form that some API's extension lacks is refused, naming the type and the API
  (the owner, 2026-12-12). Every value of the type a node writes passes through it, on an output
  or to a reader fused with it, on every device; the system applies it knowing only that the
  type states one, and no component writing the type does it itself (derived from the colour
  form, 2026-12-11).

**What crosses an edge.**

- A node's state layout is private. A layout crosses an edge only where a type's function is
  stored, taken from the type's element declaration, or where the type offers an optional
  function giving a raw layout, which a consumer may use when it is present.
- The mechanisms below (adapters, optional functions chosen at compile time, cursors), with
  observing any edge, the frame cap and the judgements against a requested speed, and
  meshes, are all proven while the foundation is built, before scaling (owner, 2026-11-30).
- A node can be given a feature it lacks by an *adapter*, compile-time code that works even if
  slower: good pairings are fast and poor ones still work. An adapter is never a fallback
  chosen while running.
- **◇** A query that only makes a structure faster (is this whole cube empty?) is an optional
  function of its type, with a default; the consumer's code is chosen at compile time from what
  its input offers. It is not a type of its own.
- An edge type may state a capability function that not every provider gives. A consumer
  states that it requires it; a graph binding it to a provider without it, and without an
  adapter giving it, is refused with the reason (owner, 2026-12-01).
- What a type tells that some providers must do extra work to give (the real orientation of
  the surface a ray hit, for one) is paid for only where a consumer uses it: the work and
  what carries it are removed at compilation from every pipeline that does not (owner,
  2026-12-01).
- A type may state parts that providers give on demand; an edge's value holds the parts its
  readers state they read, traced back through the nodes that carry them; nothing else
  holds or computes them (proposal accepted by the owner, 2026-12-01).
  - **◇** An input node holds alike the parts its readers read: a value given it holding
    more parts of its type is taken without them, dropped where it enters by the fields its
    stored forms name, so a program hands each graph (and the chain of post effects) the one
    value it holds, the frame's number in the view among its parts.
  - A port read with a part by one reader and without it by another gives one value, with
    the part; the reader that does not read it ignores it. Nothing is computed twice and
    no node is made twice for it (proposal accepted by the owner, 2026-12-01).
  - A part may name the parts of the same value it is computed from (a hit's place on the
    face, from its orientation); asking it asks them too, on every edge that holds it, so
    whoever asks it gets a right one (accepted by the owner, 2026-12-07).
  - **◇** A type may hold its parts as members, each a value of its own with its own stored
    form: a node reading a part is given that member alone, and a member no node reads is
    neither fed, stored nor bound (derived from the world as one edge, 2026-12-08).
  - **◇** A part may itself have parts, by the same rule: a member may be a type with parts
    given on demand or with members of its own, read as `PORT.PART.PART`, to any depth
    (derived from the world as one edge, 2026-12-08).
- **◇** A function may hand back a position (a cursor) that the caller keeps and passes in
  again without looking inside, so walks through hierarchies do not restart at the top.

**◇ A first taxonomy,** incomplete by nature and not yet checked against today's techniques:

| Family | Types | What defines the family |
|---|---|---|
| Sources | camera, the world and its changes, chunk supply, mesh instances | Enters the system from outside |
| Volumes | voxel volume, heightfield | Answers questions about space |
| Primitive sets | quads, boxes, points, triangles | Things to enumerate, then draw or trace |
| Queries | ray query | Asked along a ray, answers with a hit |
| Screen fields | ray start, depth, hit, mask, tile set, colour | Values laid over the screen |

**Splitting.**

- Every type of data may implement its own splitting programs, to provide more specialised
  units of work, as well as ways of executing on split types (owner, 2026-12-21). A type still
  exists as a unit of the library, at a lower level than before (owner, 2026-12-21).
- A group of CPUs may stand in the place of one, a work group: the code running on its members
  is the same, and its input's type becomes the group type. An element of the system splits
  work going in and joins it coming out, converting between the bundled and the unbundled
  forms (owner, 2026-12-21).
- **◇** Splitting and joining are generic parts over any type that states its split; the
  automatic split of work that depends on its own index alone (Kernels of several devices,
  below) stays as a compile option.
- **◇** A split type states, beside splitting and joining, how far a piece reads into its
  neighbours, and which piece answers a query that crosses pieces and what happens when the
  answer lies in another. A world larger than memory is this case, so its difficulty falls on
  the world type's own split and nowhere else.

## Nodes

- A node owns state and exposes callable functions. It has no loop of its own and no executive
  control: it never decides when it runs.
- Its functions may loop. Every loop is bounded and every call finishes in finite time, so
  control returns to the caller.
- **◇** It knows its inputs only as things it can read or call through their types, never which
  component is on the other end.
- **◇** A node states what it needs of each input: always, optionally, or as one of a group of
  alternatives of which at least one must be connected. It can tell which of its inputs are
  connected, never what is on the other end.
- **◇** A component declares itself entirely in data and its own code: adding one that uses
  existing types touches no other file. No other part of the program names a component.

**What a function states.** Each function states what the system needs to drive and fuse it:
its domain (what one call covers); how it reads each input (at its own index, at any index, or
by calling); what it writes (its own state, one value at its own index, a scatter with a
combine such as unique or nearest-wins, or items emitted); whether it is pure; and its device
and API pairs. The list may grow when a technique needs more.

A function states what it reads, its own state included. One that writes its state without
declaring that it reads it sets it from its declared reads alone, and the system relies on that:
it does not run such a function again while those reads are unchanged. The checker shows one
that does read it undeclared.

- **◇** A scatter writes into a grid whose size it states for the frame from a value it reads
  (the output's size the camera data carries: one element per pixel); the API gives every
  index the empty value first and combines what lands. A scatter whose API runs the function several times per call writes nothing
  but scatters; any other scatter may sit beside other writes (owner, 2026-11-30).
- A once-a-frame function has no index: it reads the whole of an input (and may index it by
  a counter of its own, an abstraction compilation removes); "at its own index" stated on
  one is a mismatch of facts (owner, 2026-11-30).

**Work that creates work** (a tile split into smaller tiles) is returned to the caller, which
decides whether to call again.

- **◇** In a graph: the node emits the new work into an output bound back to its input by an
  edge marked `iterated`; that input takes its other edge's value in the first round and the
  value the round before wrote in each round after. The system repeats the functions of the
  cycle (those on a path from the input's readers to the value's writer) as one block until
  the iterated edge carries no items.
- An iterated edge carries a set of items; anything else on one is a type mismatch (owner,
  2026-11-30).
- **◇** A node states, on the write, that the items it emits are work that ends when fed back
  (tiles that shrink to a pixel), apart from items merely emitted. An iterated edge carries
  only such work: from items merely emitted it is a type mismatch, so a node whose output
  type equals an input's (a filter of a set) is never fed back to itself by that alone.
- An iterated edge closes a cycle of the frame: a way back from its reader to its writer
  through edges that are not late or asynchronous. One closing none (the only way back is a
  late or asynchronous edge, or there is none) is a type mismatch; feedback through late or
  asynchronous edges stays valid (owner, 2026-12-02).
- Cycles of iterated edges that share a function are one block, repeated until none of its
  iterated edges carries items; each fed input takes its own edge's value of the round
  before, empty when that round wrote none (owner, 2026-11-30).
- An output of the cycle read after it holds every round's value joined, by the write's own
  combine: emitted items one after the other, a unique scatter each index from the round
  that wrote it, a nearest-wins scatter the nearest over all rounds; one value at its own
  index and state are the last round's (owner, 2026-11-30).
- An iterated edge, and a join after the rounds, need the stored form of what they carry or
  join: the system counts, copies and joins values only through it. Without one it is a type
  mismatch (owner, 2026-12-01).
- **◇** Each round ends (calls are bounded); that the rounds end is the component's to ensure
  (tiles shrink to a pixel).
- Keeping the rounds and their joins on a device that holds the values, with no wait between
  rounds, is an optimisation, made after correctness (owner, 2026-11-30).

## Devices, APIs and kernels

**Topology.**

- A topology states which specific machines and devices are used, how they are connected and
  what data is transferred; it is described through the API (owner, 2026-12-21).
- Its items are units of two kinds, CPUs and GPUs. A CPU unit is one CPU, or a group of CPUs
  standing in its place (a work group, under Splitting in [Edge types](#edge-types)) (owner,
  2026-12-21). **◇** How many cores a unit owns is the program's choice.
- GPU code invoked through draw calls is no breach of the architecture. Where GPU code has a
  domain of control of its own, it runs as a different, very specialised unit of the
  topology, the data bridge to it optimised in compilation. Persistent GPU kernels are not
  relied on everywhere (owner, 2026-12-21).
- **◇** Units on one machine share its memory; units on different machines are linked by the
  network, an edge between them a gate with a real far end. The purposes a machine serves
  (server, client, a farm) are no concepts of the system: they are programs and where their
  parts are placed.

**Devices.**

- Devices are generic. CPUs and GPUs are merely different devices: apart from which APIs each
  supports, the graph treats them all the same, even where that makes unwise things possible.
- The architecture is implemented the exact same way on every device. There is no separate
  architecture for CPUs: a CPU differs from a GPU only in the set of APIs through which the
  graph can use it, and every rule (scheduling, state, growth, emission, crossings, fusion)
  is stated over devices and APIs, never for one kind of device.
- No component holds an opinion about hardware or opens a device; the host maps device slots to
  hardware.
- Edges may cross devices, and so kernels; the cost is known and accepted. **◇** Stored values
  cross devices through their type's stored form.

**APIs.**

- A component has an implementation for each API it supports; an API is supported by some
  devices and not others.
- **◇** An API is a part of the library, like a component or an edge type: it states its facts
  (whether values are its own language's values or words in the device's buffers; whether its
  code can allocate while it runs; whether its code can be compiled together), the device
  slots it reaches on the host, and how to open a back end on one. The core names no API and
  no device; adding an API touches only its own files. Value types of the core itself are
  declared by every API that needs them.
- Some APIs share resources across APIs (CUDA with Vulkan, for example), so nodes of
  different APIs in one kernel can share data.

**Kernels.** The graph has the concept of a kernel: a domain of separate executive control,
such as a coprocessor.

- A kernel lives on one or more specific devices, and every node within it runs on that
  kernel's devices. Nodes carry no device outside their kernel: inside it a node chooses its
  API (how it interfaces with that kernel's hardware) and, when the kernel has several
  devices, which of them it runs on.
- **◇** A graph says which kernel drives which nodes, the compiler places control accordingly,
  and no node knows which kernel drives it.
- Rules may say which features of the graph a kind of kernel offers; a GPU kernel, for one, may
  simply refuse something ("you can't do that here"). **◇** What a kernel offers follows from
  the APIs its devices support, not from naming a kind of device.
- **◇** An open function runs where its caller runs, compiled into it, whatever kernel its node
  is in: its component needs code for the caller's API, and the state it reads reaches the
  caller's device in a form the component itself gives (its layout stays private).
- **◇** A kernel's control runs on its device: consecutive calls on one back end that holds
  words run as one unit with no host step between them. A count the device wrote (items
  emitted) is read there by the calls after it; the checks (an emission outgrowing its room, a
  state needing to grow) are made once at the unit's end, in one wait, and the unit runs again
  from the states it started with (the grown ones moved across by their own code) when one
  fails. A node names the bindings its growth decides on, so they are read with that check.

**Kernels of several devices** (may come later than the rest).

- A node runs on any single one of the kernel's devices, chosen by the node, or is split
  across several (screen tiles, ray batches).
- **◇** A split node runs a share of its calls on each of its devices: a function over a grid
  covers the part the system gives it and writes one value per index of it; the system joins
  the shares through each output's stored form. Only work whose every call depends on its own
  index alone and writes no state splits; open functions run where their callers run, so a
  node of only those splits trivially.

**Devices that cannot allocate while they work** (a GPU).

- A node's state grows by readback: the node's code there says how much room it needs, the
  system reads that back and, when more is needed, gives the node larger room with its old
  contents moved across by the node's own code, then runs the call again. The cost is a wait
  for the device when it checks.
- **◇** Items a function emits there go into room the system gives; when a call emits more
  than that room holds, the system gives more and runs the call again from the node's state
  as it was before the call, so a call that writes state may emit too.
- Every API whose values are words in the device's buffers runs by these two rules, whatever
  its code can do. Whether an API's code can allocate while it runs matters only for an API
  whose values are its own language's (owner, 2026-12-01).
- APIs and nodes may hold state and memory of their own; some APIs rely on such things. A
  node is agnostic to any state changing except that which an edge connecting it to that
  state explicitly describes (owner, 2026-12-01).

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

## Speed

- Whatever is compiled and run, fused or not, should be near or equal to the same thing
  written and compiled natively.
- Speed is reached only by general means. Where general rules fall short of a hand-written
  equivalent, the gap is recorded and closed by a better general rule or compiler.
- No cost from composition while running: no runtime flags in hot paths, no wider records or
  extra passes for those who do not use them.
- A pipeline that is slow because of what was asked of it (a poor structure for its algorithm,
  a costly shading model) is accepted as slow.
- **◇** Hand-written equivalents remain the yardstick where they exist. Differences beyond
  measurement noise are logged, explained or not.
- New hand-written versions are not made by default to check speed: an educated estimate
  (shader alone, known costs, existing yardsticks) that lands in the ballpark is enough; one is
  written only when numbers look clearly off and the cause cannot be found otherwise (owner,
  2026-11-29).
- Performance data is gathered in the background and nothing waits for it. Its format accepts
  new measures and new methods without invalidating old data.

## Correctness and ideal-ness

**The scale.**

- Results are not graded pass or fail. They get a percentage scale of ideal-ness; everything in
  that range is valid, some further from ideal than others. The same scale admits algorithms
  that produce slight artifacts on purpose for gains elsewhere.
- Quality is subjective, but an objective number is wanted, which also guards against quality
  regressions. **◇** It is this scale.
- A score says how many elements are equal and how far off the others are, in the type's own
  measure, so a wrong cell and a distance one rounding step away are told apart. No tolerance
  is fixed (owner, 2026-11-30).
- A score is guarded against getting worse than the last one recorded, with no fixed floors.
  Some techniques and knobs lower quality in exchange for something else; that is a trade and
  is tolerated (owner, 2026-11-30).
  - A check that makes no score where the component has code (a refusal, a failed run) is a
    failure, said with the error. Only what cannot be reached on this machine (a device that
    cannot be opened, or lacks a capability the code declares) leaves it not checked; the
    error says which kind it is where it arises.
- Over random inputs a score is a distribution, not one number: of the inputs fuzzed, how
  often each score occurred. It is recorded and shown for every technique, since it says more
  than a single score; where one number is needed, it is taken from the distribution by
  standard statistical practice (owner, 2026-12-01). **◇** The one number is the median with
  the range from the 5th to the 95th percentile. A new set of scores is judged against the
  recorded distribution by a two-sample rank test (Mann-Whitney), and worse is a finding; a
  technique recorded as exact fails on any score below 100 %; a single score below everything
  recorded is reported with its seed and is no failure by itself. A new set that is better
  by the same test at the same level replaces the recorded distribution, so that a later fall
  back to the old scores is found as worse; the replacement is shown when it happens (owner,
  2026-12-01).
- Testing measures exist to catch compiler bugs that a continuous score could otherwise hide.

**Two levels** (owner, 2026-11-30): nodes are checked during development; a compiled pipeline
is checked at compile time.

**Nodes.**

- Correctness is tested per node, not per graph: each node type has a reference node, and a
  fuzzer or generator compares every component of that type with it (owner, 2026-11-29). The
  node itself is tested against a reference node of the same type, never a whole graph
  (owner, 2026-11-30).
- A node type is what a node takes and gives: its inputs' and outputs' edge types, never its
  port names or its functions' facts, which say how and not what (owner, 2026-11-30).
- Every node type gets a reference, trivial ones too: it states the type's contract,
  symbolically and functionally (owner, 2026-11-30). A component whose type differs from
  every existing one comes with that type's reference node.
- What a component is within its node type (the type's reference, or one compared with it)
  is a value the component itself states. The checks act on that value, never on the
  component's name, and it is not a role (owner, 2026-12-01).
- A node type defines a set of metadata present in every node of that type, describing
  what each one is; whether a node is a reference lives there. The node type describes the
  form of that metadata, and each node has its own value of it (owner, 2026-12-01).
- A node type may have several references, to accommodate different subtypes and policies
  (owner, 2026-12-01).
- A node type is declared as a library part, in one place: its input and output edge
  types and the form of its nodes' metadata (the fields, each with its allowed values).
  The declaration ensures the correctness of what it declares: a component's type is found
  from its ports, and a component whose ports match no declared type, or whose metadata
  does not fit its type's form, is refused with a plain message (owner, 2026-12-01).
- A field that is a subtype lists no values in the type's declaration: its allowed values
  are those the type's references state, so a new value (an effect, a projection) arrives
  with its reference and touches no file of the type (owner, 2026-12-04).
- The checks know two more duties a node may have besides the reference and one compared
  with it: a generator makes sampled values of an edge type, and a probe turns an open
  output into stored values. A type's metadata form says which of its values carry which
  of these meanings; a type may add fields of its own (a subtype, a policy). What only
  probes that a source's output keeps its type's contract is that source type's reference
  (owner, 2026-12-01).
- Corner cases and edge cases are the same thing, and may be the domain of any reference.
  Whatever of a node no reference covers is flagged, so that what has references can be
  tracked; references may be a little behind (owner, 2026-12-01).
- **◇** A node whose type only its own technique has (a discovery round) is checked the same
  way: its reference is the simplest node of that type, and where one round's choices are
  the node's own, what the rounds leave when run to the end is compared. Corner cases such
  a reference cannot state are covered by the technique's stated policy, and by comparing
  the component's other implementations with its CPU one (the owner left the choice open,
  2026-11-30).
- A reference node is trusted through hand-checked tiny worlds with known answers, before
  anything is scored against it (owner, 2026-11-30).
- **◇** Generators make the values of the type's edge types (worlds and their changes, cameras,
  rays, frame sizes) for the input nodes of a graph holding both nodes. A generator is no node
  of any graph: it feeds an input node from outside, reading only other generators' values,
  though it may be compiled and run together with the graph it feeds, on any device (owner,
  2026-12-08 and 2026-12-09). The outputs are compared: stored values element by element,
  open functions by calling both with generated arguments. A component that is lossy
  by design (a top surface filling overhangs, a coarser level of detail) scores lower against
  its type's reference instead of failing someone else's.
- A component whose loss is rounding states, per device, the largest difference it was seen
  at, in rounding steps; a score beyond it, or on a device with no bound stated, fails
  (proposal accepted by the owner, 2026-12-07).
- A component's rounding bound is its own loss given equal inputs, as its component check
  measures it. A graph compared with its reference graph is fed the same camera (the
  reference's) and may differ by at most the largest bound its components state for the
  devices they run on; none stated, it is exact (owner, 2026-12-10, 2026-12-13). **◇** No rule
  says how bounds combine: a component may enlarge what it is fed (a point light's
  inverse-square term enlarges the hit point's rounding without limit at grazing incidence),
  so no stated number bounds a whole graph's distance from the f64 truth.
- A reference may state, beside the contract a component is held to (its own steps, each
  rounded as the component's arithmetic rounds), the truth it approximates (the same worked
  without that rounding); the component's record also says the largest distance from the
  truth, which never fails a check by itself and may not grow (owner, 2026-12-10).
- **◇** A function run once a frame may state that the state it writes only chooses among
  samplings the checks hold equally good (a frame counter choosing a jitter, or the phase of a
  checkerboard): losing an update of it samples a frame otherwise, not worse, so no check
  demands that losing one lower a score. The statement is no free pass: the check runs the
  technique with that state at several values and requires their scores to agree within a
  spread the function states.
- **◇** A contract that leaves freedom (any box holding every cell, a set of faces in any order
  with hidden ones allowed) is judged by what it shows, so the freedoms allowed score fully.
  Likewise a component that gives the same result as another is accepted in its place as an
  alias, for consistency (owner, 2026-11-28).
- A technique states, as a fact, the region of inputs it accepts (a column march exact only
  for level cameras); generators sample inside it and the score names the region. A knob may
  declare its distinct modes, and the check tries each (owner, 2026-11-30), or the reference
  follows the technique's mode: it declares a knob of the same name with those modes and
  computes each (owner, 2026-12-08).
  - **◇** A knob may declare its meaningful range, the lowest and highest value worth
    setting; it is not a clamp: a value outside it is still accepted and nothing is clamped.
  - Every setting of a technique is compared with its reference at the same setting, within
    a bounded test time (owner, 2026-12-10). **◇** The settings checked are those the knob's
    own declaration gives: each of its modes, and for a knob of numbers declared by both
    technique and reference under the same name, each end of its declared range that is not
    its default, the reference fed the same value. Knobs are varied one at a time from the
    defaults (the modes' combinations as above), never as a product of numbers: a component
    gains at most two settings per such knob, each scored under a key of its own naming the
    end. No value inside a range is special (owner, 2026-12-13): a knob has no on/off
    value of its own, and a setting at which a technique does nothing (`grow` 0) is a value
    like any other, the compiler taking the settings as they are and removing whatever they
    leave without effect. On/off exists only as a truly boolean knob, where it is the knob's
    whole content. **◇** A setting leaving out a feature is judged as a
    knob's end is: an output giving its input back is no failure there, the reference at the
    same setting judging it (derived, 2026-12-12; owner, 2026-12-13).
  - A region may take a number from a knob of the node stating it (a tolerance): it names the
    knob, and the test of membership and the generator staying inside receive the knob's
    value, so the region follows the variant; the number written in the node is only the
    knob's default (owner, 2026-12-02).
- A source has nothing to be compared with: its reference only probes that its output keeps
  its type's contract (owner, 2026-11-30). The source's node type declares what checks its
  contract (owner, 2026-12-02).
  - It declares them as node types, by the edge types they take (the source's outputs) and
    give, never by a component's name; the references of those types check it. A
    declared node type that takes something else, or of which the library has no reference,
    is refused with a plain message naming the source's type and the edge types. One
    declaring none has no reference, as any other node type without one.
  - A generator of such a type is checked by them like any other source, since what it gives
    feeds every other check.
- A casting algorithm determines its own corner-case policy (a ray starting on a face shared
  by two cells, a graze, a tie), and that policy dictates how it handles such situations. The
  reference emulates the policy of the technique it checks, so future techniques with other
  policies are each verified against their own. This is no change of architecture (owner,
  2026-11-30).
  - A technique states its policy, and the reference implements every policy stated: the
    reference of a node type declares each corner case it can decide as a knob with named
    modes; a technique states, as a fact of its own, the mode it keeps for each case (per
    API where its implementations differ); the check sets the reference's knobs to what
    the technique states and compares. A case a technique does not state is checked under
    the reference's default and scores as measured (proposal accepted by the owner,
    2026-12-01).
  - A policy may leave a case free ("any of the tied"): the reference then gives every
    answer the case allows, and a result that is one of them scores equal. The score names
    the cases left free; a technique that wants the case decided pays for it and states
    the decided mode (proposal accepted by the owner, 2026-12-01). The reference gives them
    by a rank, a knob it declares: with the case free it answers, of each element, the one
    of that rank among the distinct answers allowed. The check runs ranks 0, 1, 2, ... until
    one gives no answer that is new for any element; the union is the answers allowed. A
    reference with a case that can be left free declares its rank and the most answers it
    gives of an element, else it is refused naming its node type; one still giving new
    answers past that many is refused, saying so. It stays a node of the same type, its
    outputs no sets (owner, 2026-12-02).
  - How a scatter's combine decides a tie is a fact of the API that implements the
    combine (the first value, or any), stated by the API; a component scattering through
    it inherits that for the case, and the check reads it from the API the component is
    placed on (proposal accepted by the owner, 2026-12-01).

**Pipelines.**

- A compiled pipeline is checked as a black box, by its ends only. The check never reaches
  into the graph: it would have to understand arbitrary structures, which is unreasonable
  (owner, 2026-11-30).
- A technique is often several nodes in a graph. The graph represents many different forms,
  and they are not checked against a set of known forms: a graph is checked for following the
  rules enough to compile, and what it does after that is anyone's bet (owner, 2026-11-30).
- A pipeline's ideal-ness is measured against the results of a reference renderer that is
  guaranteed correct, together with a few judgements of speed, timing and consistency against
  a model of the speed, timing and consistency requested.
- The reference renderer is a graph like any other, made of CPU scalar reference components,
  trusted through tests on small worlds with known answers.
- A pipeline is checked at its graph's output nodes; the post effects the program runs after
  it are no part of that check, each being checked against its own reference (owner,
  2026-12-09, replacing the reference graph stating a pipeline's post-processing of
  2026-12-01). The reference renderer stays the plain one; a pipeline that differs from it
  everywhere scores low, as measured (owner, 2026-12-01). Checking a graph never includes post
  effects and states no bound for a chain of them: a post effect may enlarge what the graph's
  stated loss allows, a cost accepted and left to be judged; no reference graph is named for a
  pipeline for their sake. A test of a whole system, a graph with post effects run on its
  outputs, may be described by the user, as a kind of its own that is not the checking of a
  graph (owner, 2026-12-09).
- **◇** Which reference graph a graph is checked against is found by declared facts, never by
  name: among the reference graphs with its ends, those holding a reference of each of its
  techniques for which some such graph holds one, and of these the one adding the fewest nodes
  that are the reference of none of its nodes (where its techniques have no reference graph of
  their own, the plain one). None, or several, is an error naming the graph and the
  candidates, never a silent choice.
- The check sets the reference renderer to the corner-case policy the pipeline's techniques
  state: for each case on whose mode the pipeline's nodes that state one agree, every knob
  of that case the reference graph's nodes declare is set to that mode. Where they disagree
  the reference's default stays, and the result says so; the result names the modes set.
  Only declared facts are read, by the case's name: the check still reaches into neither
  graph (proposal accepted by the owner, 2026-12-02).
- The same inputs for both are the pipeline's input nodes: the check feeds the pipeline and
  the reference renderer through them and never reaches into the graph. The check can be
  turned off, since running the slow reference renderer slows a switch of pipelines (owner,
  2026-11-30).
- What is requested is set at run time by what the user asks of the software: "60 fps", say,
  which naturally means perfect consistency, one frame exactly every 16.666... ms.
- These judgements are made per circumstance. Renderers perform differently in different
  circumstances, and judging one once is not a fair test.
- Not every graph can be verified by enumeration: graphs are sampled.

## Validity and failure

- A **valid graph** is one that can compile and run without errors, whether or not it produces
  the intended image. Every valid graph must execute.
- Any graph that can be compiled is valid, which means: every input demanding a value is
  given one of the correct type (owner, 2026-11-30). **◇** A refusal because the system has
  not built something yet is therefore a gap in the system, listed and lifted; it is never a
  property of the graph.
- Not every input of a node need be connected: some are optional, and some are alternative
  interfaces. A graph is valid only if every node has the inputs it needs.
- A node that cannot support a connection makes the graph invalid, with the reason shown.
- A feature of the graph that a node's kernel does not offer makes the graph invalid.
- A connection may be invalid for a technical reason (a component whose state cannot be
  moved to where its function is asked to run, for one). The refusal says plainly that the
  action is invalid and states the technical reason; no message misleads about why (owner,
  2026-12-01).
- Late edges whose open functions call each other in a cycle are a self-reference error:
  each call around the cycle asks for a frame further back, without end. It is an error of
  its own kind, not a type mismatch (owner, 2026-12-01).
- **◇** The only reasons for invalidity: mismatched types, a node missing an input it needs,
  no implementation for a node's kernel devices and API, a feature its kernel does not offer,
  a cycle with no timing to break it, a self-reference, and a generator as a node. A component cannot
  refuse a named partner, a pairing, a position or a count.
- A graph naming a generator as one of its nodes is invalid, by the generator's meaning alone:
  the refusal names the node and says it belongs outside the graph, feeding an input node
  (owner, 2026-12-08).
- Failure is defined behaviour: a build that errors, a device limit or a crash is shown, and the
  program lives on.
- A node may refuse an input outside the region it states, while running: the refusal is a
  failure like any other, shown with the node and its reason, and reads the same from every
  API (owner, 2026-11-30).
- A failed program stays failed until it is compiled anew (its state may be half-written);
  restarting it is offered (owner, 2026-11-30).

## Gates and isolation

- A **gate** can sit on any edge whose value is bytes, in one place or several. What crosses
  is serialized, and latency, bandwidth and loss act on the bytes as over a real network;
  serialization cost is part of the simulation.
  - A gate sends bytes, and a value is bytes only in its type's stored form (an open
    function's being the state it runs over, below). A gate on a value with none is a type
    mismatch (owner, 2026-12-01).
- An edge carrying an open function is gated like any other: what crosses is the state the
  function runs over (the words of its node and of every node it calls), rebuilt on the far
  side, where the function then runs over it (owner, 2026-11-30). A stored value such a
  function reads is part of that state: its stored words cross beside the nodes' words
  (owner, 2026-12-01).
- Network emulation goes through the network stack itself, to emulate fully what networking is
  like: a local server and a local client actually run on the machine and talk over real
  connections, on any platform, not one operating system's stack in particular. **◇** Latency,
  bandwidth and loss are applied by a relay of the bench's own between them, which needs no
  administrator rights.
- There are no per-type safeguards against what loss does. Renderers need not share a server
  side.
- A gate is, for all intents and purposes, a network with a loss emulator on it: everything
  sent through is really serialized, sent to itself through a local server and a local
  client, and deserialized, by standard network programming. A lost piece leaves a hole of
  zeros; a type's encoding and decoding may do what they please, but must work with those
  zeros (owner, 2026-11-30). **◇** A knob of the gate chooses resending instead (the piece
  arrives late, as over a reliable connection); further knobs (jitter, reordering) are added
  as wanted.
- A gate keeps its edge's timing: an in-frame edge waits for what crosses, so the gate's
  latency is added to the frame; an asynchronous edge does not wait. Where possible, something
  that would normally be in frame can be forced asynchronous, as an option (owner,
  2026-11-30).
- A gate's waits cannot be known in advance, so a gate needs an asynchronous input itself: a
  gate and the node it gives values to are together simply an asynchronous node with an
  asynchronous input (owner, 2026-12-02). So values a caller sets on an input led through a
  gate to an asynchronous edge wait their turn as they would ungated: each arrives once, in
  order, as many waiting as the edge's knob lets.
- A renderer is isolated by a worker process or by a thread. Both remain choices: a process
  survives any crash and costs a copy of the world and frame transfers; a thread shares memory,
  and a hard crash takes everything.
- A worker that hangs is not timed out by the system (a frame may take any time); a limit, if
  wanted, is the user's setting, never a number built in (owner, 2026-11-30).

## Features

- Features (lighting, textures, meshes, levels of detail, transparency, animation, world
  edits, debug views, HDR (a headroom above none, requested like any feature) and later ones)
  need not be universal. Post effects are no feature of a renderer (owner, 2026-12-09): they
  are library components the program runs after its graph (see [The graph](#the-graph), the
  boundary), and they keep being supported as such.
- The set of features is in effect constant: the whole set supported now keeps being
  supported (the list above, with animated non-voxel instances integrated with the world,
  lighting integrated with meshes, and transparent meshes and voxels among them), and most
  likely no more will be added.
- Animation of meshes, lighting integrated with meshes, transparent meshes and transparent
  voxels (transparent: conducting some amount of light, not necessarily all), the emulation
  of refraction, and every other particular effect of light are each a feature (owner,
  2026-11-30). So are bloom, the emulation of light's interaction with fluids (haze and fog,
  the cyan tint under water) and every other interaction of light with a surface (owner,
  2026-12-01).
- Textures are a feature and one the bench cannot be without: every block must be able to
  have a texture, a picture on its faces in place of one flat colour (owner, 2026-12-07).
  Textures are two layers (owner, 2026-12-07): one texture map per world, a single picture
  loaded once from an embedded file or generated, is a value of the world's materials part;
  a block type's description holds, per face, ids into the map and, as a feature, the
  coordinates of the face's corners in it (owner, 2026-12-08), and a shader reads a texture
  only through that mapping. A face stating no coordinates is the unit square over its
  picture, its corners at 0,0 1,0 1,1 and 0,1. Mip levels are levels of the map. Whether the map
  is virtual (only the parts in use held) is decided by a measurement.
  Textures are data as well as images (owner, 2026-12-08): a texture of the map may describe a
  property of a material (the share of light it lets through) as well as an image mapped on a
  block's face, and no separate list per material holds such a property.
  Every mesh states coordinates into the same map for each corner of its triangles, never
  optional (owner, 2026-12-08). Textures on meshes are a feature of their own (owner,
  2026-12-07): the coordinates are a part of the triangles type held only with that feature;
  the meshes made from blocks take them from the block type's face mapping. So a hit, on a
  block or on a mesh, always has a place in the texture map.
  Textures requested are met wherever the graph can do them (owner, 2026-12-08): a world
  stating no textures does not lack them but counts as one whose every texture is its
  material's plain colour, and is rendered with plain colours. Only a graph that cannot do
  textures makes the request invalid.
- While the foundation is built, the mechanism of features is built and proven (lighting
  first) with one mesh path; the other features arrive in scaling, as additions of features.
  The exception is a feature whose later addition would leave technical debt: where the debt
  can only be avoided by supporting it now, it is supported now (owner, 2026-12-01).
- A feature is supported either by nodes of its own or within nodes (owner, 2026-11-30).
- What a pipeline supports is declared for that graph, including its devices and node
  configuration. It is never asked for what it lacks, and reports name what was left out.
- An unused feature is not built, bound or branched on.
- Not every graph supports every feature. A graph's supported set is determined from the graph
  at compile time, never stated by the user. **◇** It is worked out from what its nodes each
  declare about themselves.
- Support is inferred from the graph itself: the set can be traced through the graph, held
  in the types of its edges. Two outputs of one graph may hold different sets (owner,
  2026-11-30); since the features are owned by the view, each is then fed from a view input
  of its own.
- Nothing is made twice for a feature (owner, 2026-12-07, replacing the copies of
  2026-12-01): a feature wanted both ways in one graph is two view inputs, and what follows
  each is nodes of its own, written in the graph. The compiler copies no node for it, so no
  node is refused for holding state.
- Features are requested by one mechanism, the one everything else is set by: knobs, never a
  mechanism of their own (owner, 2026-12-07). The features requested are owned by the view
  (stated by the owner as probable): they are stated with the view, and the view's edge
  carries them from there to every node that needs to know something about the view, and to
  everything in the editor that needs to know which features are requested.
  - A knob may need recompilation, a different kind of knob and no less a knob (owner,
    2026-12-08): changing it is complete only once every node whose code it changes is
    recompiled. A feature supported or requested is such a knob, boolean in most cases
    rather than generic (owner, 2026-12-08).
  - The view's knobs for the colour leaving the renderer (white point, headroom, precision):
    see [The graph](#the-graph), the boundary.
- Support is a rule of every edge (owner, 2026-12-07, as one possible design; adopted; worded
  since 2026-12-13 by the rule of 2026-12-12 below): what an output's value uses follows from
  what its node was requested through its view; the input on the other side of the edge asks
  for support, and an edge at which a feature asked for is not supported makes the graph
  invalid, the reason at that edge. The same holds at every interface (a graph's inputs and
  outputs, a gate, what the editor feeds and takes). No port carries a list of features.
- Nothing by silence (owner, 2026-12-07; worded since 2026-12-13 by the rule of 2026-12-12):
  the type of an edge declares, in one place, the kinds of information its values carry, and
  every feature states the kinds it concerns, so whether support is asked at an edge is
  decided for every feature and every edge. Nothing is supported, or unsupported, by silence.
- So a request is no rule of its own: the features requested are what the view fed to the
  graph uses, and the graph's view input must support them, by the rule of every edge
  (owner, 2026-12-07). **◇** What a graph's input supports follows from the inputs of the
  nodes it feeds.
- Support is asked by the edge (owner, 2026-12-12): an output is asked to support a feature
  only when the input on the other side of the edge asks for that support, and an input asks
  for the features requested of it that concern a kind of information its type carries. A graph
  whose output is asked a feature it does not support is refused before compilation, the reason
  naming the output and the edge into the reader at which support is lost. **◇** An edge type
  declares, once and knowing no node, the kinds of information its values carry; a feature
  states the kinds of information it concerns (lighting concerns colour). At a graph's output,
  which has no input on the other side, what shows or takes it asks, as any input does; an
  output nobody asks is asked nothing. Nothing is stated per port.
- What the words mean (owner, 2026-12-07, the words settled the same day). A *feature* is something
  a renderer takes as input and makes use of, or an effect it can be asked for: texturing; lighting
  (the world's lighting part read: the interaction of light with surfaces, the positions of lights,
  or both); rendering voxels at all, a feature whose support is definitional; shadows and ambient
  occlusion, effects with no input of their own. There is a list of them. The *type* of an edge
  names the category of information flowing through it, and is the abstraction the user sees. A
  *part* is one of the sub-types of information within a type. A *form* is the low-level interface
  or data type by which a type's information is sent between two nodes; one type can have several (a
  stored form is one). A feature is *requested* (the request starts at the view), *supported*
  (stated per port) and *used* (what a value holds).
- Every port, input and output alike, states two things: the set of features it supports,
  and, for each feature it needs, the forms it has code for, in descending order of
  preference (owner, 2026-12-07). The order is of the ways of sending one feature, never of
  the features. A node asks for the features it needs and cannot make one up; its order says
  how it is fed, or gives, most efficiently.
- A node knows nothing of conversion (owner, 2026-12-07): the reader says which forms it
  supports, the writer which it gives, and matching them is the compiler's work. The code
  that adapts one form to another is a converter, inserted by the compiler; converters
  are a library of their own and never part of a node, and what a port supports as seen
  from outside is what it states together with what the library can convert to it.
- The compiler chooses each edge's connection at compile time from these statements (owner,
  2026-12-07). The choice is plain except where reader and writer rank differently; there
  the costs given with the statements (what a conversion between two forms costs)
  decide for the fastest, and where a cost is missing for want of measurement the choice is
  a guess.
- The choice is a property of the edge, and the user may override it on the edge; doing so
  does not lower the level of the graph (owner, 2026-12-07).
- Conversion is measured work (owner, 2026-12-07): an edge is an entity of the heat map like
  a node, and benchmarks take what its conversion costs into account.
- So the user chooses the world and configures the view, and needs no more (owner,
  2026-12-07). A graph is agnostic to both for as long as the world and the view requested
  do not break its validity, which is known before anything runs. The editor uses that
  knowledge to offer the features the user may request, and the viewer needs no mechanism of
  its own for it.
- Every refusal that can be known without making code is given before any code is made, all
  of them together, none hiding another. What only making the code can find (a backend's
  failure to build it, a mark read from the built code) is compilation's own failure and no
  validity check of the graph (owner, 2026-12-13).
- A world able to give more than the view requests is no misfit: validity is judged against
  what is requested (owner, 2026-12-07).
- One rule for every world (owner, 2026-12-07): the world states the features it uses, the
  request defaults to all of them, and validity is judged against the request. A world
  using transparency fed to a graph without it is invalid until the user turns transparency
  off, and the report names what was left out.
- Stored forms that are types of their own today (an octree, a grid) stay separate types;
  they are not merged into forms of one type now (owner, 2026-12-07).
- The first feature built is lighting (lit or unlit). A node declares a feature as a fact on
  the functions and outputs that exist only with it (proposal accepted by the owner,
  2026-11-30).
  - A port that reads a part only with a feature, where its providers give that part on
    demand, declares that feature as well, as a port existing only with it does (owner,
    2026-12-09).

## The editor

- The editor always follows the architecture: it has no mechanism of its own, and where the
  architecture changes the editor changes with it (owner, 2026-12-07).
- The graph is the document. Editing is always allowed; diagnostics sit on the node or edge at
  fault, with the reason. A choice that cannot work says why.
- The editor owns everything beyond the graph's boundary: what feeds each input node and where
  each output node's value goes.
- Knobs and API are on the node, devices on its kernel; changes apply live where they can.
- **◇** A knob changed live remakes its node from its knobs (its state starts over, as at the
  first frame) and rebuilds only code that holds knob values. The core states which input nodes
  fill a state that started over (so does a restart); the program around it (a feeder, the
  editor) gives those their first value again by its first-frame path: the core cannot make a
  whole world from a list of changes.
- Views show how a pipeline is running, per pixel and per situation.
- A concise text form of graphs, convertible to and from the canvas, may be added.
- The editor has full Rust editing: what it edits is a program's Rust source, and existing
  libraries are used for it rather than reinventing them (owner, 2026-12-22).

## Keeping to this document

- **◇** Only the owner changes these rules or grants an exception. Anything in the code that
  differs is recorded as a violation, never reclassified as "by design". An open question stays
  open until the owner answers it.
- Where a question to the owner makes the vision clearer, the answer may be added to this
  document without asking. Removing or weakening anything in it is asked first.
- **◇** Binding tests, run with every change:
  - adding a component of existing types touches only its own files;
  - adding a new type of node or edge touches only it and the components using it;
  - the build fails if code outside a component names it; a component names, besides its
    own files, the module of each of its ports' edge types and that of its node type, for code
    several components of that type share (owner, 2026-12-08);
  - with fusion off, sampled valid graphs run, and their fused outputs' ideal-ness is
    measured.
- They judge code: what a part's code refers to (paths, items, identifiers). Texts shown to
  people (a type's sentence, hints, labels) and comments are outside them.
- **◇** Progress is never counted by cases made to work.

## Open questions

- How the API exposes data types (owner, 2026-12-21: to be discussed).
- How a topology is written through the API, and how much placement the system proposes.
- How the editor shows and edits a structure built by a Rust program (a loop in Rust cannot be
  edited as boxes).

- Worlds larger than memory (in scope, owner 2026-12-13): how a world arrives in pieces, what
  a renderer may assume of the part it does not hold, and how much of the relation between a
  server holding the world and the clients viewing it the architecture describes.
- The form of the world's lighting part: the kinds of light in its list beside direction
  lights (point and area lights, for one).
