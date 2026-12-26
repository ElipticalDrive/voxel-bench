## Validity and failure

- A **valid structure** is one that can compile and run without errors, whether or not it produces
  the intended image. Every valid structure must execute.
- Any structure that can be compiled is valid, which means: every input demanding a value is
  given one of the correct type (owner, 2026-11-30). **◇** A refusal because the system has
  not built something yet is therefore a gap in the system, listed and lifted; it is never a
  property of the structure.
- Not every input of a node need be connected: some are optional, and some are alternative
  interfaces.
- A node that cannot support a connection makes the structure invalid, with the reason shown.
- A connection may be invalid for a technical reason (a component whose state cannot be
  moved to where its function is asked to run, for one). The refusal says plainly that the
  action is invalid and states the technical reason; no message misleads about why (owner,
  2026-12-01).
- Late edges whose open functions call each other in a cycle are a self-reference error:
  each call around the cycle asks for a frame further back, without end. It is an error of
  its own kind, not a type mismatch (owner, 2026-12-01).
- **◇** A structure is invalid by what its nodes, edges and units declare and by nothing else:
  mismatched types, a needed input missing, no implementation for a node's devices and API, a
  cycle with no timing to break it, a statement of a function that its place in the structure cannot
  keep ([Nodes](nodes.md)). Each refusal names the place and the reason. A component cannot
  refuse a named partner, a pairing, a position or a count.
- Inputs of one node expected to be of the same data ([Edge types](edge-types.md), its identity)
  but given different copies of it, or one holding more than another (a mesh joined in), are shown
  as information when the structure is built (owner, 2026-12-24). It is no warning and never a
  refusal: the node works on what it is given and handles nothing itself. Having several storages
  of one world shows nothing by itself.
  - **◇** The line names the node, its two inputs, where their lines of descent part, and the
    features one side lacks. The command line and the editor both show it.
  - **◇** Two inputs are of the same data where each line of either is a line of the other, or
    that line gone on: what is made from a storage agrees with the storage and with the changes
    the storage was made from.
- A structure naming a generator as one of its nodes is invalid, by the generator's meaning alone:
  the refusal names the node and says it belongs outside the structure, feeding an input node
  (owner, 2026-12-08).
- **◇** A group made only of input nodes, read asynchronously, is refused by name; to be built
  when a program needs it.
- Where a part of a renderer fails, the renderer has failed. The system does not rescue the
  part: its duty is to say usefully what happened (owner, 2026-12-26). **◇** A machine's fallback
  ([Devices, APIs and kernels](devices-apis-and-kernels.md)) is no rescue: the program names it
  beforehand, and the system never chooses one.
- Failure is defined behaviour: a build that errors, a device limit or a crash is shown, and the
  program around the renderer lives on.
- A node may refuse an input outside the region it states, while running: the refusal is a
  failure like any other, shown with the node and its reason, and reads the same from every
  API (owner, 2026-11-30).
- A failed program stays failed until it is compiled anew (its state may be half-written);
  restarting it is offered (owner, 2026-11-30). A machine lost in a run is such a failure where
  it names no fallback; where it names one, only the sections that stood on it are made anew
  (owner, 2026-12-25).
