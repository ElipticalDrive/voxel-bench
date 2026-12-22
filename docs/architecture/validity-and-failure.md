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
