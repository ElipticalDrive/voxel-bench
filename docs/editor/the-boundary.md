## The boundary

The editor owns what is beyond the program: what each input node is fed and where each output
goes.

**An input node** shows its name, its type and a row per field of its type. The mark in front
of a field says who sets it:

| Mark | Who sets the field |
|---|---|
| 🔒 | the value typed: the editor's, kept with the program's session (`input-field INPUT FIELD VALUE`), never in the program's source |
| ✈ | flown: follows the camera flown in the View (all programs share one) |
| ⛶ | follows the view: the size of the program's first tile, once a resize rested 150 ms |

A click on the mark switches between what drives the field and 🔒; the field then holds the
value it had. A field's value (and a view's feature, a knob of its input) is the program's
until one is typed: the value typed goes over it, set live on the running program as a node's
knob is (no save, no build), and `-` takes it back to the program's. A feature the program says
nothing of is asked for where the world chosen uses it: that is its row's default. One the program
cannot give is refused at that row, where setting it to 0 goes without it, which the view then
says (`without transparency, which glass_shell uses`). A value the program
refuses is said as a refused knob is. At a first open, viewpoint fields are flown and size fields follow the view.
An input that a world feeds shows `world: NAME` (the one world; choosing on it opens the 🌍 picker), the
world's settings as rows and `paused` (P in the View holds every world's values); one world
feeds every input of the types it offers, and the others say `fed by the same world`. An input
nothing feeds, with no fields, says `empty value`; one the program does not read says `not read:
dropped when compiled` and is dim.
The toolbar's 🌍 button names the world chosen and opens the worlds' picker (so does Ctrl+W):
each world that feeds an input of the shown program, ✔ beside the one chosen, with its description and, at its right, a picture of it where a type it
feeds is one an edge type shows (its first value at its settings' defaults, made at the first
asking and kept; no type a world feeds is shown yet, so no world has one). Chips of the inputs each feeds, typing, the arrows and Enter as in the
Open picker; hovering a world shows its card: its description, the inputs it feeds, each setting
with its default and what it is, its picture larger. Picking one makes it feed every input it
can: one world for the whole program.

**An output node** shows its name, its type, where it goes (`to view`, `to file PATH`, `to
nowhere`, or several, `to view and file PATH`: a picker marking each place it goes to, a pick
putting one in beside the others or taking it out; `view` where a tile can show the value), and its features as rows, one
per feature its path supports, each the knob of the view feeding it (the input node the program
names; on or off; set as that input's field is; fed by several views, a row per view, named
`FEATURE (VIEW)`), `left out: ...` for what its view does not request and, dim, `FEATURE: not
supported here`. The features of the system itself (`skip_unchanged`) are rows beside them, on
where the view says nothing, set on the running program. A feature switched off in what runs
because no value drawn uses it says so below its row, which keeps what was chosen (`FEATURE: off
while no view shown uses it`). With two views in a program, each output
shows its own view's. For files there is `write` (every frame) and `write one` (the frame
shown), and what was last written.

**The program's own page** (the Inspector with nothing selected): the program's head comment (its
`//!` lines, which `describe` writes anew); `run`: the compile options with their documentation
(`fuse`, `builds` in the background or waiting, `swap checks`, `for this machine`, `gates async`,
`join rounds on device`, `write changed words`). The program runs in a worker process,
whose crash of any kind leaves the editor running; it tells its reasons with their places.
