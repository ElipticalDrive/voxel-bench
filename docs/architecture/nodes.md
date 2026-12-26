## Nodes

- A node owns state and exposes callable functions. It has no loop of its own and no executive
  control: it never decides when it runs.
- Any function of a node may write the node's state, several of them too. How they keep out of
  each other's way is the node's own plan; a node failing at it is incorrect, its author's
  error and no matter of its contract (owner, 2026-12-25).
- A node states the default value of each of its knobs: any value, not necessarily off
  (owner, 2026-12-23). One stated without a default has the global one, 0, and a warning says
  so (owner, 2026-12-24).
- Whatever could be tuned is a knob or is derived, never a number fixed in code, in
  components too; the fixed numbers of a component's own layout may stay, each named with why.
  A knob whose nature is logarithmic is logarithmic (owner, 2026-12-23): its range is walked
  evenly in ratio, its value still the plain number. A knob working in steps states the
  step's size in its own natural unit (1: whole numbers); the system takes a value to the
  nearest step in one place, before any code reads it, compiled or set live alike, and refuses
  nothing for lying between steps; a value outside its range is still accepted (owner,
  2026-12-10, 2026-12-23).
- Its functions may loop. Every loop is bounded and every call finishes in finite time, so
  control returns to the caller.
- **◇** It knows its inputs only as things it can read or call through their types, never which
  component is on the other end.
- A node expects good data and is faithful to what it is given: apart from the region it states
  ([Validity and failure](validity-and-failure.md)), it neither doubts nor repairs its inputs
  (owner, 2026-12-26).
- **◇** A node states what it needs of each input: always, optionally, or as one of a group of
  alternatives of which at least one must be connected. It can tell which of its inputs are
  connected, never what is on the other end.
- **◇** A component declares itself entirely in data and its own code: adding one that uses
  existing types touches no other file. No other part of the program names a component.

**What a function states.** Each function states what the system needs to drive and fuse it:
its domain (what one call covers); how it reads each input (at its own index, at any index, or
by calling); what it writes (its own state, one value at its own index, a whole grid of a stated
size by one call, a scatter with a combine such as unique, nearest-wins or the one its element's
type states, or items emitted);
whether it is pure; its device and API pairs; and how many of its calls run as one band. The
list may grow when a technique needs more.
**◇** A function is pure unless it states otherwise.

A function states what it reads, its own state included. One that writes its state without
declaring that it reads it sets it from its declared reads alone, and the system relies on that:
while those reads are unchanged it need not run such a function again, and does not where the
feature of not doing unchanged work again is requested ([Features](features.md)). The checker
shows one that does read it undeclared.

An empty change changes nothing, so with that feature a pure function folding changes into its
state is not run when every change it reads is empty and its other reads are as at its last run.
One that has to run regardless states itself not pure, or reads something that moves (owner,
2026-12-24).

- **◇** Each output of a component is written by exactly one of its functions; a component
  stating none or two for an output is refused by the output's name.
- A function may state that its calls run in bands: one band is a whole group of a GPU's
  threads, sharing room and waiting for each other (owner, 2026-12-23). The name "work group"
  stays the group of CPU units.
- **◇** A band is consecutive calls in the domain's order (items in order, a grid row by row),
  sharing room its component's code declares; one call alone by default. A band is over items
  or a grid and reads nothing at its own index; it is at most the largest band each API it has
  code for runs, and its node's own code runs it.
  A writer in bands is never fused into its reader, and a node in bands is never split or put
  on a work group. Each refusal names the function and why.
- **◇** A scatter writes into a grid whose size it states for the frame from a value it reads
  (the output's size the camera data carries: one element per pixel) or from its own knobs
  (owner, 2026-12-25); the API gives every
  index the empty value first and combines what lands. A scatter whose API runs the function several times per call writes nothing
  but scatters; any other scatter may sit beside other writes (owner, 2026-11-30).
- **◇** A scatter may combine as its element's type states. The type states its combine once,
  naming no API: the combine's name, whether the order values land in changes the result, whether
  it works word by word (two elements combine word with word, each pair by the named combine of
  one word), and the element an index nothing lands on holds. Each API's extension holds the combine's code
  under that name; a node scattering so in an API whose extension lacks it is refused, naming
  the type and the API. The rounds join such a scatter by the same combine, earlier rounds first,
  on the host or on the device holding it. An API landing values in any order (WGSL's atomics)
  refuses an ordered combine by name, and its results differ from another order's only by
  the rounding of the combine; a check of one bounds that, asking no bit equality.
  One more combine is one statement in a type and one entry in each API's extension.
  **◇** An API refuses by name a stated combine it cannot land: WGSL lands one word at a time
  (an element of several words only where its combine works word by word, each word by the code
  of the one-word combine), every grid starting at zero, so a combine of a wider element that is
  not word by word, or with a non-zero empty element, is refused there.
- A once-a-frame function has no index: it reads the whole of an input (and may index it by
  a counter of its own, an abstraction compilation removes); "at its own index" stated on
  one is a mismatch of facts (owner, 2026-11-30).

**Work that creates work** (a tile split into smaller tiles) is returned to the caller, which
decides whether to call again.

- **◇** In a structure: the node emits the new work into an output bound back to its input by an
  edge marked `iterated`. That input states another input of its node it starts as: it holds
  that one's value in the first round, and the value the round before wrote in each round
  after. The system repeats the functions of the cycle (those on a path from the input's
  readers to the value's writer) as one block until the iterated edge carries no items.
- **◇** A node states, on the write, that the items it emits are work that ends when fed back
  (tiles that shrink to a pixel), apart from items merely emitted. An iterated edge carries
  only such work: from items merely emitted it is a type mismatch, so a node whose output
  type equals an input's (a filter of a set) is never fed back to itself by that alone
  (owner, 2026-11-30: an iterated edge
  carries a set of items; anything else on one is a type mismatch).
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
