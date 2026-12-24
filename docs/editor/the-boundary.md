## The boundary

The editor owns what is beyond the graph: what each input node is fed and where each output
goes.

**An input node** shows its name, its type and a row per field of its type. The mark in front
of a field says who sets it:

| Mark | Who sets the field |
|---|---|
| 🔒 | the value typed: the editor's, kept with the graph's session (`input-field INPUT FIELD VALUE`), never in the program's source |
| ✈ | flown: follows the camera flown in the View (all graphs share one) |
| ⛶ | follows the view: the size of the graph's first tile, once a resize rested 150 ms |

A click on the mark switches between what drives the field and 🔒; the field then holds the
value it had. A field's value (and a view's feature, a knob of its input) is the program's
until one is typed: the value typed goes over it, set live on the running program as a node's
knob is (no save, no build), and `-` takes it back to the program's. A value the program
refuses is said as a refused knob is. At a first open, viewpoint fields are flown and size fields follow the view.
An input that a world feeds shows `world: NAME` (the one world; choosing on it opens the 🌍 picker), the
world's settings as rows and `paused` (P in the View holds every world's values); one world
feeds every input of the types it offers, and the others say `fed by the same world`. An input
nothing feeds, with no fields, says `empty value`; one the graph does not read says `not read:
dropped when compiled` and is dim.
The toolbar's 🌍 button names the world chosen and opens the worlds' picker (so does Ctrl+W):
each world that feeds an input of the shown graph, ✔ beside the one chosen, with its description and, at its right, a picture of it where a type it
feeds is one an edge type shows (its first value at its settings' defaults, made at the first
asking and kept; no type a world feeds is shown yet, so no world has one). Chips of the inputs each feeds, typing, the arrows and Enter as in the
Open picker; hovering a world shows its card: its description, the inputs it feeds, each setting
with its default and what it is, its picture larger. Picking one makes it feed every input it
can: one world for the whole graph.

**An output node** shows its name, its type, where it goes (`to view`, `to file PATH`, `to
nowhere`: a picker; `view` where a tile can show the value), and its features as rows, one
per feature its path supports, each the knob of the view feeding it (the input node the program
names; on or off; set as that input's field is; fed by several views, a row per view, named
`FEATURE (VIEW)`), `left out: ...` for what its view does not request and, dim, `FEATURE: not
supported here`. With two views in a graph, each output shows its own view's. For a file there is `write` (every frame) and `write
one` (the frame shown), and what was last written.

**The graph's own page** (the Inspector with nothing selected): the file's leading comment,
editable; `run`: the compile options with their documentation (`fuse`, `builds`
in the background or waiting, `swap checks`, `for this machine`, `gates async`, `skip
unchanged`, `join rounds on device`, `write changed words`); `checked`:
`check` (the first frame after each compile is compared with a reference renderer, on a thread
of its own, given every value the worlds gave), `reference` (a picker: the default, derived
from the graph, each node a reference of its type, or a graph file), `check now` (C in the
View) and its result: for each output the share equal to the
reference and each kind of difference with its count and largest, and for each corner case the
graph's nodes state what was done: the mode the reference's knobs were set to, who disagrees on
it (the reference's value stays), or that no reference node declares it. The result is also
in the tile and the log. The graph runs in a worker process,
whose crash of any kind leaves the editor running; it tells its reasons with their places.
