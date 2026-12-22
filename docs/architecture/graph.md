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
  description, as the lines between nodes are ([Philosophy](philosophy.md), boundaries are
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
  types](edge-types.md)), so every colour written is in it and no component makes it so itself. A precedent is scRGB's 16-bit form (linear and signed, 1.0 at 8192:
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
    recompiled (see [Features](features.md) on such knobs).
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
- *Iterated*: see work that creates work, under [Nodes](nodes.md).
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
