### Checking a pipeline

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
- A pipeline's reference graph is derived from the pipeline itself: each of its nodes replaced
  by a reference of its node type, on the same ends and edges, by declared facts and never by
  name; one per pipeline, so no reference graph is written per combination of techniques. It
  checks the combination, it does not guarantee it: each node stays held to its own reference.
  Correctness is tested only where it can be without the work growing beyond linear; testing
  everything may be impossible (owner, 2026-12-22).
- **◇** Which reference graph a graph is checked against is found by declared facts, never by
  name: among the reference graphs with its ends, those holding a reference of each of its
  techniques for which some such graph holds one, and of these the one adding the fewest nodes
  that are the reference of none of its nodes (where its techniques have no reference graph of
  their own, the plain one). None, or several, is an error naming the graph and the
  candidates, never a silent choice. (Overruled 2026-12-22: the reference is derived from the
  pipeline, above.)
- The check sets the reference renderer to the corner-case policy the pipeline's techniques
  state: for each case on whose mode the pipeline's nodes that state one agree, every knob
  of that case the reference graph's nodes declare is set to that mode. Where they disagree
  the reference's default stays, and the result says so; the result names the modes set.
  Only declared facts are read, by the case's name: the check still reaches into neither
  graph (proposal accepted by the owner, 2026-12-02).
- The same inputs for both are the pipeline's input nodes: the check feeds the pipeline and
  the reference renderer through them. The check can be
  turned off, since running the slow reference renderer slows a switch of pipelines (owner,
  2026-11-30).
- What is requested is set at run time by what the user asks of the software: "60 fps", say,
  which naturally means perfect consistency, one frame exactly every 16.666... ms.
- These judgements are made per circumstance. Renderers perform differently in different
  circumstances, and judging one once is not a fair test.
- Not every graph can be verified by enumeration: graphs are sampled.
