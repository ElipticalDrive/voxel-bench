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
