### Node types and references

- Correctness is tested per node, not per structure: each node type has a reference node, and a
  fuzzer or generator compares every component of that type with it (owner, 2026-11-29 and
  2026-11-30).
- A node type is what a node takes and gives, as a function's signature is: its inputs and
  outputs, each named and of an edge type (owner, 2026-12-24). Its functions' facts are no
  part of it: they say how and not what (owner, 2026-11-30). **◇** Every component of the type
  uses the type's names, so any of them stands in another's place with nothing rewired.
- The type's contract names every input any component of it can have, and says of each which of
  four kinds it is (owner, 2026-12-25): in every component and needed by all; in every component
  and needed by some; in some components and needed by all that have it; in some components and
  needed by some of those. A list input is of one of the four kinds as a whole; it is connected
  where it has a member. Each component states which of these inputs it has and which of them
  it needs. **◇** A component whose statement does not fit the type's is refused by the input's
  name, and so is a structure leaving an input unconnected that its component needs.
  **◇** An output is named by the type in the same way, as given by every component or by some
  (what a technique hands on to itself, say). One given by some is compared with nothing unless
  a reference of the type gives it, and the check says so; a structure reading an output its
  component lacks is refused by the output's name.
- An input a component does not need adds something used where it is connected and never makes
  another node type; it need not belong to a feature. Where a component lacks an optional input the
  structure connects, the input is not given to it, which is never a refusal, whatever the
  references of the type take. The structure still holds the edge, and so do its source and
  what is saved: another component of the type that has the input, put in its place, reads it
  again with nothing rewired. Meanwhile the edge costs nothing (a node only it reads does not
  run), and the compiled structure and the editor say that it stands unread, as information and
  not as a fault (owner, 2026-12-24).
- Every node type gets a reference, trivial ones too: it states the type's contract,
  symbolically and functionally (owner, 2026-11-30). A component whose type differs from
  every existing one comes with that type's reference node. A new node type is made only
  where no existing one covers the job: no two types are redundant (owner, 2026-12-23).
- What a component is within its node type (the type's reference, or one compared with it)
  is a value the component itself states. The checks act on that value, never on the
  component's name (owner, 2026-12-01).
- A node type defines a set of metadata present in every node of that type, describing
  what each one is; whether a node is a reference lives there. The node type describes the
  form of that metadata, and each node has its own value of it (owner, 2026-12-01).
- A node type may have several references, to accommodate different subtypes and policies
  (owner, 2026-12-01).
- A node type is declared as a library part, in one place: its named inputs and outputs
  with their edge types, and the form of its nodes' metadata (the fields, each with its allowed values).
  The declaration ensures the correctness of what it declares: **◇** a component
  states its type and takes its ports from it; a component whose code does not fit that type, or whose metadata
  does not fit its type's form, is refused with a plain message (owner, 2026-12-01).
- A field that is a subtype lists no values in the type's declaration: its allowed values
  are those the type's references state, so a new value (an effect, a projection) arrives
  with its reference and touches no file of the type (owner, 2026-12-04).
- The checks know two more duties a node may have besides the reference and one compared
  with it: a generator makes sampled values of an edge type, and a probe turns an open
  output into stored values. A type's metadata form says which of its values carry which
  of these meanings; a type may add fields of its own (a subtype, a policy) (owner,
  2026-12-01). A source's reference: below.
- Corner cases and edge cases are the same thing, and may be the domain of any reference.
  Whatever of a node no reference covers is flagged, so that what has references can be
  tracked; references may be a little behind (owner, 2026-12-01). How:
  [Corner cases](corner-cases.md).
- **◇** A node whose type only its own technique has (a discovery round) is checked the same
  way: its reference is the simplest node of that type, and where one round's choices are
  the node's own, what the rounds leave when run to the end is compared. Corner cases such
  a reference cannot state are covered by the technique's stated policy, and by comparing
  the component's other implementations with its CPU one (the owner left the choice open,
  2026-11-30).
- A reference node is trusted through hand-checked tiny worlds with known answers (**◇** two at
  least, so that an answer planted in another's place is caught), before
  anything is scored against it (owner, 2026-11-30).
  - **◇** Each decided mode of a corner case its reference declares is covered by a known answer
    too: one worked by hand at that mode, which another mode of the case would fail.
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
