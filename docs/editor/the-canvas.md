## The canvas

Above the graph pane, always, a switch: `✏ graph` shows the shown graph's canvas, `📄 text` its
text, editable as in the Text pane (`form text`, `form graph`; per open graph; graphs open as
text when the preference `open graphs as text` is on, `open-as-text on`). Beside a node's,
input's, output's or edge's line, greyed, a note of what the canvas shows of it: first what is
wrong with it and how its edges came out (fused, stored and why, ...); with `all notes` beside
the switch (`notes all`) also its unit, API and devices, knobs, type and badges, what the last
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
opens the picker of components of the same node type), and chips: its unit (coloured per
unit, when not the default one), its API and devices when stated (a click picks them). Input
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
| a chip at the right of a node's header in its unit's colour | the unit it runs (click: choose another) |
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

**The units strip** is at the canvas's top: `default unit = DEVICE` (the host's device, which
the graph cannot change), then each unit as `unit NAME = devices` with its colour chip.
Clicking a unit's name renames it or removes it (a node in a removed unit stays in it, and
says so); clicking its devices edits them; `+ unit` adds one by a name and a picker of the
first device.

**Input and output nodes** are boxes of their own shape holding the rows of the boundary (below).
They start folded: one line says who sets what; ⏵ opens, ⏷ folds, and every fold is kept.
