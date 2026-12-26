## Features

- A feature is a property of what the renderer is meant to give, or a technique that directly
  alters it (shadows, transparency, a picture on a face); it is no thing in the code. What
  exists there is its implementation in the nodes that support it (owner, 2026-12-24).
- Whatever is a property of the picture and costs more to give is a feature (owner, 2026-12-26).
- Features (lighting, textures, meshes, levels of detail, transparency, animation, world
  edits, debug views, HDR (a headroom above none, requested like any feature) and later ones)
  need not be universal. Post effects are no feature of a renderer (owner, 2026-12-09): they
  are library components the program runs after its structure (see
  [Post-processing](post-processing.md)), and they keep being supported as such.
- The set of features is in effect constant: the whole set supported now keeps being
  supported (the list above, with animated non-voxel instances integrated with the world,
  lighting integrated with meshes, and transparent meshes and voxels among them), and most
  likely no more will be added.
- Animation of meshes, lighting integrated with meshes, transparent meshes and transparent
  voxels (transparent: conducting some amount of light, not necessarily all), the emulation
  of refraction, and every other particular effect of light are each a feature (owner,
  2026-11-30). So are bloom, the emulation of light's interaction with fluids (haze and fog,
  the cyan tint under water) and every other interaction of light with a surface (owner,
  2026-12-01). **◇** The media between the surfaces a ray passes, each surface's light dimmed only
  by those before it, are a feature beside the media themselves, and mean nothing without them.
- Textures are a feature and one the bench cannot be without: every block must be able to
  have a texture, a picture on its faces in place of one flat colour (owner, 2026-12-07).
  Textures are two layers (owner, 2026-12-07): one texture map per world, a single picture
  loaded once from an embedded file or generated, is a value of the world's materials part;
  a block type's description holds, per face, ids into the map and, as a feature, the
  coordinates of the face's corners in it (owner, 2026-12-08), and a shader reads a texture
  only through that mapping. A face stating no coordinates is the unit square over its
  picture, its corners at 0,0 1,0 1,1 and 0,1. The mapping is the standard one: each corner of
  the face has its coordinates, and a point of the face takes the coordinates interpolated
  between them, so turning and mirroring need nothing of their own (left 1 and right 0 is a
  mirrored picture). Coordinates that are not whole numbers are a feature the view can request;
  without it a face's coordinates are rounded to the nearest whole ones that fill a full
  square, which need less arithmetic (owner, 2026-12-24). So without it a block's face always
  shows exactly one full picture, also where its coordinates run from 0 to 2; repeating a
  picture belongs to the feature (owner, 2026-12-24). Mip levels are levels of the map. Whether
  the map is virtual (only the parts in use held) is decided by a measurement.
  Texture read footprints are a feature (owner, 2026-12-22: "Yes, texture read footprints
  should be a feature; The equivalent of 0 being a sample at a point."): a read covers what its
  footprint covers, and a footprint of zero width, its value without the feature, is a sample
  at a point.
  **◇** The most samples along a footprint's long axis (anisotropic filtering) is a knob of the
  view, 1 being one sample; no shader names a filter. The one read of materials holds it,
  references read through the same filter, and a test of its own checks the filter against the
  exact mean over the footprint.
  Textures are data as well as images (owner, 2026-12-08): a texture of the map may describe a
  property of a material as well as an image mapped on a block's face. The share of light a
  material lets through is a plain number of the material, which a texture may refine, so
  transparency needs no textures (owner, 2026-12-23).
  **◇** What passes is the number times the texture's share, per colour, so a coloured pane
  colours the light; where no texture is mapped it is the number. Touching cells that let light
  through have no surface between them ([The world's input](world-input.md)). A ray towards a light is
  reduced by what each surface it meets lets through, as the eye's is; whether the light's share
  keeps that per colour is the feature of coloured shadows ([The world's input](world-input.md)).
  Every mesh states coordinates into the same map for each corner of its triangles, never
  optional (owner, 2026-12-08). Textures on meshes are a feature of their own (owner,
  2026-12-07): the coordinates are a part of the triangles type held only with that feature;
  the meshes made from blocks take them from the block type's face mapping. So a hit, on a
  block or on a mesh, always has a place in the texture map. A corner's coordinates are in its
  texture's own units, beside the number of the texture; the view asks for the feature, and a
  node between a query over a mesh and what reads it gives its hits their place.
  Textures requested are met wherever the structure can do them (owner, 2026-12-08): a world
  stating no textures does not lack them but counts as one whose every texture is its
  material's plain colour, and is rendered with plain colours. Only a structure that cannot do
  textures makes the request invalid.
- While the foundation is built, the mechanism of features is built and proven (lighting
  first) with one mesh path; the other features arrive in scaling, as additions of features.
  The exception is a feature whose later addition would leave technical debt: where the debt
  can only be avoided by supporting it now, it is supported now (owner, 2026-12-01).
- A feature is supported either by nodes of its own or within nodes (owner, 2026-11-30).
- What a pipeline supports is declared for that structure, including its devices and node
  configuration. It is never asked for what it lacks, and reports name what was left out.
- An unused feature is not built, bound or branched on. (Overruled in part 2026-12-22: a feature
  of a set switchable at run time, below, is built and branched on while switched off.)
- A pipeline supporting a set of features should have a way to switch some or all of them on and
  off without recompiling, so that they can be tried out (owner, 2026-12-22, stated as
  probable). Redundant or near-redundant paths in the compiled output are accepted as long as
  they are bounded. **◇** Folding removes what lies outside the set switchable at run time, not
  everything the present request leaves unused; the set is stated with the pipeline, by knobs of
  the view (`switchable.FEATURE`), and its paths are kept compiled as programs, each folded for
  its own combination of the set: the present one and those a single switch away, never every
  combination. **◇** A switch chooses between compiled paths, so no hot path carries a flag for
  it (see [Speed](speed.md)): the program compiled for the combination switched to takes over
  what runs (what becomes of a section's state: [Timing](timing.md)). A switchable feature
  may be built in as long as it costs nothing while the program runs; a reasonable growth of the
  build is not counted as a cost (owner, 2026-12-23).
- A renderer supports as many features as fit within a reasonable size, not every feature there
  is. One shader may serve several purposes as long as a feature that is off costs nothing, as a
  function that is not called does (owner, 2026-12-23). **◇** That it costs nothing is measured,
  not assumed: code merely skipped at run time can still slow the program holding it.
- Not every structure supports every feature. A structure's supported set is determined from the
  structure at compile time, never stated by the user. **◇** It is worked out from what its nodes
  each declare about themselves, and can be traced through the structure, held in the types of its
  edges. Two outputs of one structure may hold different sets (owner,
  2026-11-30); since the features are owned by the view, each is then fed from a view input
  of its own.
- Nothing is made twice for a feature (owner, 2026-12-07): a feature wanted both ways in one
  structure is two view inputs, and what follows each is nodes of its own, written in the program.
  The compiler copies no node for it, so no node is refused for holding state.
- Features are requested by one mechanism, the one everything else is set by: knobs, never a
  mechanism of their own (owner, 2026-12-07). The features requested are owned by the view
  (stated by the owner as probable): they are stated with the view, and the view's edge
  carries them from there to every node that needs to know something about the view, and to
  everything in the editor that needs to know which features are requested.
  - A knob may need recompilation, a different kind of knob and no less a knob (owner,
    2026-12-08): changing it is complete only once every node whose code it changes is
    recompiled. A feature supported or requested is such a knob, boolean in most cases
    rather than generic (owner, 2026-12-08). (Overruled in part 2026-12-22: a feature of a set
    switchable at run time, above, is requested by a knob needing no recompilation.)
  - The view's knobs for the colour leaving the renderer (white point, headroom, precision):
    see [Colour](colour.md).
- Support is a rule of every edge and is asked by the edge (owner, 2026-12-07, as one possible
  design, adopted; made precise by the owner, 2026-12-12): what an output's value uses follows
  from what its node was requested through its view. An output is asked to support a feature
  only when the input on the other side of the edge asks for that support, and an input asks
  for the features requested of it that concern a kind of information its type carries. An edge
  at which a feature asked for is not supported makes the structure invalid, and a structure whose
  output is asked a feature it does not support is refused before compilation, the reason
  naming the output and the edge into the reader at which support is lost. The same holds at
  every interface (a structure's inputs and outputs, a gate, what the editor feeds and takes).
  **◇** What an edge type declares of its kinds of information (below) knows no node; lighting,
  for one, concerns colour. At a structure's output, which has no input on the other side, what
  shows or takes it asks, as any input does; an output nobody asks is asked nothing. Nothing is
  stated per port: no port carries a list of features.
  **◇** An input does not ask for a feature that its own node brings to that kind of information
  itself: a node adding the light of a medium to colours takes colours without it.
  Where inputs expected to be of the same data hold different amounts of it, each feature is
  supported as far as the least accommodating of them supports it (owner, 2026-12-24): by the rule
  above, as each of them is asked.
- Nothing by silence (owner, 2026-12-07; worded since 2026-12-13 by the rule of 2026-12-12
  above): the type of an edge declares, in one place, the kinds of information its values carry, and
  every feature states the kinds it concerns, so whether support is asked at an edge is
  decided for every feature and every edge. Nothing is supported, or unsupported, by silence.
- So a request is no rule of its own: the features requested are what the view fed to the
  structure uses, and the structure's view input must support them, by the rule of every edge
  (owner, 2026-12-07). **◇** What a structure's input supports follows from the inputs of the
  nodes it feeds.
- What the words mean (owner, 2026-12-07, the words settled the same day). A *feature* is something
  a renderer takes as input and makes use of, or an effect it can be asked for: texturing; lighting
  (the world's lighting part read: the interaction of light with surfaces, the positions of lights,
  or both); rendering voxels at all, a feature whose support is definitional; shadows and ambient
  occlusion, effects with no input of their own. There is a list of them. The *type* of an edge
  names the category of information flowing through it, and is the abstraction the user sees. A
  *part* is one of the sub-types of information within a type. A *form* is the data type by which a type's information is sent between devices: its
  stored form, one to a type. A feature is *requested* (the request starts at the view), *supported*
  (asked at the edge, above) and *used* (what a value holds).
- A type has one stored form, through which its values cross between devices ([Edge
  types](edge-types.md)). So N types need N forms, and never a converter per pair of forms; a
  node knows nothing of a form but its own type's.
- A reader's code is chosen when the program is compiled, from what its input offers (an
  optional function, a part), and the parts a type holds are given on demand (both in [Edge
  types](edge-types.md)); nothing is stated per port, and there is no ranking of forms by
  preference or cost.
- The time a crossing takes, shown on its edge in the heat map, is a wish ([Open
  questions](open-questions.md)).
- So the user chooses the world and configures the view, and needs no more (owner,
  2026-12-07). A structure is agnostic to both for as long as the world and the view requested
  do not break its validity, which is known before anything runs. The editor uses that
  knowledge to offer the features the user may request, and the viewer needs no mechanism of
  its own for it.
- Every refusal that can be known without making code is given before any code is made, all
  of them together, none hiding another. What only making the code can find (a backend's
  failure to build it, a mark read from the built code) is compilation's own failure and no
  validity check of the structure (owner, 2026-12-13).
- A world able to give more than the view requests is no misfit: validity is judged against
  what is requested (owner, 2026-12-07).
- One rule for every world (owner, 2026-12-07): the world states the features it uses, the
  request defaults to all of them, and validity is judged against the request. A world
  using transparency fed to a structure without it is invalid until the user turns transparency
  off, and the report names what was left out.
- Stored forms that are types of their own today (an octree, a grid) stay separate types;
  they are not merged into forms of one type now (owner, 2026-12-07).
- The first feature built is lighting (lit or unlit). A node declares a feature as a fact on
  the functions and outputs that exist only with it (proposal accepted by the owner,
  2026-11-30).
  - A port that reads a part only with a feature, where its providers give that part on
    demand, declares that feature as well, as a port existing only with it does (owner,
    2026-12-09).
- Not doing work again where nothing changed is a feature (owner, 2026-12-24): requested through
  the view as the others are, shown beside them in the editor, switched on and off while the
  renderer runs. A pipeline not requesting it runs everything in every run and pays nothing for
  it: nothing is counted, marked, compared or kept.
  **◇** It is a feature of the system itself: it concerns no kind of information, so no edge asks
  for it and no component or type states anything of it. Every view requests it by a knob needing
  no recompilation, on where nothing is said; it is of the whole program, its producers and far
  machines among it, requested while any view requests it. No value rests on it: that a change
  arrives once holds in both settings.
- **◇** A component's code over features is one element function generic over the features its
  node is made with: each feature's work is done where it is held, nothing where not. Built code
  takes the set as a type, every choice a constant; the dynamic form is one instance for every
  set. A further feature adds a member, never a copy of the code per combination.
