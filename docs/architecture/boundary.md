### The boundary

- The structure meets the rest of the program only at named **input nodes** and **output nodes**,
  which mark its boundary. The program around it (the editor) lets the user connect its own
  functions to them: the render coordinates come in from the editor; a screen output goes to
  one display or to several (the first by default), to a file, to nothing (headless) or to
  something else. The renderer is agnostic to where its inputs come from and what its outputs
  are used for; everything beyond the boundary is the editor's to decide (owner, 2026-11-30).
- Analysis happens inside the structure, ahead of the output node (owner, 2026-11-30).
- The renderer only renders (owner, 2026-12-09). The program that uses it talks to it through
  the input nodes and receives its results through the output nodes; an edge that carries both
  ways, as the world's does, carries back through its input node. The renderer does no
  post-processing and generates nothing, and which parts of a world are loaded is the program's to
  decide ([Loading a world in parts](world-loading.md)).
- Camera, time and the world with its changes enter through the boundary, and nothing
  reaches a node by another route. A structure cannot and should not generate its own world: the
  world and the camera data are inputs to the renderer (owner, 2026-11-30). A renderer structure
  changes neither the world nor the view: it converts them into another form (owner,
  2026-12-07). A node may give a second view beside the one handed in, of another size with the
  same camera, to render smaller and enlarge afterwards (owner, 2026-12-24).
- An input node is code outside the structure handing data in (owner, 2026-12-07): the program's
  way of talking to the renderer, in the structure's own representation. Each is typed, and its
  value is set by the caller of the renderer. Compilation may reduce the distinction to a much
  lower-level interface (owner, 2026-11-30).
  Neither an input node nor an output node is a part of the structure (owner, 2026-12-08): that it
  looks like a node from inside is an appearance, kept so the structure's nodes know nothing of
  what lies outside. It is the interface between the outside and the inside of the renderer,
  and the compiled output need hold no such detour. **◇** So an input node may hold knobs that
  are no part of the value it hands in: they are read only by the code outside the structure, and
  the structure never receives them.
  **◇** An input node carries a plain value (a pose, a size, a time, a set of world changes);
  the nodes behind it make of it what they like (a camera node makes rays of a pose).
- An input tells what it holds: its type and the parts of it its readers read. A value is set
  with what it is made of; one of another type or other parts is refused, naming the input,
  what it holds and what was given (owner, 2026-12-02).
- The camera data describes everything the renderer needs to know about what it is to
  render, given the world. The lens shift and every other property of the camera itself are
  part of it and arrive at its input node, never as a knob of a node inside the structure
  (owner, 2026-12-01).
- A world neither contains nor offers views (owner, 2026-12-07). What restricts or prepares a
  view (only level or only orthographic views, for a component accepting no other; lights
  placed for the viewer's convenience from what is in view) is a knob of the view input, work
  of the editor's side, never a node of the renderer: the view input describes which view
  inside the world is rendered. The day (hour, latitude, day of the year) describes the world
  to be rendered, so it is a knob of the world input (owner, 2026-12-08); a world's sky and
  lights following it are the editor setting the structure's inputs by itself, no part of the
  structure.
- The size of a render is a knob of the view, arriving with the view's data at its input node,
  and is agnostic to where the picture is used. Nothing states a display's size: fitting the
  picture to a window or a screen is done by whoever shows it. Changing the size may require
  a rebuild. The core knows only a grid sized by that value (owner, 2026-11-30). **◇** So the
  core knows no image, colour or screen.
- An output node carries any stored type (a field of colour, a field of hits, a set of
  items); the program outside decides how to show or save it (owner, 2026-11-30), a colour
  on a display by its own mapping (owner, 2026-12-08).
- An output is handed to its reader as words by default. A reader sharing the device the output
  lives on may ask for it where it lives (the device's buffer, laid out in its type's stored
  form), and then it is not read back; an output nobody asked for is not read (owner,
  2026-12-07).
- The view is in charge of the format of the outputs: it requests the format each output is
  given in, and GPU memory shared between processes is one format it can request (owner,
  2026-12-22).
- The transfers of inputs and outputs are asynchronous: nobody expects a value to arrive at a
  given time (owner, 2026-12-22).
- **◇** What counts as an output: the image, state that affects later images, and whatever the
  user asks to observe. Observing or gating an edge makes it exist; otherwise it may vanish in
  compilation. Timings are measurements, not outputs.
