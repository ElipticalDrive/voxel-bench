## Edge types

A new edge type is defined when there is a **class of data structures an algorithm requires to
work at all**, and keeping it as that algorithm's own state would break the generic rules.
Otherwise the data structure stays the node's state.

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
- An edge type supplies its own generators (owner, 2026-12-23), declared with it beside its
  stored form and comparison: their code stands in the type's own directory, and the type lists
  them, for each part a reader may read its reference generator first. How a check uses them,
  [component-checks.md](component-checks.md) says.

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
- **◇** A query that only makes a data structure faster (is this whole cube empty?) is an optional
  function of its type, with a default; the consumer's code is chosen at compile time from what
  its input offers. It is not a type of its own.
- An edge type may state a capability function that not every provider gives. A consumer
  states that it requires it; a structure binding it to a provider without it, and without an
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
    stored forms name, so a program hands each structure (and the chain of post effects) the one
    value it holds, the frame's number in the view among its parts.
  - A port read with a part by one reader and without it by another gives one value, with
    the part; the reader that does not read it ignores it. Nothing is computed twice and
    no node is made twice for it (proposal accepted by the owner, 2026-12-01).
  - A part may name the parts of the same value it is computed from (a hit's place on the
    face, from its orientation); asking it asks them too, on every edge that holds it, so
    whoever asks it gets a right one (accepted by the owner, 2026-12-07).
  - **◇** A type may give, once, the parts that follow from what each of its values holds
    (where a ray leaves the cell it hit, from the cell and the ray); such a part is computed
    only where a reader reads it, and a node whose values differ states them itself
    (2026-12-24).
  - **◇** A type may hold its parts as members, each a value of its own with its own stored
    form: a node reading a part is given that member alone, and a member no node reads is
    neither fed, stored nor bound (derived from the world as one edge, 2026-12-08).
  - **◇** A part may itself have parts, by the same rule: a member may be a type with parts
    given on demand or with members of its own, read as `PORT.PART.PART`, to any depth
    (derived from the world as one edge, 2026-12-08).
- **◇** A function may hand back a position (a cursor) that the caller keeps and passes in
  again without looking inside, so walks through hierarchies do not restart at the top.
- What crosses an edge has an identity: which data it refers to (owner, 2026-12-24). It is a line
  of descent: the most recent place, going backwards, where the data was split into copies, what
  that was split from in turn, and so on back to where it entered.
  - What is too coarse for another edge type to own it (a world, a view) has no identity. A type
    of named members has none, its members have, and a member may hold members itself.
  - Two walks over one storage give the same data. Two storages of one world are two copies of it:
    nothing guarantees them the same.
  - **◇** Which inputs the data of an output comes from is stated once per node type, never by a
    component; an output of a type with one input needs no statement.
  - **◇** An output passes identity on where a function writing it reads one of the inputs its data
    is of and does not itself write state; else its node begins a new one, the same for all its
    outputs that do. So a walk keeping a table and still asking its storage passes identity on,
    and one keeping its own copy begins one.
  - What is shown where different identities meet in a node: [Validity and
    failure](validity-and-failure.md).

- The placements of repeated meshes are an edge type of their own, an instance buffer (owner,
  2026-12-23). **◇** It places copies of one mesh; several meshes are several pairs of mesh
  and buffer. It is an optional input of the techniques that support it and needs no feature;
  without it a mesh stands once, in place. The two-level form (one search tree per mesh,
  placed per copy) is the same input: the list of copies.

**◇ A first taxonomy,** incomplete by nature and not yet checked against today's techniques:

| Family | Types | What defines the family |
|---|---|---|
| Sources | camera, the world and its changes, chunk supply, instance buffer | Enters the system from outside |
| Volumes | voxel volume, heightfield | Answers questions about space |
| Primitive sets | quads, boxes, points, triangles | Things to enumerate, then draw or trace |
| Queries | ray query | Asked along a ray, answers with a hit |
| Screen fields | ray start, depth, hit, mask, tile set, colour | Values laid over the screen |

**Splitting.**

- An edge type controls the algorithms that split its data (owner, 2026-12-23) and may have
  several (owner, 2026-12-24): splitting programs of its own, to provide more specialised
  units of work, as well as ways of executing on split types (owner, 2026-12-21). A type still
  exists as a unit of the library, at a lower level than before (owner, 2026-12-21).
- A group of CPUs may stand in the place of one, a work group: the code running on its members
  is the same, and its input's type becomes the group type. An element of the system splits
  work going in and joins it coming out, converting between the bundled and the unbundled
  forms (owner, 2026-12-21).
- Whatever defines a type also defines its split. The split type is a type of its own, not the
  type that was split: splitting gives a bundle of values of the split type, and the bundle is
  joined back by the opposite of the function that split it, which the bundle carries with it
  and which the user may override (owner, 2026-12-22).
- A node over a grid with no input in pieces (primary rays, sized by the view) may stand on a
  work group too: its own grid's size gives the pieces, by the split its output's type states,
  the same rule as for a node with an input in pieces. Where that type states no split, it is
  refused, naming the type (owner, 2026-12-23).
- A grid written by a scatter on a work group is written whole by each member and joined by
  the scatter's own combine, where that combine does not depend on the order of what lands; an
  ordered one is refused, naming it (owner, 2026-12-23).
- **◇** Rounds, the members of a work group and the devices a node is split across share that
  join: one join per combine, through the stored form, whatever the grids come from; of a
  nearest-wins scatter by the keys each hands, of equally near values the earlier grid's. A grid
  whose extent is read in pieces is refused by name (each member must size the same grid).
- **◇** Splitting and joining are generic parts over any type that states its split; the
  automatic split of work that depends on its own index alone (Kernels of several devices,
  below) stays as a compile option.
- **◇** A split type states, beside splitting and joining, how far a piece reads into its
  neighbours, and which piece answers a query that crosses pieces and what happens when the
  answer lies in another. A world larger than memory is this case: its pieces and the queries
  crossing them are the world type's own split's, and a part that is absent is answered for by
  what supplies the world ([Loading a world in parts](world-loading.md)).

**Serialization.**

- An edge type provides its own ways of turning its data into a raw stream and back, the
  handling of missing pieces included, since it alone knows the data. There may be any number of
  ways, chosen by a knob whose values are the set of them; a way may have parameters, which are
  knobs too (owner, 2026-12-26).
- A generic node takes any edge whose type provides a way, calls it, and shows that way's knobs
  as its own (owner, 2026-12-26). **◇** The node still knows nothing outside itself: it relies on
  the type's interface alone, as a split does.
- **◇** A stream is bytes, so the program names the type to read back. The stream begins with its
  type, its way and the way's parameters; one beginning with others than those asked for is a
  failure.
- **◇** The one stored form by which values cross devices stays. It is the way every stored type
  has without stating more, and the one a gate uses ([Gates](gates-and-isolation.md)).
