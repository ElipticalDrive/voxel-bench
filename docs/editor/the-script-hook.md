## The script hook

`MR_EDITOR_SCRIPT=FILE` plays a script: one command per line, blank lines and lines starting
with `#` skipped. The commands are those the interface gives, acting on the program shown, plus
waits, `window`, `shot` and `quit`; they are for checks and for showing how things look.
`MR_EDITOR_SECONDS=N` closes the editor after N seconds. A line that is no command refuses the
script whole before the window opens; a command that cannot be made is said in the log and on
the error output, and the script goes on. In arguments, `-` takes a value out (its default, or
none); `ITEM` is `node ID`, `input NAME`, `output NAME` or `edge A.out B.in`; `A.out` is a node's
port (a bare name is an input node); a node's or a unit's devices are comma-separated.
A `PATH` read is a `.rs` source's path or a shipped renderer's name (a shipped one is opened as a
copy, its first edit making your own).

| Command | Arguments | Does |
|---|---|---|
| `open` | `PATH [SETTING...]` | show the program in that file, opening it if it is not open; a program given settings (NODE=COMPONENT, NODE.place=UNIT, NAME.KEY=VALUE) is opened anew with them |
| `open-beside` | `PATH` | open the file another time, beside the one open |
| `open-copy` | `PATH` | open the file as a copy: no file of its own, saving asks where and never writes that file |
| `new` | `[PATH]` | a new program's source, its build empty, written to PATH (else the first free new.rs) and opened |
| `select` | `PROGRAM` | show the open program of that name |
| `save` |  | save the program's source in its file |
| `save-as` | `PATH` | save the program's source in another `.rs` file |
| `close` |  | close the shown program (asks first when it has unsaved edits) |
| `discard` |  | close the shown program, its unsaved edits dropped |
| `undo` |  | undo the last edit of the shown program |
| `redo` |  | redo it |
| `restart` |  | restart the shown program's renderer |
| `pause` |  | stop every renderer asking for frames and following edits |
| `run` |  | let them ask again, each program as it now stands |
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
| `picker` | `tree/list` | programs shown as a tree of their kinds, or listed |
| `picker-sort` | `name/changed/nodes up/down` | the listed programs ordered by name, last change or number of nodes |
| `hints` | `on/off` | the hint line along the canvas and the view shown, or not |
| `source` | `TEXT` | the shown program's source as that text says (`\n` ends a line), typed, not saved |
| `source-keep` | `file/mine` | its source's file changed on disk under unsaved text: take the file's, or keep the text typed (saving then writes it over the file's) |
| `form` | `text/graph` | the shown program in the graph pane as its source or its canvas (the switch above the pane) |
| `open-as-text` | `on/off` | programs opened shown as their text in the graph pane, or as their canvas |
| `preferences` | `on/off` | the preferences window |
| `heard` |  | take the notice of a start away |
| `chain-add` | `NAME` | the component NAME at the end of the chain of post effects run after the programs (the editor's setting) |
| `chain-remove` | `N` | the chain's Nth post effect taken out (from 0) |
| `chain-move` | `N N` | the chain's post effect at the first place moved to the second |
| `chain-knob` | `N NAME VALUE` | a knob of the chain's Nth post effect set (`-`: back at its default) |
| `chain-refines` | `OUTPUT or -` | the program output the chain refines (`-`: the only output of the type its first effect refines) |
| `pick` | `ITEM or -` | select one item (`-`: none); `ITEM of PROGRAM` shows that program |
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
| `ask` | `WHAT [filter WORDS]` | open a picker (component, input, unit, api, world, ...) |
| `choose` | `KEY` | pick an entry of the open picker by its key (`-`: none stated) |
| `menu` | `WHERE` | open a menu: background X Y, node, input, output, edge, out A.out, in B.in |
| `dismiss` |  | close the open picker or menu |
| `palette` | `[COMMAND ...]` | the palette: every command with what it does and its key; the words of one asked for in turn |
| `connect` | `A.out B.in` | bind as a wire dropped on an input does (what is there gives way) |
| `rewire` | `A.out B.in C.out D.in` | take an edge to other ends likewise |
| `drag` | `WHAT X Y or -` | hold a wire at a place of the canvas (`-`: let it go, nothing done) |
| `copy` |  | copy what is selected |
| `paste` |  | paste the source lines copied last into the program's source |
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
| `duplicate-node` | `ID NEW` | a copy of a node under another id (refused: edited in the source) |
| `component` | `ID COMPONENT` | change a node's component |
| `unit` | `ID UNIT or -` | put a node in a unit (`-`: the default one) |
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
| `remove-gate` | `A.out B.in N` | remove gate N (counted from 0) (refused: edited in the source) |
| `gate-knob` | `A.out B.in N KNOB VALUE or -` | set a gate's knob |
| `observe` | `A.out B.in NAME or -` | the editor observes an edge under a name (`-`: not observed) |
| `add-unit` | `NAME DEV,DEV` | add a unit with its devices |
| `remove-unit` | `UNIT` | remove a unit (refused: edited in the source) |
| `rename-unit` | `UNIT NEW` | rename a unit (refused: edited in the source) |
| `devices` | `UNIT DEV,DEV or -` | a unit's devices |
| `add-input` | `NAME TYPE` | add an input node |
| `remove-input` | `INPUT` | remove an input node |
| `rename-input` | `INPUT NEW` | rename an input node |
| `input-type` | `INPUT TYPE` | change an input node's type |
| `input-field` | `INPUT FIELD VALUE or -` | a field of an input node is the value typed, the editor's (`-`: the program's) |
| `add-output` | `NAME A.out` | add an output node showing a port |
| `remove-output` | `OUTPUT` | remove an output node |
| `rename-output` | `OUTPUT NEW` | rename an output node |
| `output-from` | `OUTPUT A.out` | what an output node shows (refused: edited in the source) |
| `lock` | `INPUT FIELD [VALUE]` | make a field the value typed (the one it has, or the one given) |
| `drive` | `INPUT FIELD` | what drives a field again (the pose flown, the size of the view) |
| `world` | `WORLD` | the one world: it feeds every input of the program it can feed |
| `setting` | `WORLD NAME VALUE or -` | set one of a world's settings |
| `view-pane` | `OUTPUT PLACE or -` | a value taken out of the view into a pane of its own there, its dock opened (`-`: back among the view's tiles) |
| `goes` | `OUTPUT WHERE` | where an output goes, there alone: view, nowhere or file PATH |
| `goes-also` | `OUTPUT WHERE` | a place an output goes to beside where it goes |
| `goes-not` | `OUTPUT WHERE` | a place an output goes to no longer, the others kept (the last: nowhere) |
| `show-as` | `OUTPUT HOW or -` | image, by FIELD, table or `-` (as its type is): how a value is shown |
| `max` | `OUTPUT FIELD VALUE` | a ramp's largest value (`-`: the 99th percentile of each frame) |
| `show-edge` | `A.out B.in` | observe an edge and show it in the view |
| `show-port` | `A.out` | show what an output port hands on |
| `save-picture` | `OUTPUT PATH` | save a tile as it is shown, and beside it the value's words |
| `point` | `TILE X Y or -` | show the element at a pixel of a tile (from 0) as if pointed at |
| `write` | `OUTPUT on/off` | whether an output's file is written every frame |
| `write-one` | `OUTPUT` | write the frame shown to the output's file |
| `option` | `OPTION VALUE or -` | a compile option |
| `describe` | `TEXT` | the program's description (`\n` ends a line) (refused: edited in the source) |
| `insert` | `TEXT` | paste source lines into the program's source, as pasting does (`\n` ends a line) |
| `wait` | `N/compiled/SECONDS s` | N frames; until all programs compiled or failed; that long |
| `window` | `W H` | ask for that window size |
| `shot` | `PATH` | save the window as a PNG |
| `quit` |  | close the editor, unsaved edits dropped |
| `tour` | `[do/back/leave]` | a guided first graph, step by step; do: the step done for you; back; leave |
