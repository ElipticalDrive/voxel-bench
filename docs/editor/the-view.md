## The view

A tile per output that goes to the view and per observed edge shown, of every open program, side
by side. A tile shows its value scaled to fit, and in its corner: program, output name and type;
frames per second and the frame time; the program's state when it is not plain `runs` (a failure
whole, with `↻ restart`); what the output leaves out; the element under the pointer (each field of
it by name and value). O hides these texts.

A program is asked only for the values drawn: behind another tab, in a collapsed dock or beside a
tile shown large, a value is not worked out, but where it is written to a file. Shown again, a tile
has its last value until the next comes. What the values drawn share with one that is not is
spared too: a feature a view requests that only values not drawn use is switched off in what runs,
once the program computes the values drawn alone, and on again as soon as one using it is drawn (no
program is started for it; the histories made from what it changes start over). The choice set on the view stays as it was.
A program giving one value has nothing to spare and is compiled as ever; one that has is compiled
for each such feature off, in the background, as it opens and after a change of a knob.

**A pane of its own.** A tile's menu takes its value out of the View into a pane of its own (`take
out into a pane of its own`, the script's `view-pane`), beside the View at first. Its tab, called by
the value's name (and its program's, where several are open), is dragged, torn out and shown
fullscreen as every other; its menu and the tile's take it back into the View. The pane shows what
the tile did, with its menu and legend. Where each is, is kept with the program: a value sent
nowhere has no pane, a program closed takes its panes with it, and both are where they were when
they come back. A program's frames have the size of the first of its values drawn, in the order
the program gives them, whichever pane that is in.

**Where a picture is made.** The picture of an output that lives on the GPU the window is drawn by is
made there: the program gives the output in memory shared between processes, and its values never
pass through the host. The window is drawn by the GPU programs run on (the first `MR_GPU` names),
where that can draw it. The values are read back only where they are needed themselves: a field or a
table of them, the pointer on the tile (what lies under it is said), a file written every frame, a
picture saved. Paused, they are read of the frame shown and no other is asked for. Where the memory
is not shared (a program on the CPU, on another GPU, a driver without it), the output comes as its
values and the log says why, once.

**Flying.** A click on a tile gives it the keyboard (it says so, with the speed). Its
keys and gestures are in the table of a tile of the view under [Keys and
gestures](keys-and-gestures.md); shown one frame pixel per screen pixel (Z), a frame is cropped.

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

The choice and the maximum are kept per program and output. An open value (no stored form) says
it cannot be shown, and why. `save picture` writes the tile as it is shown, with the words of the
value beside it, into `runs/`. `remove the tile` sends the output nowhere; for an observed edge
it can also stop observing.

**Observing an edge.** `show in the view` on an edge observes it under a name and gives it a
tile: the editor's (`observe A.out B.in NAME`, kept with the program's session, never in the
program's source), its program compiled anew by its worker of its own structure, no build. On an
output port it uses an output node or an edge of the port that there is, and where there is neither adds an output node, which is written into
the program's source.
