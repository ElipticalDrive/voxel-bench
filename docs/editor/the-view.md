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
