## Beside the lines

Right of the code, scrolling with it, stands what each line makes, by the
place the structure recorded (which moves with the text as it is typed): a node, input, output or
unit in a row at its line, those of several calls in one line under each other, each led to from
its line; what one call makes several times (a loop) side by side.
The row has its name, its component `⏷` (an input its type, an output what it shows, a unit its
devices), `⚠` with the reason where one names it, its time (`🔥 cost` above measures it), whether
it is being built and how often the last frame ran it, `⬅` what it reads and `➡` who reads it, the
unit, API and devices it states, and its knobs, bright where not at their default. A row longer
than its room is cut: a click on the name selects the node and opens it in full. Then its reasons,
its placement, each port with its edges and its knobs as rows stand under the name.

- *The component*, and in full the unit, the API and the devices: a click opens the picker.
- *What it reads and who reads it*: a click goes to the line making that, and selects it.
- *An edge*, at a port: `👁` observes it and shows it in the view (`not 👁` where its value has no
  stored form, the tip says so), `👁 NAME` ends that, `…` is its menu (timing, fusion, knobs,
  gates, `observe as`).
- *A knob*: its row is that of every other pane.
- *The name*, by the right button: the node's menu; `rename` is typed in place.

**What one call makes several times** (a loop, a helper called more than once) stands under one row
with its count, `▼ 3 ×`, side by side in the order made, each with its knobs, time and errors, as
many in a row as there is room for. More than four are folded into that row, `⏵ 50 ×`: it has their
time summed, `◌ unchanged` where the last frame ran none of them and `⚠` where a reason names any. A
click on the arrow opens or folds them. A click on the count selects them all, and their knobs stand
under it: one set there is set on each, one edit; `≠` before a knob says that they differ, the first
one's value shown. A click on the name of one selects it, all of it under its row of them, its knobs
its own. The row is marked `by hand`, the tip with the place and the reason: the knobs are live, and
the source is edited for the rest, how many there are among it; a click on it goes to the line. The
source saved with another count is built and swapped in, and what it makes now stands there, the
knobs set live kept. What another file makes is listed above the code with its file and line. A
reason that names a node, an edge or a unit stands at the line that makes it, as a build's
diagnostic does.

Nothing of an edit made here is only here: each is a command, written into the source ([Editing](editing.md)).

**What the last frame ran.** A node none of whose functions ran (what they read being as before)
says `◌ unchanged`; one whose function ran in rounds says `↻ ×N`, N the most times one of them ran.
Run once, it says nothing.

**What it costs.** While `🔥 cost` over the text is on, the run measures the wall time of each
function a frame runs (the option `time functions`, off by default), and each node says its
milliseconds and its share of the frame's measured time; a node of several functions says their
sum. The times are averaged over the last 8 frames measured. A node run on a device says
`not measured`: its time is not known, never shown as cheap.

**The Cost pane** (🔥 Cost, `show cost`) is the same measuring as a table. Shown, it turns the
measuring on for the shown program (the run starts again measuring); hidden again (another tab in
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
learns it (kept while the pointer is over the pane itself, to be read), else what is selected in the
shown program, in sentences: a port, its type, what feeds or reads it and why it has no
connection, then the reasons naming its node; a value's row (beside the lines, in the Knobs pane, the
Inspector or the Inputs pane), its value and documentation, its default, the values it takes by name,
who sets it and what a click on its mark does, why it is refused; a node, its component and what the
component's documentation says it is for, each input with its type and what feeds it (or that it
needs a connection, may go without or needs one of its group), each output with its type and what
reads it; an edge, its two ends, its type, when its value arrives (in this frame, late, asynchronous,
iterated) and how it came out compiled with the program's reason; an input node, what feeds it and
each field with who sets it; then every reason naming what is explained. With nothing pointed at or
selected it lists the table below, each mark as it is drawn beside its meaning: what is drawn beside
the lines, the legend and this document read one table of marks.

**What the marks mean.**

| Mark | Means |
|---|---|
| a grey ground behind a node, input, output or unit and all of it | selected |
| a line of the source on orange | it makes what is selected |
| a line of the source on red, red words after it | a reason names what the line makes, or the build fails at it |
| a red `⚠` before a name | a reason names it (hover: the reasons; selected, they stand under it) |
| a grey `ℹ` before a name | two of its inputs are expected to be of the same data, and nothing guarantees it (hover: what each is of; selected, it stands under it): it works on what it is given |
| a component in red | the library has none of that name |
| an edge's other end in red, red words after it | a reason names the edge |
| `by hand` | it is changed in the source's text alone (hover: why; a click goes to the line) |
| `⏷` | what stands before it is chosen: a click lists the others |
| `⬅` | what it reads follows: a click goes to the line making that |
| `➡` | who reads it follows: a click goes to the line making that |
| a port's name or an input's type in its type's colour | each type has one colour; grey where the type is not known |
| `👁 NAME` | the edge is observed under NAME: a click ends it (`👁` alone: a click observes the edge) |
| a dim knob | it is at its default |
| a bright knob | it differs from its default |
| a knob's or a field's value in red, red text under its row | its value is refused, or what is typed is not a value: the text says why |
| `N ms · N %` in orange | its measured time in a frame and its share of all nodes' (the switch `🔥 cost` over the text) |
| `◔ building` in green | code of it is being built |
| `↻ ×K` in orange | the last frame ran it K rounds |
| `◌ unchanged` in grey | the last frame ran nothing of it |
| `⏵ N ×`, `▼ N ×` | one call of the source makes these N (a loop): a click on the arrow opens or folds them, one on the count selects them all, a knob then set on each |

**How an edge came out**, as the Explain pane and the Status say it: `fused`, the reader computes the
value in place, its writer's code compiled into its own (the value is still stored for any other
reader, and a writer whose every read is fused is not run); `stored`, the value is written to a
buffer and read from there, the program's reason saying why it is not fused; `compiled in`, the value
is an open function (only called, never stored, such as one asked along a ray) whose code is
compiled into its caller's; `called`, its caller calls it through the value while the program runs.

**Reasons in place.** Every reason the compiler gives stands at the line that makes what it names
and in full under that, once selected; one that names nothing a line makes is in the Status and the
Log. A program that does not compile is shown as it is, the last one that did compile still running
(the state says so).
