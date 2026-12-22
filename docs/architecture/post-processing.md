### Post-processing

- Post-processing is no part of the renderer's graph (owner, 2026-12-09, replacing
  post-processing inside the graph of 2026-11-30), so the graph is the same whatever
  post-processing follows it. Every post effect (tone curves, depth of field, anti-aliasing,
  history clamps, sharpening and the like) is a library component, checked against its
  reference as every component is; the program runs them after the graph, in the order the
  user chose, on what the graph gives out at its output nodes (colour, hits, distances).
  History is the post effects' own state, not the graph's.
- Post-processing refines the constructed image and is no part of generating it (anti-aliasing,
  tone mapping, motion blur and the like). Compositing constructs the frame, so it is rendering,
  inside the graph. A post effect needs either the present frame's outputs alone or also
  information over time: temporal refinement is post-processing, its history held as below
  (owner, 2026-12-09).
- The same aim reached by taking more samples while the image is made (multisampling: several
  rays per pixel, rays through a lens, rays spread over the frame's time) is generating, so a
  component of the graph; reached by working on the finished image, it is a post effect (owner,
  2026-12-09).
- One post-processing step is always there: bringing the renderer's output to the display's
  resolution by resampling. So a graph may give an image of another resolution or sample count,
  and that step brings it to the display's; the resolve of a multisampled image is this step
  (owner, 2026-12-09).
- **◇** The resampling step is a post effect like any (a checked library component,
  exchangeable), the one that cannot be absent.
- The divisions the description states (graph, post effect, mapping to a display) are of the
  description, as the lines between nodes are ([Philosophy](philosophy.md), boundaries are
  abstract): what is compiled may merge across them, whichever is faster, as long as it is
  functionally identical (owner, 2026-12-09).
- **◇** That it is functionally identical is shown as fusing is: the merged form against the
  divided one; the checking of a graph stays at its outputs in the divided form.
- A post effect is a component under the same rules as any other (typed inputs, devices,
  knobs, a reference), only run by the program instead of the graph (owner, 2026-12-09).
- The chain of post effects (which ones, in what order, their knobs) is a setting of the
  program (the editor), outside the renderer: no graph file and no format of the renderer
  holds it, and the program may keep it with its own local state (owner, 2026-12-09).
- **◇** The boundary hands the chain the program's whole view: the view's type with every
  part given on demand, not only the parts the graph reads, so a post effect reading a part
  no node of the graph reads (the frame's number) is not refused for it.
- **◇** The chain's output replaces, in the view, the graph output it refined; the bare
  output stays selectable beside it, by the means that choose any other output shown.
- A temporal post effect's history is held by the program, one per post effect, and restarted
  when the view or the world jumps (owner, 2026-12-09).
- **◇** The boundary or the program says a jump: the next frame does not continue the last (the
  camera is set to a pose, not flown; the world's setting is changed). The program then
  restarts every history of the chain, so the first frame after equals a fresh chain's first;
  the effects know nothing of it.
- An output node is named for what it gives (colour, distance, the hit), never for a post
  effect that reads it: no graph is made for a post-processing technique, and one graph serves
  every chain of post effects (owner, 2026-12-09).
- A graph may hold output nodes nobody reads. Such an output, and whatever only it needs, is
  inactive: not compiled in, costing nothing. So turning a post effect on or off changes no
  graph file; it is settled at compile, as a requested feature is (owner, 2026-12-09).
  The check of a graph's validity made before compilation covers the whole graph, the outputs
  nobody reads and what only they need included; an inactive output that passes it is taken
  as valid, and nothing is compiled for it (owner, 2026-12-09).
- Where a post effect needs an output the graph lacks, the editor finds the edge by its type,
  as inputs are matched to worlds: where one edge could give it, the editor offers to add the
  output (a general output, named for what it gives, kept from then on); where several could,
  it names them and the user picks; where none can, the post effect is refused, naming what is
  missing. Nothing edits a graph silently (owner, 2026-12-09, replacing the refusal of every
  post effect whose input no output node gives).
