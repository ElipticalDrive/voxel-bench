### Checking a pipeline

- **No pipeline is judged by another pipeline** (owner, 2026-12-23). Pipelines differ in
  structure, and the structures there can be grow exponentially with the parts, so there can be
  no test pipeline for each; what holds a pipeline has to be something other than another
  pipeline. This is so of a reference pipeline written by hand and of one derived from the
  pipeline's own nodes alike.
- Two outcomes follow, and both are accepted (owner, 2026-12-23): losses, each within what its
  own part is allowed, may add up to a poor picture; and correct parts, validly wired, may be
  something their author did not mean. Neither is a gap to close: there is no check, score,
  warning or workaround for either.
- **◇** Four things hold a pipeline instead, each linear in what is written:
  1. *The parts.* Each component is held to its node type's reference on the same inputs
     ([Checking a component](component-checks.md)).
  2. *The joints.* Each edge type is tried once for each way it can travel: into a device and
     out of one, between two engines each way, late, asynchronous. It is held to the same structure
     with that edge travelling plainly, equal but for the rounding its components state for
     the devices they run on.
  3. *The compiler.* Each transformation it makes (fusion, splitting, placement, rounds) is
     tried on and off on one and the same structure, for a fixed number of structures drawn by
     seed: the results are equal wherever equality is guaranteed, and measured where it is not.
  4. *The shipped pipeline itself.* It compiles, runs and breaks no rule. Its picture is given
     no score.
- A check never reaches into a pipeline's structure to judge it: it would have to understand
  arbitrary structures, which is unreasonable (owner, 2026-11-30).
- A technique is often several nodes in a structure. The structure represents many different forms,
  and they are not checked against a set of known forms: a structure is checked for following the
  rules enough to compile, and what it does after that is anyone's bet (owner, 2026-11-30).
- The post effects a program runs after its structure's output nodes are no part of holding the
  structure, each being checked against its own reference; no bound is stated for a chain of them. A
  post effect may enlarge what the structure's stated loss allows, a cost accepted and left to be
  judged. A test of a whole system, a structure with post effects run on its outputs, may be
  described by the user, as a kind of its own that is not the checking of a structure (owner,
  2026-12-09).
- Correctness is tested only where it can be without the work growing beyond linear; testing
  everything may be impossible (owner, 2026-12-22).
- Placements are not enumerated: the pieces of a structure are tested, not the structures, and
  if every piece is correct the structure is taken as correct (owner, 2026-12-23). Each
  component on each device its code offers is held by its component checks; each edge type
  crossing between devices, or engines, is tried once each way; of the other placements a fixed
  number is drawn per run from a seed, printed so that a failure replays. No test enumerates a
  product of nodes, components and places.
- A pipeline's speed, timing and consistency are judged against those requested. What is
  requested is set at run time by what the user asks of the software: "60 fps", say, which
  naturally means perfect consistency, one frame exactly every 16.666... ms.
- These judgements are made per circumstance. Renderers perform differently in different
  circumstances, and judging one once is not a fair test.
- Not every structure can be verified by enumeration: structures are sampled.
