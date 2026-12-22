# The editor

Reference for a person using the editor: what it shows, what each gesture does and what it
keeps. The graph is the document: a graph file, or a copy of a shipped renderer, is what is opened,
edited, saved, run and flown. The shipped renderers are Rust programs built in, known by name
(`spine`); wherever a graph is asked for, one of those names or a graph file's path is given.
Names of parts and graphs in this text are examples of what is typed.

Contents: [Starting it](#starting-it) · [The window](#the-window) · [The canvas](#the-canvas) ·
[Editing](#editing) · [Knobs](#knobs) · [The boundary](#the-boundary) · [The view](#the-view) ·
[Status, Library and Log](#status-library-and-log) · [Keys and gestures](#keys-and-gestures) ·
[Preferences and what is kept](#preferences-and-what-is-kept) ·
[The script hook](#the-script-hook) · [What it does not do](#what-it-does-not-do)

## Starting it

`multirenderer` alone opens the editor as it was left. `multirenderer edit GRAPH...` opens the
graphs named, in place of the graphs that were open; how each was arranged last time (its
node positions, folds, what feeds its inputs, where its outputs go, how it is run and checked)
is applied to it again. The command line's `run`, `show`, `compare`, `time` and `fly` stand
beside it.

What is opened again from the last session: the graphs that had a file or were
copies of a shipped renderer, the one shown, the
flown camera and its speed, the frame cap and the rate wanted, the scales, the docks, the
recent files and which groups of the Status and Library were folded. Graphs with unsaved edits
when an editor ended without closing (a crash, a kill) are opened again with those edits, and
a notice at the top says so; the notice goes with its ✖. A proper end asks first, for each
graph with unsaved edits: Save, Discard or Cancel, and keeps no draft.

With no graph open, the canvas says so and 📂 Open lists what there is.

## The window

A toolbar on top, a centre, and three docks around it: left, right and bottom. The right dock
holds two groups of tabs, one above the other; the others one. Every pane is in exactly one
place: the centre, a group of tabs, or a window of its own.

| Pane | Starts in | Shows |
|---|---|---|
| Graph | the centre | the shown graph's canvas or, by the switch above it, its text |
| View | the right dock, upper | what the open graphs give, flown through |
| Inspector | the right dock, lower | what is selected, in full |
| Knobs | the right dock, lower | every knob of the shown graph, by node, with a filter |
| Post effects | the right dock, lower | the chain of post effects run after the graphs, with their knobs: the editor's setting |
| Status | the right dock, lower | how every open graph runs: speed, placement, builds, checks |
| Keys | the right dock, lower | every key and mouse gesture |
| Library | the left dock | what there is: components, edge types, APIs, worlds |
| Text | the left dock | the shown graph's text, and why it does not compile |
| Log | the bottom dock | what happened, with its time and graph |
| Cost | the right dock, lower | what the shown graph's frame costs, row by row: functions, the rest, unaccounted |
| Explain | the right dock, lower | what the pointer is over, else what is selected, in sentences; with neither, what each mark of the canvas means |
| Inputs | the right dock, lower | every input node of the shown graph, its fields, world and settings, with a filter |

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
of the docks, groups of tabs, the words it takes (`on`/`off` and the like), the shown graph's
nodes, inputs and outputs, a node's knobs, the library's components and worlds, `-` where it
takes a value out, `without it` where the rest may be left out, and what is typed (any other
argument, a number or a path, is typed). Whole, the command is made as its script line is;
Escape leaves. A command that cannot be made now is dim and says why: nothing to undo or redo,
nothing selected, nothing copied, no graph shown, or a step only a script takes (`wait`,
`window`, `shot`).

**The tour.** The command `tour` (in the palette; the empty graph's hint names it) opens an
empty graph (unless the one shown is empty) and a window at the bottom left that builds a first
graph step by step, up to a picture in the view: each step says what to do and where, in the
library's own words for what it names, and goes on once the graph or its program is as the step
says, however it was done. `do it for me` makes the step's script lines, `back` shows the step
before (it stays until the graph changes), `leave` closes it. The tour is a file of steps
(`tours/`), its format in `tour.rs`.

**The toolbar,** left to right:

- 📂 Open: a window of its own (as a pane's window; Esc or closing it closes it, opening
  nothing) holding the picker of an empty graph (`New`), the file typed if there is one, the recent files
  and the shipped renderers, by name, every one of them listed there and opened as a copy of
  the structure its program builds. The
  repository records no graph as verified correct (its scores are per component), so the list
  marks none. Each file says what it is, read from the file: its leading comment, then what it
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
  tree (the default), the files are classed by kinds derived from each graph, nothing named by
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
  before. 📄 Copy: the same files, each opened as a copy: a graph of no file (its tab says
  `(copy)`, its tip the file read); 💾 Save is off for it, Ctrl+S and Save as ask for a place,
  and the file read is refused there: a copy never writes it. A shipped renderer is only ever
  opened as a copy; saving writes graph text, so a Rust program (`.rs`) is refused as a place. Its picker is the same window,
  and so is that of the reference graph. The list takes the window's room; a path too
  long even so loses its beginning (`…` in its place), not its end. 💾 Save writes the shown graph into its file; Save as asks for a path (relative to
  where the editor was started) and says when it replaces a file; Esc or a click beside the
  question leaves it. ⟲ ⟳ undo and redo.
- The open graphs as tabs: a dot with the graph's state (below), its name, `*` when it has
  unsaved edits, ✖ to close it (it asks first when there are unsaved edits). `+` opens a graph
  beside, even one that is open. Hovering a tab gives its path.
- ⏸/▶ (Ctrl+P) pauses and runs every renderer: paused, no frames are asked for and edits do not
  reach the renderers (nothing is compiled, no knob set; the view says it is paused); running
  again applies each graph as it then stands. ↻ restarts the shown graph's renderer (F5); `cap fps`
  and `want fps` take a frame cap and the rate wanted (a number above 0, empty for none; applied
  on Enter or when the field loses focus, Esc takes the typing back, a refused value is red).
- ⇄ swaps the View and the graph; ⚙ opens the preferences (interface scale, text scale, fly
  speed, frame cap, rate wanted); a notice and the reason a command was refused are written at the end.

**A graph's state** is the dot on its tab, the line under the canvas's top edge (one row, cut
where it is longer, whole on hover: the canvas does not move when it changes), in the Status
and in the View's tiles. It is one of:

| State | Colour | Says |
|---|---|---|
| running as shown | green | `runs`, and what its outputs leave out, if anything |
| compiling | blue | `compiling…`, and that the old program still runs when it does |
| building | green, a quarter disc in a ring | `runs in its dynamic form; builds under way` |
| not as shown | orange | `does not compile (N reasons); still running the last graph that did` |
| nothing runs | orange | `does not compile (N reasons)` |
| failed | red | `failed at NODE: REASON`, with a `↻ restart` button |

## The canvas

Above the graph pane, always, a switch: `✏ graph` shows the shown graph's canvas, `📄 text` its
text, editable as in the Text pane (`form text`, `form graph`; per open graph; graphs open as
text when the preference `open graphs as text` is on, `open-as-text on`). Beside a node's,
input's, output's or edge's line, greyed, a note of what the canvas shows of it: first what is
wrong with it and how its edges came out (fused, stored and why, ...); with `all notes` beside
the switch (`notes all`) also its kernel, API and devices, knobs, type and badges, what the last
frame ran of it and what it cost. The notes are painted beside the text, not in it: never saved,
copied or moving the caret; the Text pane shows them too.

The graph is drawn from the input nodes on the left to the output nodes on the right: columns
by the longest path from the inputs (edges marked late, async or iterated do not count), rows
ordered to keep wires short and uncrossed. Wires are routed past the nodes wherever they are,
laid out or moved, while a node is dragged and after alike: from an output port rightwards, into
an input port from the left, through no node, keeping a margin from each; the cheapest way by
length, corners and crossings, in level and upright sections, a step between two level ones
made a 45° diagonal where that is shorter and free; wires along one channel run side by side,
a fixed gap apart (less where the channel is narrower), in the order that crosses least, and a
lone step sits midway between where it comes from and goes to; every corner is an arc of one
radius, smaller only where a section is too short. A node dropped over another's port leaves
the wire through that node by the shortest way out. The wires are routed again only when a
node or a wire changed, on a thread of their own: a frame waits for them a few milliseconds at
most; a larger graph meanwhile keeps the ways of the wires whose ends stayed and draws the others
plainly (out, across halfway, in) until the routing comes; a routing under way is given up
when a newer one is asked. A node that was moved keeps its place;
`tidy` (under
the canvas's top edge, and the script's `tidy`) puts every node back where the layout puts it.
Under the top edge are also the graph's state and `fit`.

**Forms by zoom.** What a node draws, and the room it takes, depends on the zoom: from 0.66 up
all of it (header, ports, knobs, reasons); from 0.5 its header and ports; below, its header
alone, larger, with the ports on its sides. Each form is laid out for itself. The wheel and a
pinch zoom about the pointer (0.05 to 5); dragging the background pans; a double click on the
background, or `fit`, shows the whole graph. A fit never goes below a zoom at which text is
readable (0.75) nor above 1.25; a graph too large for that is shown from its input nodes on.

**A node** is a box. Its header holds its id (a double click renames), its component (a click
opens the picker of components of the same node type), and chips: its kernel (coloured per
kernel, when not the default one), its API and devices when stated (a click picks them). Input
ports are on its left edge, output ports on its right, each a dot in its edge type's colour
with its name; over a port the hint line says its type and what its declaration says. Its knobs are rows
under the ports. Where a function of it is being built, `◔ building` is on its upper edge.
What the last frame ran is marked at the upper left: a box none of whose functions ran (what
they read being as before) is dimmed with `◌ unchanged`; one whose function ran in rounds says
`↻ ×N`, N the most times one of them ran. Run once, a box says nothing.

`🔥 cost` beside `fit` is the heat map: while it is on, the run measures the wall time of each
function a frame runs (the option `time functions`, off by default), and each box is tinted on
one ramp, violet through red to amber, by its share of the frame's measured time, saying below
it its milliseconds and share; a node of several functions shows their sum. The times are
averaged over the last 8 frames measured. A box run on a device says `not measured`, untinted:
its time is not known, never shown as cheap.

**The Cost pane** (🔥 Cost, `show cost`) is the same measuring as a table. Shown, it turns the
measuring on for the shown graph (the run starts again measuring); hidden again (another tab in
front, its dock collapsed) it turns off what it turned on, unless 🔥 had turned it on before.
Its header says the last measured frame's milliseconds (the driver's turn giving it: inputs,
knobs, the renderer's frame, files written, the status asked), the frames per second over the
last second and the share of the frame its rows hold. Its rows, largest first: each function
the frame ran (its milliseconds, its share as a bar, how many times it ran, its node's sum); each
part of the frame outside the functions, each measured: in the program, `set knobs and inputs`,
`feed the producers`, `take finished builds`, `carry values over`, `compare built code` (swap
checks), `give to the producers`, `read the outputs back` (an output whose writer did not run
since it was last read is handed the words read then, not read again; an output nobody shows,
saves or writes every frame is not read back, its last value kept); in the driver, `inputs:
the worlds' and the driven values`, `set changed knobs`, `write outputs to files`, `ask the renderer's
status`, `hand the frame to the renderer and back` (the renderer's frame less its own measured
shot); and `unaccounted`, the frame's time no row holds (scheduling, waits for devices), never
hidden. The rows sum to the frame. A function run on a device says `not measured`; its wait is
in `unaccounted`. A click on a function's row selects its node. The window's own drawing (the
view, the panes) runs beside the frames, on its own thread, and is not a row. A frame in which
nothing changed runs no function: its rows are the parts alone.

**The Explain pane** (💡 Explain, `show explain`) says what the pointer is over, as the hint line
learns it (kept while the pointer is over the pane itself, to be read), else what is selected on the
shown graph's canvas, in sentences: a port, its type, what feeds or reads it and why it has no
connection, then the reasons naming its node; a value's row (on the canvas, in the Knobs pane, the
Inspector or an input node), its value and documentation, its default, the values it takes by name,
who sets it and what a click on its mark does, why it is refused; a node, its component and what the
component's documentation says it is for, each input with its type and what feeds it (or that it
needs a connection, may go without or needs one of its group), each output with its type and what
reads it; a wire, its two ends, its type, when its value arrives (in this frame, late, asynchronous,
iterated) and how it came out compiled with the program's reason; an input node, what feeds it and
each field with who sets it; then every reason naming what is explained. With nothing pointed at or
selected it lists the table below, each mark drawn small by the canvas's drawing beside its meaning:
the canvas, the legend and this document read one table of marks.

**What the marks mean.**

| Mark | Means |
|---|---|
| a red hollow ring on an input port | it needs a connection and has none |
| a grey hollow ring | it may go without one |
| an orange hollow ring | one of its group (`one_of`) is needed, none bound |
| a red hollow ring on a port its component does not declare | a wire names a port its component has not: its type and its need are not known from the component |
| a red outline, `⚠`, red text under the header | a reason names the node (its whole text), or the library refuses its component's description (why) |
| `failed at NODE: REASON` in white | the running program failed in the node |
| a dim knob | it is at its default |
| a bright knob | it differs from its default |
| a wire in its type's colour | the edge carries that type; grey where the type is not known |
| a solid wire | in the frame (also `iterated`, which has a `↻ iterated` badge) |
| a dashed wire | `late` |
| a dotted wire, its dots filled | `async` |
| a red wire with the reason beside it | a reason names the edge |
| a thick wire in its type's colour in a white halo | selected |
| `fused`, `stored`, `compiled in`, `called` | how it came out compiled (hover: the program's reason). `fused`: the reader computes the value in place, its writer's code compiled into its own; the value is still stored for any other reader, and a writer whose every read is fused is not run. `stored`: the writer's value is written to a buffer and the reader reads it from there; the program's reason says why it is not fused. `compiled in`: the value is an open function (only called, never stored, such as one asked along a ray), and its code is compiled into its caller's, running where the caller runs. `called`: the value is an open function, and its caller calls it through the value while the program runs, its code not compiled into the caller's. |
| `fuse`, `apart` | the user's own fusion mark |
| `⛩ N` | N gates on the edge |
| `👁 NAME` | the edge is observed under NAME |
| a white ring around a port while a wire is dragged | the dragged wire fits that port: letting go on it binds it there |
| an arrowhead at a wire's end | the direction the value flows: from the output that gives it to the input that reads it |
| `⏷`/`⏵` and a line over a node's knobs | its knobs (an input or output node's rows) shown (`⏷`) or folded away (`⏵`) behind their count; a click shows or hides them |
| a white outline and a soft white halo around a node | selected |
| a light grey outline around a node | the pointer is over it |
| a white ring around a port's dot | the pointer is over it: a wire is dragged from it |
| a faint white box dragged on the background | let go, it selects the nodes it touches and the wires within it |
| a dark red node, its header redder | the running program failed in it (its failure inside in white) |
| a node dimmed by half | it is left out when compiled: an input nothing reads |
| `◔ building` in green over a node's top, edged in green at 0.6 | code of it is being built |
| `↻ ×K` in orange over a node's top, edged in orange at 0.6 | the last frame ran it K rounds |
| `◌ unchanged` in grey over a node's top, edged in grey at 0.6, the node dimmed | the last frame ran nothing of it |
| a chip at the right of a node's header in its kernel's colour | the kernel it runs (click: choose another) |
| grey chips beside it | the API and the devices it runs on (click: choose), or `reference` |
| a port's name in dark grey and its dot dimmed while a wire is dragged | the dragged wire cannot be bound there |
| a wire from a port to the pointer in its type's colour, a dot at its end | a wire being dragged |
| grey words beside a dragged wire's end, edged in grey at 0.6 | what letting go there does |
| red words beside a dragged wire's end, edged in red at 0.6 | why it cannot be let go on that port |
| a knob's or a field's value in red, red text under its row, on black under what is typed | its value is refused, the text says why; on black, why what is typed is not a value |
| red text under the canvas's top edge | a reason that names nothing drawn |

Badges sit at the middle of a wire where they cover no box; they show at the full form. A wire
dragged lights where it fits, and says beside the pointer what a drop would do or why it cannot.

**Reasons in place.** Every reason the compiler gives is written where it belongs: on the node,
the port, the edge, the knob row, or, where it names nothing drawn, under the canvas's top edge.
Nothing is only on hover. A graph that does not compile is shown as it is, with the program of
the last graph that did compile still running (the state says so).

**The kernels strip** is at the canvas's top: `default kernel = DEVICE` (the host's device, which
the graph cannot change), then each kernel as `kernel NAME = devices` with its colour chip.
Clicking a kernel's name renames it or removes it (a node in a removed kernel stays in it, and
says so); clicking its devices edits them; `+ kernel` adds one by a name and a picker of the
first device.

**Input and output nodes** are boxes of their own shape holding the rows of the boundary (below).
They start folded: one line says who sets what; ⏵ opens, ⏷ folds, and every fold is kept.

## Editing

Every change is an edit of the graph's text, exactly as asked: nothing is filled in, dropped or
rewritten. All edits of a graph are on one undo stack (Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y). Any
edit other than a knob compiles the graph anew on the renderer's thread (the window does not
stall); the new program replaces the old one when it gave its first frame.

**On the canvas** (the full list of keys and gestures is under [Keys and
gestures](#keys-and-gestures)):

- *Wires.* Drag from an output port to an input port, or the other way, to bind. A port already
  bound is rebound (one edge per input, except that a wire which closes a cycle is bound beside
  the first as an iterated edge). Drag a wire's end off its port and drop it on nothing to
  unbind. Drop a new wire on empty canvas to open the picker of components with a port it fits,
  and make a node there, bound. Esc lets go of the wire.
- *Pickers.* One widget for every list of choices (components, stored types, outputs, kernels,
  APIs, devices, graph files, worlds, where an output goes, the reference graph): a filter field
  with the keyboard in it (words, each anywhere in an entry, any case), entries grouped (components
  by node type), an entry's documentation in its tip, ✔ at what is chosen now. What cannot fit comes
  last, dim, with the reason in words, and so does a component whose description the library
  refuses, with the library's reason; picking it still makes the edit, and the compile says what
  is wrong. Up, Down, PageUp, PageDown move (in the tree of graph files Left and Right fold and
  open), Enter or a click picks, Esc closes. The pickers of graph files are a window of their
  own (📂 Open above); the others open where they were asked for.
- *A component changed.* Click a node's component: another of the same node type is picked, and
  the knobs it does not declare and the edges at ports it has not are dropped, which the log
  says; an output node at a port it has not stays and says so.
- *Background menu* (right click): add a node, add an input node (its type is picked), add an
  output node (what it shows is picked), paste.
- *Node menu:* component, kernel, API and devices (each a picker; devices only where the
  kernel has several or some are stated), rename, copy, duplicate, remove (an output node has no
  copy or duplicate). An input node's menu has its type; an output node's, what it shows.
- *Edge menu:* timing and fusion, one entry per word a script has for them, each labelled
  with its word and what it is (`late: handed on to the next frame`; an edge has one mark, so
  a timing takes the place of a fusion mark and back), the edge's own knobs and each gate's knobs as rows, add a gate, a gate's ✖, `observe as` a name,
  `show in the view`, `to X.port instead` / `from X.port instead` for the other ports the edge
  fits, remove.
- *Port menu:* on an output port, `output` (an output node of it) and `show in the view`; on any
  port, each wire there moved to another port it fits, or unbound.
- *Selecting.* A click selects, Shift+click adds or takes away, Shift+drag on the background
  selects what a rectangle holds; dragging a selected node moves all that is selected.
- *Copy, paste, duplicate, delete.* Ctrl+C copies the selected nodes with the kernels they use,
  the edges among them and the output nodes showing them, as graph text on the clipboard.
  Ctrl+V pastes text from the clipboard (from here or another editor), renaming what is named
  alike with a number; the right-click paste puts it at the pointer. Ctrl+D duplicates;
  Delete removes the selection with its edges. These keys are the window's while a text is
  not being typed; a tile that has the keyboard keeps its own keys.
- *The Text pane.* The graph's text, editable: Apply (Ctrl+Enter) reads it as one edit, Revert
  gives the graph's text back; a text that does not read is refused with its error in red, and
  the graph stays as it was. When the graph changed meanwhile the pane says so.
- *The Inspector.* What is selected in full: a node's component, node type, placement (kernel,
  devices and API asked for, what it runs in), ports with what is bound, knobs; an edge's type,
  timing, fusion, whether observed, knobs, gates and how it came out; nothing selected: the
  graph's own page (below).
- *The Knobs pane.* Every knob of the shown graph without searching the canvas: a heading per
  node (its name and component), per edge and per gate that has knobs, the rows under it as the
  inspector draws them (below). A change there is the same edit as on the canvas, undone alike.
  The filter on top keeps the headings and knob names that have each of its words.
- *The Inputs pane.* Every input node of the shown graph without searching the canvas: a
  heading per input (its name, type and what feeds it, as a folded node says it), its lines
  under it as the inspector draws them (the boundary, below): each field with its mark, the
  world, the world's settings, paused, `empty value`, `not read`. A change there is the same
  command as on the node, undone alike. The filter on top keeps the headings and the lines
  that have each of its words. `show inputs` brings it in front.

## Knobs

Wherever values are listed (node knobs, input fields, world settings, an edge's and a gate's
knobs, features, compile options) they are rows: a mark that says who sets the value (empty
where nothing applies), the value, the name (its documentation on hover). A knob with declared
modes is a menu of their names; on/off is a tick; a number is a text field. A number applies
on Enter or when the field loses focus, never per keystroke; Esc takes the typing back. A value
that differs from its default is bright, one at its default dim; right-click on a row opens
`back to default`. A refused value stays in the field, red, with the reason under the row, until
it is changed.

**What a live change does.** A node's knob is set on the running program: the node is remade and
code holding its values rebuilt (the node shows `◔ building` meanwhile), and the value is written
into the graph. The remade node's state starts over, as at the first frame: the program says which
input nodes it reads, and the worlds feeding them give their first value again (the whole
world) in the same frame, also while paused. Nothing is compiled anew when a node's knobs are all that changed. The other
knobs (an edge's, a gate's, an input field typed in the graph, a feature's among them) are
edits that compile the graph anew. A change of a world, a world's setting, the isolation or a compile
option also compiles anew.

## The boundary

The editor owns what is beyond the graph: what each input node is fed and where each output
goes.

**An input node** shows its name, its type and a row per field of its type. The mark in front
of a field says who sets it:

| Mark | Who sets the field |
|---|---|
| 🔒 | the value typed, kept in the graph's text as `field=value` |
| ✈ | flown: follows the camera flown in the View (all graphs share one) |
| ⛶ | follows the view: the size of the graph's first tile, once a resize rested 150 ms |

A click on the mark switches between what drives the field and 🔒; the field then holds the
value it had. At a first open, viewpoint fields are flown and size fields follow the view.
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
editable; `run`: `isolation` (a thread of its own, or a worker process, whose crash of any kind
leaves the editor running) and the compile options with their documentation (`fuse`, `builds`
in the background or waiting, `swap checks`, `for this machine`, `gates async`, `skip
unchanged`, `join rounds on device`, `write changed words`); `checked`:
`check` (the first frame after each compile is compared with a reference renderer, on a thread
of its own, given every value the worlds gave), `reference` (a picker: the default, or a graph
file), `check now` (C in the View) and its result: for each output the share equal to the
reference and each kind of difference with its count and largest, and for each corner case the
graph's nodes state what was done: the mode the reference's knobs were set to, who disagrees on
it (the reference's value stays), or that no reference node declares it. The result is also
in the tile and the log. A worker process tells its reasons with their places like a thread does.

## The view

A tile per output that goes to the view and per observed edge shown, of every open graph, side
by side. A tile shows its value scaled to fit, and in its corner: graph, output name and type;
frames per second and the frame time; the graph's state when it is not plain `runs` (a failure
whole, with `↻ restart`); what the output leaves out; the share equal to the reference after a
check; the element under the pointer (each field of it by name and value). O hides these texts.

**Flying.** A click on a tile gives it the keyboard (it says so, with the speed). W A S D fly
ahead, left, back and right; Space up, Shift down, Ctrl five times as fast; the wheel changes
the speed; dragging with any button, or the arrow keys, looks around. Esc leaves a fullscreen,
then the large tile, then gives the keyboard back. 1 to 9 or Tab show one tile large and
all again; Z shows one frame pixel per screen pixel (cropped) or scaled to fit; R restarts the
tile's renderer; C checks the frame shown; P holds the worlds' values. Ctrl+S is "save" except
while a tile has the keyboard.

**Looking inside.** A tile's menu (its upper right corner) says how its value is shown:

- `image`: the picture its type's observer makes; the default where there is one;
- a **field** of the elements of a value written over a grid, each field its type declares (a
  type that declares none gives its words, each as an unsigned and as a float), mapped through
  one colour ramp (Turbo) from 0 to a maximum. The maximum is typed (`max`) or, by default, the
  99th percentile of the frame's finite values (`max from each frame` goes back). Above the
  maximum is white, below 0 black, a value that is not finite magenta. A whole-number field
  with few values in a frame is shown as categories; `a ramp instead of categories` changes
  that. The legend shows the ramp with its ends, and marks the value of the element under the
  pointer;
- `table`: a set of items: how many, and rows with a column per field, drawn on demand.

The choice and the maximum are kept per graph and output. An open value (no stored form) says
it cannot be shown, and why. `save picture` writes the tile as it is shown, with the words of the
value beside it, into `runs/`. `remove the tile` sends the output nowhere; for an observed edge
it can also stop observing.

**Observing an edge.** `show in the view` on an edge adds `observe NAME` to the graph (an edit
like any other) and gives it a tile; what is observed takes no part in the check. On an output
port it uses an output node or an edge of the port that there is, and adds an output node where
there is neither.

## Status, Library and Log

**Status.** For each open graph, foldable, its name and state; each group below is foldable
and remembered. `What follows is of the last graph that compiled` appears when the shown graph
does not compile. The groups: `what is wrong` (where, why); `frames` (per recent period: frames
per second, mean, 99th percentile, worst, count, and a plot of the last 10 seconds with the rate
wanted marked); `against the rate wanted` (the judgements per circumstance: speed, lateness,
interval); `counts` (device waits, functions run and units run in the last frame, bytes passed
on and pieces dropped by gates); `asynchronous values` (arrived and replaced); `devices`; `placement` (each node's
component, kernel and what it runs in); `builds` (function, API, when, seconds, size, how;
failures and those under way); `swap checks`; `joining parts` (of the graph's groups, where there are any); `features` (per output: supported, left out,
unsupported); `edges` (how each came out; folded at first); `builds kept on disk` (per
API, with the limit, and `clear`); `check against the reference` (per output, the equal share
and each kind of difference; the corner cases). A node's or edge's name in a table selects it on the canvas.

**Library.** What there is, filtered by words typed (each anywhere): components by node type
with their form, ports, knobs (default, modes, documentation), APIs they have code for and
recorded scores (`records/node-scores` found as the shipped graphs are, wherever the editor
was started); the node types (what each takes and gives, optional functions, parts given
on demand, the fields it states); edge types; APIs (with the device slots reached here and, for
each, the device's name); worlds (what they feed, their settings). Dragging a component onto
the canvas adds a node of it there.

**Log.** Every event with its time in seconds, graph, kind and text, newest at the bottom.
The kinds are `compiled`, `reasons`, `refused`, `failures`, `restarts`, `builds`, `swaps`,
`checks`, `files`, `commands` and `other`, each with a tick to show or hide it. `copy` puts the
lines shown on the clipboard. A line that names a node or edge, a click selects it on the canvas
(showing its graph). Reasons, refused knobs and failures are red.

## Keys and gestures

The Keys pane lists the same table. `Ctrl` is the platform's command key. Runs names the
commands of the script (below) a gesture runs; the palette shows a command's keys from this
column, and so do the toolbar's tips.

Every tip of the editor follows one rule: shown after a short rest of the pointer, it is laid
out beside what it describes, never over it: a row of a menu or picker has its tip beside the
whole menu (right of it, else left), over none of its rows; anything else has it below its
own rectangle, else above. The canvas draws no tip: what its node, port, wire or fold would
say, and a component dragged from the library, is said by the hint line.

Along the canvas's bottom edge, the hint line names what the pointer is over (a node with its
component and description, a port with its type and notes, a wire with its type, what the
program says of it and why it is wrong, the background) and lists the canvas's
gestures of this table made there; holding Shift, Alt or Ctrl lists those made with it (and
the window's), and the line says which modifiers make more there. While a wire is dragged it
names the port or the background under the pointer and what letting go there does, or why a
port does not fit. Along a tile of the view's bottom edge, under the pointer or with the
keyboard, it lists the view's gestures, its keys only while the tile has the keyboard. A tab
resting under the pointer says what its pane is and the table's gestures of a tab. Over a value's
row (on the canvas or in a pane), the line along that pane names the row and lists the table's
gestures of values: those of its mark over the mark, Enter and Esc while a value is typed. Over
an entry of a picker the line along the picker lists the picker's gestures; over a name in the
status, the log or the cost, or a component of the library, the line along the pane lists the
lists' gestures made there. The gap beside a dock lists its gestures as it rests. An
empty graph says in the canvas's middle how to begin: the background's
menu (add a node, add an input node), a component dragged from the library, 📂 Open, the
palette's `tour`. The
Knobs, Inputs and Log panes with nothing to list say what they would list and how it gets there.

**Everywhere**

| Key or gesture | Does | Runs |
|---|---|---|
| Ctrl+S | save the shown graph (not while a tile has the keyboard) | `save` |
| Ctrl+Z | undo | `undo` |
| Ctrl+Shift+Z, Ctrl+Y | redo | `redo` |
| F5 | restart the shown graph's renderer | `restart` |
| Ctrl+W | pick the world feeding the shown graph's inputs | `world` |
| Ctrl+P | pause every renderer (no frames, edits wait), or run it again | `pause`, `run` |
| F11 | the active pane (pressed in last) fullscreen, or not | `fullscreen` |
| Ctrl+Plus, Ctrl+Equals | a larger interface | `scale` |
| Ctrl+Minus | a smaller interface | `scale` |
| Ctrl+0 | the interface at its own size | `scale` |
| Ctrl+K | the palette: every command, found by words typed | `palette` |

**Panes**

| Key or gesture | Does | Runs |
|---|---|---|
| left drag | a tab: among the tabs of its group or another; to another dock; over the centre, into a window of its own | `tab`, `dock` |
| right click | a tab: where its pane can go |  |
| rest | a dock's strip: shows the dock until the pointer leaves |  |
| left click | a dock's strip: opens the dock | `collapse` |
| left drag | the gap beside a dock: its size | `dock-size` |

**The graph's canvas**

| Key or gesture | Does | Runs |
|---|---|---|
| left click | select a node or wire; on the background, none | `pick` |
| Shift+left click | select it too, or not any more | `pick-also` |
| Shift+left drag | on the background: select what a rectangle holds |  |
| left drag, middle drag, right drag | on the background: move the view | `look` |
| wheel, pinch | zoom about the pointer | `zoom` |
| left double click | on the background: the whole graph | `fit` |
| left drag | a node: move it and what is selected with it | `move` |
| left double click | a node: rename it | `rename-node` |
| left drag | from a port or a wire's end: bind, rebind; dropped on nothing, unbind or a new node |  |
| Escape | let go of the wire dragged |  |
| right click | what can be done with a node, wire, port or the background | `menu` |
| Delete | remove what is selected | `delete` |
| Ctrl+C | copy what is selected | `copy` |
| Ctrl+V | paste what was copied | `paste` |
| Ctrl+D | another of what is selected | `duplicate` |

**A tile of the view**

| Key or gesture | Does | Runs |
|---|---|---|
| left click | gives the tile the keyboard, for the keys below |  |
| left drag, right drag, middle drag | look around |  |
| wheel | the speed flown at | `speed` |
| W | fly ahead | `fly` |
| S | fly backwards | `fly` |
| A | fly to the left | `fly` |
| D | fly to the right | `fly` |
| Space | fly up | `fly` |
| Shift | fly down | `fly` |
| Ctrl | held: five times as fast |  |
| Left | turn left | `fly` |
| Right | turn right | `fly` |
| Up | look up | `fly` |
| Down | look down | `fly` |
| 1, 2, 3, 4, 5, 6, 7, 8, 9 | that tile large, or all | `large` |
| Tab | the next tile large | `large` |
| Z | one frame pixel per screen pixel, or scaled to fit | `exact` |
| O | the tiles' texts, or not | `overlays` |
| P | hold the worlds' values, or let them go on | `hold` |
| C | check the frame shown against the reference renderer | `check` |
| R | restart the tile's renderer | `restart` |
| Escape | leave fullscreen, the large tile, then give the keyboard back | `dismiss` |

**Values and names typed**

| Key or gesture | Does | Runs |
|---|---|---|
| left click | type a value, or change it where there are few |  |
| left click | a field's mark: typed, or what drives it |  |
| Enter | set what was typed (so does a click elsewhere) |  |
| Escape | leave it as it was |  |
| right click | back to its default |  |

**A picker**

| Key or gesture | Does | Runs |
|---|---|---|
| Down | the next entry |  |
| Up | the one before |  |
| PageDown | a page on |  |
| PageUp | a page back |  |
| Left | in the tree of graph files: fold the branch (at a file, its branch) |  |
| Right | in the tree of graph files: open the branch |  |
| Enter, left click | pick the entry | `choose` |
| Escape | close it |  |

**The graph's text**

| Key or gesture | Does | Runs |
|---|---|---|
| Ctrl+Enter | the graph as the text says, as one edit | `replace` |

**The status, the library, the log**

| Key or gesture | Does | Runs |
|---|---|---|
| left click | a node's or edge's name, a line of the log naming one: select it on the canvas | `pick` |
| left drag | a component of the library: onto the canvas, a node of it there | `add-at` |

## Post effects

The chain of post effects (which ones, in what order, their knobs) is a setting of the editor,
not of a graph. The Post effects pane lists it in order: per effect its component, buttons moving
it earlier or later and removing it, and its knobs as rows like every other knob's. `add an
effect` offers the components refining a value of a type the shown graph's outputs give (the
type its output carrying an input is of).

## Preferences and what is kept

⚙ in the toolbar opens the preferences: what the kept files hold that the user sets. The
interface scale (also Ctrl+Plus, Ctrl+Minus, Ctrl+0) and, apart from it, the text scale (text
styles only), each from 0.5 to 3, `Reset` setting both to 1; the fly speed; the frame cap and the
rate wanted, each turned on (at 60 and 30 at first) or off; the hint line, on at first (kept
with the session as `hints off` when turned off); open graphs as text, off at first (kept as
`open-as-text on`; the text's `all notes` is kept as `notes all`). The chain of post effects is
kept with the session, a line `effect NAME KNOB=VALUE ...` per effect in order; no graph holds it.

What is kept is in the configuration directory: `$MR_EDITOR_CONFIG` if it is set, else
`multirenderer/` in `$XDG_CONFIG_HOME` (or `$HOME/.config`), on Windows in `%APPDATA%`.

| File | Holds |
|---|---|
| `scales` | the interface and text scales |
| `docks` | each pane's place, the tabs in front, collapsed docks, sizes |
| `recent` | the recent graph files |
| `sections` | the groups of the Status and Library opened and folded |
| `session` | the open graphs and how each is arranged, fed, run, checked; the camera, speed, cap, rate; the graph files listed or as a tree |
| `drafts/` | per running editor: the text of graphs with unsaved edits, and a lock |
| `editor.ron` | the window's place and size (with none kept, the window opens at 80 % of its screen) and how far panes are scrolled |

Each file is lines of text; one that does not read is ignored and the log says so. A file is
written when what it says has changed, at most once a second. A draft whose editor's lock is
free is of an editor that ended without closing, and the next editor to start opens it again.
A script keeps nothing unless `MR_EDITOR_CONFIG` is set.

## The script hook

`MR_EDITOR_SCRIPT=FILE` plays a script: one command per line, blank lines and lines starting
with `#` skipped. The commands are those the interface gives, acting on the graph shown, plus
waits, `window`, `shot` and `quit`; they are for checks and for showing how things look.
`MR_EDITOR_SECONDS=N` closes the editor after N seconds. A line that is no command refuses the
script whole before the window opens; a command that cannot be made is said in the log and on
the error output, and the script goes on. In arguments, `-` takes a value out (its default, or
none); `ITEM` is `node ID`, `input NAME`, `output NAME` or `edge A.out B.in`; `A.out` is a node's
port (a bare name is an input node); a node's or a kernel's devices are comma-separated.
A `PATH` read is a graph file's or a shipped renderer's name (always opened as a copy).

| Command | Arguments | Does |
|---|---|---|
| `open` | `PATH` | show the graph in that file, opening it if it is not open |
| `open-beside` | `PATH` | open the file another time, beside the one open |
| `open-copy` | `PATH` | open the file as a copy: no file of its own, saving asks where and never writes that file |
| `new` |  | an empty graph |
| `select` | `GRAPH` | show the open graph of that name |
| `save` |  | save the shown graph in its file |
| `save-as` | `PATH` | save the shown graph in another file |
| `close` |  | close the shown graph (asks first when it has unsaved edits) |
| `discard` |  | close the shown graph, its unsaved edits dropped |
| `undo` |  | undo the last edit of the shown graph |
| `redo` |  | redo it |
| `restart` |  | restart the shown graph's renderer |
| `pause` |  | stop every renderer asking for frames and following edits |
| `run` |  | let them ask again, each graph as it now stands |
| `hold` | `on/off` | hold the worlds' values, or let them go on |
| `show` | `PANE` | bring a pane in front, opening its dock |
| `front` | `PANE` | bring a pane in front of its tabs |
| `dock` | `PANE PLACE` | take a pane to left, right, right-lower, bottom, centre or window |
| `tab` | `PANE GROUP N` | put a pane's tab in a group of tabs, before its N-th (from 0) |
| `collapse` | `SIDE on/off` | make a dock (left, right, bottom) a strip, or open it |
| `dock-size` | `SIDE SHARE` | a dock's share of the window |
| `split` | `SHARE` | the upper right tabs' share of the right dock |
| `swap` |  | the view and the graph change places (the toolbar's arrows) |
| `scale` | `N` | the interface scale (0.5 to 3) |
| `text-scale` | `N` | the text scale beside it (0.5 to 3) |
| `picker` | `tree/list` | graph files shown as a tree of their kinds, or listed |
| `picker-sort` | `name/changed/nodes up/down` | the listed graph files ordered by name, last change or number of nodes |
| `hints` | `on/off` | the hint line along the canvas and the view shown, or not |
| `form` | `text/graph` | the shown graph in the graph pane as its text or its canvas (the switch above the pane) |
| `open-as-text` | `on/off` | graphs opened shown as their text in the graph pane, or as their canvas |
| `notes` | `all/first` | the text form's notes: all the canvas shows of each line, or what is wrong and how the edges came out |
| `preferences` | `on/off` | the preferences window |
| `heard` |  | take the notice of a start away |
| `chain-add` | `NAME` | the component NAME at the end of the chain of post effects run after the graphs (the editor's setting) |
| `chain-remove` | `N` | the chain's Nth post effect taken out (from 0) |
| `chain-move` | `N N` | the chain's post effect at the first place moved to the second |
| `chain-knob` | `N NAME VALUE` | a knob of the chain's Nth post effect set (`-`: back at its default) |
| `pick` | `ITEM or -` | select one item (`-`: none); `ITEM of GRAPH` shows that graph |
| `pick-also` | `ITEM` | select another beside what is selected |
| `delete` |  | remove what is selected |
| `move` | `ITEM X Y` | put an item's top left corner at a place of the canvas |
| `fold` | `ITEM on/off` | fold an item's knobs (an input's fields) away, or open them |
| `tidy` |  | lay every node out anew |
| `add-at` | `COMPONENT X Y` | a node of a component at a place, as one dragged from the library |
| `section` | `KEY on/off` | open or fold a group of the status or the library |
| `filter` | `WORDS` | the words the library's entries must have |
| `log-kind` | `KIND on/off` | show the log's lines of a kind, or not |
| `copy-log` |  | copy the log's lines shown |
| `clear-builds` |  | remove every build kept on disk |
| `zoom` | `N [ITEM]` | show an item, or the graph, in the canvas's middle at a zoom |
| `look` | `X Y ZOOM` | show a point of the canvas |
| `fit` |  | the whole graph, until the next |
| `ask` | `WHAT [filter WORDS]` | open a picker (component, input, kernel, api, world, ...) |
| `choose` | `KEY` | pick an entry of the open picker by its key (`-`: none stated) |
| `menu` | `WHERE` | open a menu: background X Y, node, input, output, edge, out A.out, in B.in |
| `dismiss` |  | close the open picker or menu |
| `palette` | `[COMMAND ...]` | the palette: every command with what it does and its key; the words of one asked for in turn |
| `connect` | `A.out B.in` | bind as a wire dropped on an input does (what is there gives way) |
| `rewire` | `A.out B.in C.out D.in` | take an edge to other ends likewise |
| `drag` | `WHAT X Y or -` | hold a wire at a place of the canvas (`-`: let it go, nothing done) |
| `copy` |  | copy what is selected |
| `paste` | `[X Y]` | paste what was copied, at a place if given |
| `duplicate` |  | another of what is selected |
| `cap` | `FPS or -` | the frame cap (`-`: none) |
| `want` | `FPS or -` | the rate wanted (`-`: none) |
| `fly` | `AHEAD RIGHT UP YAW PITCH` | move and turn the pose flown (lengths, radians) |
| `speed` | `N` | the speed flown at |
| `large` | `N or -` | show tile N large (`-`: all) |
| `fullscreen` | `on/off` | the active pane fullscreen, or not |
| `exact` | `on/off` | one frame pixel per screen pixel, or scaled to fit |
| `overlays` | `on/off` | the tiles' texts, or not |
| `add-node` | `ID COMPONENT` | add a node |
| `remove-node` | `ID` | remove a node with its edges |
| `rename-node` | `ID NEW` | rename a node |
| `duplicate-node` | `ID NEW` | a copy of a node under another id |
| `component` | `ID COMPONENT` | change a node's component |
| `kernel` | `ID KERNEL or -` | put a node in a kernel (`-`: the default one) |
| `api` | `ID API or -` | state a node's API (`-`: none) |
| `on` | `ID DEV,DEV or -` | state the devices a node runs on (`-`: none) |
| `knob` | `ID NAME VALUE or -` | set a node's knob (`-`: its default); VALUE is a number or the name of one of the knob's modes |
| `bind` | `A.out B.in` | add an edge (a bare name is an input node) |
| `unbind` | `A.out B.in` | remove an edge |
| `rebind` | `A.out B.in C.out D.in` | take an edge to the last two ends |
| `timing` | `A.out B.in T` | in-frame, late, async or iterated |
| `fusion` | `A.out B.in F` | rules (none), fuse or apart |
| `edge-knob` | `A.out B.in KNOB VALUE or -` | set an edge's knob |
| `add-gate` | `A.out B.in` | add a gate to an edge |
| `remove-gate` | `A.out B.in N` | remove gate N (counted from 0) |
| `gate-knob` | `A.out B.in N KNOB VALUE or -` | set a gate's knob |
| `observe` | `A.out B.in NAME or -` | observe an edge under a name (`-`: stop) |
| `add-kernel` | `NAME DEV,DEV` | add a kernel with its devices |
| `remove-kernel` | `KERNEL` | remove a kernel |
| `rename-kernel` | `KERNEL NEW` | rename a kernel |
| `devices` | `KERNEL DEV,DEV or -` | a kernel's devices |
| `add-input` | `NAME TYPE` | add an input node |
| `remove-input` | `INPUT` | remove an input node |
| `rename-input` | `INPUT NEW` | rename an input node |
| `input-type` | `INPUT TYPE` | change an input node's type |
| `input-field` | `INPUT FIELD VALUE or -` | type a field of an input node into the graph |
| `add-output` | `NAME A.out` | add an output node showing a port |
| `remove-output` | `OUTPUT` | remove an output node |
| `rename-output` | `OUTPUT NEW` | rename an output node |
| `output-from` | `OUTPUT A.out` | what an output node shows |
| `lock` | `INPUT FIELD [VALUE]` | make a field the value typed (the one it has, or the one given) |
| `drive` | `INPUT FIELD` | what drives a field again (the pose flown, the size of the view) |
| `world` | `WORLD` | the one world: it feeds every input of the graph it can feed |
| `setting` | `WORLD NAME VALUE or -` | set one of a world's settings |
| `goes` | `OUTPUT WHERE` | where an output goes: view, nowhere or file PATH |
| `show-as` | `OUTPUT HOW or -` | image, by FIELD, table or `-` (as its type is): how a value is shown |
| `max` | `OUTPUT FIELD VALUE` | a ramp's largest value (`-`: the 99th percentile of each frame) |
| `show-edge` | `A.out B.in` | observe an edge and show it in the view |
| `show-port` | `A.out` | show what an output port hands on |
| `save-picture` | `OUTPUT PATH` | save a tile as it is shown, and beside it the value's words |
| `point` | `TILE X Y or -` | show the element at a pixel of a tile (from 0) as if pointed at |
| `write` | `OUTPUT on/off` | whether an output's file is written every frame |
| `write-one` | `OUTPUT` | write the frame shown to the output's file |
| `isolate` | `thread/process` | how the graph is run |
| `option` | `OPTION VALUE or -` | a compile option |
| `check` | `on/off/now` | the check after each compile; `now`: of the frame shown |
| `reference` | `PATH or -` | the reference graph (`-`: the default) |
| `describe` | `TEXT` | the graph's description (`\n` ends a line) |
| `insert` | `TEXT` | add a graph's text to what is there (`\n` ends a line) |
| `replace` | `TEXT` | the graph as that text says (`\n` ends a line) |
| `wait` | `N/compiled/SECONDS s` | N frames; until all graphs compiled or failed; that long |
| `window` | `W H` | ask for that window size |
| `shot` | `PATH` | save the window as a PNG |
| `quit` |  | close the editor, unsaved edits dropped |
| `tour` | `[do/back/leave]` | a guided first graph, step by step; do: the step done for you; back; leave |

## What it does not do

- It does not try every choice before offering it: a choice that fits by type may still not
  compile, and the compile after the edit says so.
- It has no fix-it buttons.
- It shows no preview of a choice on hover.
- It has no HDR output and no game controller input.
- It has no plan, benchmark or tuner panes: `time --judge`, `scores` and `fuzz` stay on the
  command line.
