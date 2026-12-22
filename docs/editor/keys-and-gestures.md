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
