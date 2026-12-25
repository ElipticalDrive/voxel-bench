## The window

A toolbar on top, a centre, and three docks around it: left, right and bottom. The right dock
holds two groups of tabs, one above the other; the others one. Every pane is in exactly one
place: the centre, a group of tabs, or a window of its own.

| Pane | Starts in | Shows |
|---|---|---|
| Graph | the centre | the shown program's canvas or, by the switch above it, its text |
| View | the right dock, upper | what the open programs give, flown through |
| Inspector | the right dock, lower | what is selected, in full |
| Knobs | the right dock, lower | every knob of the shown program, by node, with a filter |
| Post effects | the right dock, lower | the chain of post effects run after the programs, with their knobs: the editor's setting |
| Status | the right dock, lower | how every open program runs: speed, placement, builds |
| Keys | the right dock, lower | every key and mouse gesture |
| Library | the left dock | what there is: components, edge types, APIs, worlds |
| Text | the left dock | the shown program's source, and why it does not build |
| Log | the bottom dock | what happened, with its time and program |
| Cost | the right dock, lower | what the shown program's frame costs, row by row: functions, the rest, unaccounted |
| Explain | the right dock, lower | what the pointer is over, else what is selected, in sentences; with neither, what each mark of the canvas means |
| Inputs | the right dock, lower | every input node of the shown program, its fields, world and settings, with a filter |

A value the View shows can be taken out into [a pane of its own](the-view.md), beside these.

The left and bottom docks start collapsed to a strip.

**Moving panes.** Drag a tab to another dock to move the pane there; drag it over the centre
and it goes into a window of its own; right-click a tab for the same as a menu (show in the
centre, open in a window of its own, move to a dock). A window of its own has ↙ to put the pane
back where it came from; it carries the editor's icon (four voxels, drawn in code), as the main
window does.

**Docks.** A dock's top has ◀ ▶ ⏷ to collapse it to a strip, 📌 to keep it open while it is
shown from a strip, and ↗ to put the pane in front into a window. Resting the pointer on a
strip shows its dock until the pointer leaves; a click on the strip keeps it open. Dragging the
gap beside a dock sizes it (between 5 % and 85 % of the window); the gap between the two right
groups sizes the upper one.

**Swapping.** ⇄ in the toolbar puts the View in the centre and the graph where the View was,
or back. F11 shows the active pane fullscreen on the display the window is on (the toolbar and the docks
are hidden; a pane in a window of its own leaves it meanwhile): the pane last pressed in,
brought forward by its tab or shown by its button, else the centre's, wherever it is; F11 or
Esc in a tile leaves it.

**The palette.** Ctrl+K, `⌨ commands` in the toolbar or the script's `palette` lists every
command of the script's table (below), each with its arguments, what it does and the keys that
make it; the words typed narrow it as in the Open picker, and Enter or a click picks one. A
command with arguments then lists the choices for each in turn: the panes, the places and sides
of the docks, groups of tabs, the words it takes (`on`/`off` and the like), the shown program's
nodes, inputs and outputs, a node's knobs, the library's components and worlds, `-` where it
takes a value out, `without it` where the rest may be left out, and what is typed (any other
argument, a number or a path, is typed). Whole, the command is made as its script line is;
Escape leaves. A command that cannot be made now is dim and says why: nothing to undo or redo,
nothing selected, nothing copied, no program shown, or a step only a script takes (`wait`,
`window`, `shot`).

**The tour.** The command `tour` (in the palette; the empty graph's hint names it) opens a
new program (`new`: its source written, its build empty, not built until it is saved; unless the
one shown is empty) and a window at the bottom left that builds a first
program step by step, up to a picture in the view: each step says what to do and where, in the
library's own words for what it names, and goes on once the program, or how it runs, is as the
step says, however it was done. `do it for me` makes the step's script lines, `back` shows the step
before (it stays until the program changes), `leave` closes it. The tour is a file of steps
(`tours/`), its format in `tour.rs`.

**The toolbar,** left to right:

- 📂 Open: a window of its own (as a pane's window; Esc or closing it closes it, opening
  nothing) holding `New` (a new program's source, written as a
  `new.rs` file, not built yet), the file typed if there is one, the recent files
  and the shipped renderers, by name, every one of them listed there and opened as a copy of
  the structure its program builds. The
  repository records no program as verified correct (its scores are per component), so the list
  marks none. Each file says what it is: a shipped program from what is built in; a source
  of your own is built with cargo and run to be listed, as opening it does: its leading comment, then what it
  is made of (node types, components, input types, devices and APIs it states; with no comment,
  that first); the words typed narrow the list over the path, the comment and what it is made
  of, and Enter opens the first left; a click keys a file, a double click opens it. Beside each file its graph is drawn small, without text:
  its boxes and wires laid out as the canvas lays them, inputs and outputs tinted by their type
  (laid out once, when the file is read; what was read is kept across openings of the picker,
  and a file is read again only when its modification time or size changed). Listed (not as a tree), a header over the list, `order by name | changed | nodes`, orders it: a click orders by that, ascending; again, descending (`picker-sort`; kept with the session as the choice of tree or list is; files not read go last; the tree keeps its own order). Hovering a file shows its card beside the list, in
  the window: the file's whole leading comment, what it
  is made of by facet, and its graph drawn larger, each box with its name where it fits. Once
  the arrows move, the card is of the file they are at, until the pointer moves again. Above the list, chips: every value of what the files
  listed are made of, by facet (node types, components, inputs, devices, APIs: nothing named by
  hand), each with how many files left have it, dimmed at none. The telling facets come first,
  and in each its telling values: those splitting the files most evenly (half having a value,
  best). A facet of more than six values shows six (and any chosen), then `+N`, a chip that opens
  it; `−` folds it again. A click keeps only the files
  having it, another click lets it go, several keep the files having every one, and the words
  typed narrow the list as well. Above the files, `tree | list` (kept with the session): as a
  tree (the default), the files are classed by kinds derived from each program, nothing named by
  hand, rank by rank: how the image comes about (the node type of what feeds the first node
  every input reaches, from where two inputs meet: `query_hits`, `face_hits`, `height_hits`,
  `tiled_hits`), what stands between it and the inputs that reach that node only through it
  (the components fed by those inputs alone, `dense_grid → dda`), where those run (devices,
  APIs stated) and the variant (a reference among them, `post`: nodes after that first node,
  edges `asynchronous`, `late`, `iterated`, with a gate on an edge (`gated`; the edges' own gates, not a name); else `plain`). Each branch shows its name and how
  many files are under it; kinds all its files share are joined into its line. A click or Enter
  opens or folds a branch, Right opens and Left folds it (at a file, its branch). The words
  typed and the chips narrow the tree: branches of no match are gone, the rest open. A file of
  no kind (not read, or `New`) stands at the top. As a list, the files are in their groups as
  before. 📄 Copy: the same files, each opened as a copy: a program of no file (its tab says
  `(copy)`, its tip the file read); 💾 Save is off for it, Ctrl+S and Save as ask for a place,
  and the file read is refused there: a copy never writes it. A shipped renderer is only ever
  opened as a copy; its first edit makes the user's own program of it ([Editing](editing.md)), as Save
  as onto a `.rs` file (the Text pane's `open as my own copy`) does under the name given. A program's source not built in is opened as its
  file: 💾 Save writes its text. Its picker is the same window. The list takes the window's
  room; a path too long even so loses its beginning (`…` in its place), not its end. 💾 Save
  writes the program's source into its file; Save as asks for a path (relative to where the editor
  was started) and says when it replaces a file; Esc or a click beside the question leaves it.
  ⟲ ⟳ undo and redo.
- The open programs as tabs: a dot with the program's state (below), its name, `*` when it has
  unsaved edits, ✖ to close it (it asks first when there are unsaved edits). `+` opens a program
  beside, even one that is open. Hovering a tab gives its path.
- ⏸/▶ (Ctrl+P) pauses and runs every renderer: paused, no frames are asked for and edits do not
  reach the renderers (nothing is compiled, no knob set; the view says it is paused); running
  again applies each program as it then stands. ↻ restarts the shown program's renderer (F5);
  `cap fps` and `want fps` take a frame cap and the rate wanted (a number above 0, empty for none; typed
  as a number under [Knobs](knobs.md) is, a refused value red).
- ⇄ swaps the View and the graph; ⚙ opens the
  [preferences](preferences-and-what-is-kept.md); a notice and the reason a command was refused
  are written at the end.

**A program's state** is the dot on its tab, the line under the canvas's top edge (one row, cut
where it is longer, whole on hover: the canvas does not move when it changes), in the Status
and in the View's tiles. It is one of:

| State | Colour | Says |
|---|---|---|
| running as shown | green | `runs`, and what its outputs leave out, if anything |
| compiling | blue | `compiling…`, and that the old program still runs when it does |
| building | green, a quarter disc in a ring | `runs in its dynamic form; builds under way` |
| not as shown | orange | `does not compile (N reasons); still running the last program that did` |
| nothing runs | orange | `does not compile (N reasons)` |
| failed | red | `failed at NODE: REASON`, with a `↻ restart` button |
