### The world's input

- The world's input only provides information: it states what exists and selects nothing for
  a view (owner, 2026-12-09). Choosing what matters for a view (which lights reach a pixel,
  how much detail) is rendering, done by components in the structure. When a part of a world is
  loaded is never chosen by the structure: at most it gives out, at an output node, information
  the decision uses.
- Every technique is agnostic to whether it reads part of a world or all of it, and is never
  told that something is missing. What stands in the place of an absent part is decided by
  what supplies the world, written in the program's Rust (owner, 2026-12-24). Worlds larger
  than memory may be queried and serialised by nodes and by the program's code (owner,
  2026-12-23). A program's own supplier gives what changes and, to a reader made anew, all that
  is held now, as a shipped world's does.
- Only what supplies an authoritative world can give a measure of completeness, and only
  where that world may be compared with another (owner, 2026-12-24).
- **◇** Which world feeds an input is chosen by the program around the structure (the editor, a
  command, a test), never by the structure. There is no default world: where several worlds could
  feed an input and none is chosen, the input is refused, naming it and those worlds; where
  one could, it does.
- The world keeps the data of what it ideally looks like (the colours of its materials, its
  sky, its lights), itself or in an entity it owns; it is a shading node's contract to
  render that accurately. A world may hold whatever kinds of data it wants; where it lacks
  some, the nodes that need them cannot be supported, since nothing provides their inputs
  (owner, 2026-11-30).
- The world is one edge, its value in three parts: geometry, materials and lighting (owner,
  2026-12-07). A structure has one world input, the world's changes arriving with it; a node
  states which parts it reads, as with any type's parts given on demand, and a part no node
  reads costs nothing. What the world uses of each part it states itself, by the rule of
  features.
  Lighting is one thing (owner, 2026-12-08): the part is what the world stores and gives of
  its light, and the feature lighting requested with the view is what makes a node read it,
  so a world stating no lighting part supports no lit structure. Lights reach a node only as
  this part of the world edge: there is no edge type for lights. The world alone distributes
  lights, what shines (owner, 2026-12-23, 2026-12-24): a node may stand as a filter that takes
  the lights and gives a new, pruned version of them, or the list of the ids of the lights to
  take into account.
  What arrives at a point of a surface is no light of the world but a result a node computes,
  as hits and colours are, and may travel on an edge (owner, 2026-12-24). So a shading takes
  from other nodes how much of a light is seen from a point (a share, from 0 to 1) and the
  light arriving there from other surfaces, so that any shadow technique goes with any bounce
  technique: N + M techniques, not N x M.
  Coloured shadows are a feature (owner, 2026-12-24): a share is one number, and one per colour
  where the feature is requested, so both exist and what is not requested costs nothing.
  **◇** The feature concerns the share, not the shading's colour, and a share technique that
  does not support it is refused where it is requested, as with any feature.
  The part holds a list of lights; a sun is a direction light with an angular size in it, and
  sunlight is no concept within the structure.
  A light's size is one feature, extent, stated by the view beside lighting and read only by
  the lights input of a shading that casts rays across a light (owner, 2026-12-13). Without
  it every light is seen at its centre, one ray along the one reduction of a light to a
  point. A view asking it is refused for a structure holding any reader that sees lights only at
  their centre.
  Bounced light and ambient occlusion are features of the one shading by the world's lights,
  as a light's size is, with no shading type of their own; where both are asked, only the
  bounces are rendered (owner, 2026-12-23).
  Ambient occlusion is a share of its own (owner, 2026-12-24): how open the sky is at a point,
  from 0 to 1, with its own node type and reference. It is no part of the light arriving from
  other surfaces.
  The picture always follows the threshold of faint lights, the reference too, with no toggle
  for whether it does; the view requests the threshold, a tunable number on a logarithmic knob
  (owner, 2026-12-23). **◇** Its unit is stops below the view's white.
  **◇** A light counts at a point where its strength there reaches the threshold, so leaving
  out lights that nowhere reach it changes nothing in the picture.
  Media are a job of their own (owner, 2026-12-10): the lighting part also describes the
  world's media, as data of the world beside its lights: each a participating medium fully
  described, where it lies (a box), what it takes away of the light per unit of distance and
  which share of that it scatters (each per colour channel), the light it gives of its own,
  its phase's anisotropy, the height over which it halves and the height that is stated at,
  and its index of refraction (owner, 2026-12-11: widened to all a medium may later need),
  each field with a value meaning nothing; whether a frame shows media is a feature
  requested with the view, a knob of the view input as lighting and textures are; and a
  medium node type realises it, taking the shaded colour, the camera's rays, the query and
  the world's lighting part, and giving the colour seen through the media, in the form. So media combine with any surface technique,
  and no surface technique has a medium variant of its own. **◇** A technique is of the
  medium type only where its meaning is the colour behind it changed along the ray to the
  eye; one that fits only by a special case stays of the type it is of. **◇** The world
  describes more than its techniques render: a technique reads only the fields it uses, and a
  reference of a technique (or of the medium type) meeting a medium whose field it does not
  render, away from its value meaning nothing, refuses that world rather than ignore it. Today
  the emission, the anisotropy and the index of refraction are described by the world and
  rendered by no technique.
  **◇** A medium's shapes compose within its one description, the same for every world: its
  box, and its extinction stated at the height `base`, halving over `halving` of height going
  up (going down where negative; even where 0); the media of a list are met along a ray in the
  list's order, each taking the colour the one before gave. What a ray meets of a medium, its
  optical depth over a stretch, is written once with the description (and once exactly, for
  references), and every reader of media takes it, so a new shape is a field of the
  description and a factor of that depth: never a technique, a reference, a program or a
  generator of its own.
  The medium type is one meaning, what a medium between the eye and a surface does to the
  light; the light it scatters in, the sky's and the lights', are features that may be left
  out (owner, 2026-12-23). **◇** The sky's light is scattered evenly and unshadowed (in closed
  form), a light's by the share of it seen from each part of the ray (a march), taken from another
  node as a shading takes it, so any shadow technique reaches a medium.
