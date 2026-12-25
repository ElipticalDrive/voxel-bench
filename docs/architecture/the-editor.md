## The editor

- The editor always follows the architecture: it has no mechanism of its own, and where the
  architecture changes the editor changes with it (owner, 2026-12-07).
- The program's Rust source is the document; the graph is the editor's view of a program, the
  way it is shown and edited (owner, 2026-12-24). Editing is always allowed; diagnostics sit on
  the node or edge at fault, with the reason. A choice that cannot work says why.
- Knobs and API are on the node, devices on its kernel; changes apply live where they can.
- **◇** A knob changed live remakes its node from its knobs (its state starts over, as at the
  first frame) and rebuilds only code that holds knob values. The core states which input nodes
  fill a state that started over (so does a restart); the program around it (a feeder, the
  editor) gives those what is held now, whole: the first value joined with every change since,
  what a change took away standing there as taken away, so that a part not remade, which hears
  it too, ends equal to one that was. The core cannot make a whole world from a list of changes.
- Views show how a pipeline is running, per pixel and per situation.
- The editor has full Rust editing: what it edits is a program's Rust source, and existing
  libraries are used for it rather than reinventing them (owner, 2026-12-22).
- The editor opens any Rust program at all that uses the library, with modules of its own,
  other libraries and any other code in it (owner, 2026-12-22). **◇** A program is a cargo
  package (a lone `.rs` file is a package of one file), built by cargo against the library of
  this checkout and run in a worker process (see [The program](program.md)). Opening it runs its
  code, as `cargo run` does, and needs the Rust toolchain at run time.
- **◇** On the canvas the editor edits what the structure recorded places for: a node made by a
  plain call is edited in its source line; one made in a loop, by a helper or from data is
  shown with its place and edited in the source pane. Knobs stay live without a rebuild.
- Every view the editor deals with is treated alike. Routing views to particular viewing areas is
  a feature of the editor; a renderer knows nothing of how its outputs are used, only that the
  view requests them. So the editor changes the view by itself to switch off the features no
  visible view uses (owner, 2026-12-22).
- Several output views of one renderer may be shown, the user choosing the pane each is in (one
  plausible design: each pane a docking bar of views, a view dragged from one to another)
  (owner, 2026-12-22).
- Renderers side by side serve visual quality, not speed: to tell whether two renderers give
  images of similar quality and how they differ (owner, 2026-12-22). **◇** Workers sharing a
  GPU disturb each other's timings, so timings are taken one worker at a time.
