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
