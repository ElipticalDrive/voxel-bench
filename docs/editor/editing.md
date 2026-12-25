## Editing

Every structural change is an edit of the program's source, made in a source of your own. The
first edit of a shipped program, of any kind, makes that source: your own copy, a new `.rs` file
named after the program in the directory the editor was started in (no file there is written
over), built and opened in the shipped program's place, fed, laid out and shown as it was; the edit
is then made in it, not saved, and the log and a notice at the top say so once. An edit that cannot
be made of the program is refused and makes no copy; where the copy does not build here, it is
opened beside, the shipped program goes on, and the edit is not made. All edits of a program are on one undo stack (Ctrl+Z, Ctrl+Shift+Z or
Ctrl+Y). Any edit other than a knob compiles the program anew on the renderer's thread (the window
does not stall); the new program replaces the old one when it gave its first frame.

**A program's Rust source** (a `.rs` file not built in) is opened by building its host (a small
Rust project cargo builds under `target/hosts/`) and run in that host's worker process, compiled
with the program's options; the components it defines are known by their declarations, on the
canvas and in what feeds the inputs. Its files (the source and every file cargo
says the host was built from) are watched: a change builds the host again and starts its
worker, and the program running goes on and is shown until the new one gave its first frame;
then the canvas shows the structure the source builds now. The knobs set on the canvas are set
on the new program again where its nodes still take them; one whose node is gone is said in
the log. A source that does not build keeps the program running, cargo's errors its reasons at
their lines. One that does not build when opened opens all the same, as if its first build
failed: its text editable, the reasons at their lines, the canvas empty and nothing running
(the pane says `does not build … nothing runs until it builds`) until it is saved and builds;
its draft is there again as any other's. On the canvas a knob set on a node goes to the program running at once (no
build) and is written into the source's text, not saved: the literal of the `.knob` call that
sets it is replaced, or a `.knob(name, value)` call is added after the calls naming the node
where none sets it (a mode by its name); the text pane says `runs as shown, the knobs set live;
not saved`. Where the value is no literal (a constant, an expression, a helper's argument) or
the call is in a loop, the knob is set live alone and the pane says at which line it is
computed. The text is edited where the structure recorded its calls (the places the program's
calls gave), every other byte kept, comments and formatting with them. A plain structural edit
is applied to the structure shown at once, as to any program, and written into the text, not
saved; refused by either, neither changes, and undo takes both back. Saved, the structure its
build gives is shown in place of the one shown, whatever that was; where the canvas edited it
and the build gives another, the log says so once. What is added is one call as a program written by hand states it, put where a
paste puts lines (at the end of the function taking the structure, a name it binds made free
there): a node (`let name = s.node("component").named("name");`, or
`s.add(mr_parts::parts::Component)` where the program places nodes as Rust values), an input
(`s.input("type").named("name")`), a unit (`s.unit(&["gpu"]).named("name")`), an output
(`s.output(from.out("port")).named("name");`), an edge (`to.read("port", from.out("port"));`,
between nodes placed as Rust values `to.port(from.port);`).
A field, a unit of a node and a knob of a node not built yet are set in the call stating it
(`.field`, `.within`, `.knob`), or one added after the calls on the object. A node is removed
(its `let` and the statements of its edges; refused where its name is used elsewhere, at that
line), renamed (its `.named` literal, or one added), an input and an output renamed so, an edge
unbound (its statement) or rebound (both). A unit is renamed and removed as a node is, a gate
taken off its edge (its `.gate` call). What an output shows is its call's argument, replaced where
that is bound before it. A node duplicated is written as a node added, its knobs, unit, API and
devices set on it (one of the program's own component, or split, is refused). The description is
the program's head comment (its `//!` lines), written anew. The canvas edits what it added before a build as
what the structure recorded. Plain means made once (no loop, no closure),
by a call the structure recorded in the document's own file (or by an edit on the canvas since
it was built, whose place the editor keeps), bound to a name of its own. Any other edit is refused,
naming the source line that prevents it (or the file): there the structure is edited in the source.

**The source is the document.** Such a document is its source's text, shown in the Text pane
(and in the graph pane's `📄 text`), highlighted as Rust: typed there;
its history is the document's, one over the source's text: an edit on the canvas and typing are
undone (Ctrl+Z there as on the canvas) in the order made, a step made before the structure was
built again giving back its text alone; 💾 Save (Ctrl+S) writes the file, and the file
written is what is built and swapped in, as above. The pane says whether what runs is what is
shown: `runs as shown`, `not saved` (what runs is the saved file's), `being built`, `does not
build` (the program before runs) or `to be built`. A build's diagnostics stand at their lines
(the place cargo gave), the line tinted red and the words after it, and listed above the text
(a click puts the caret there). Choosing a node, input or edge on the canvas lights the line
that made it and scrolls to it; the caret moved into a line that made nodes selects them on the
canvas: by the places the structure recorded, the Rust never read. The text typed and not saved
is the document's draft (it is there again after the editor did not end properly), `*` on its
tab, and closing asks first. Ctrl+C on its canvas copies the source lines that made what is
selected. Its file changed on disk under unsaved text is said in the pane and the log, and
neither is written over: Save is refused until `take the file's` (the text typed dropped) or
`keep mine` (saving then writes it over the file's) is chosen; with nothing typed, the file's is
taken as it is. Save as writes the source to another `.rs` file, which is opened as its own
document. A shipped program's source is typed in as any other, the first key making your own copy
as above. `open as my own copy` makes it under a name of your choosing: it asks for the file,
writes the source there and opens it (a copy of a shipped program elsewhere is its own, not the
shipped one); it is never saved as any file but a `.rs` file.
Commands: `source TEXT`, `source-keep file`, `source-keep mine`, `save`, `save-as PATH`.

**Beside the lines.** Right of the code, scrolling with it, stands what each line makes, by the
place the structure recorded (which moves with the text as it is typed): a node, input, output or
unit in a row at its line, the several of one line under each other, each led to from its line.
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

What a loop or a helper called more than once makes is marked `by hand`, the tip with its place and
the reason: it is shown and its knobs are live, and the source is edited for the rest. What another
file makes is listed above the code with its file and line. A reason that names a node, an edge or
a unit stands at the line that makes it, as a build's diagnostic does.

**On the canvas** (the full list of keys and gestures is under [Keys and
gestures](keys-and-gestures.md)):

- *Wires.* Drag from an output port to an input port, or the other way, to bind. A port already
  bound is rebound (one edge per input, except that a wire which closes a cycle is bound beside
  the first as an iterated edge). Drag a wire's end off its port and drop it on nothing to
  unbind. Drop a new wire on empty canvas to open the picker of components with a port it fits,
  and make a node there, bound. Esc lets go of the wire.
- *Pickers.* One widget for every list of choices (components, stored types, outputs, units,
  APIs, devices, programs, worlds, where an output goes): a filter field
  with the keyboard in it (words, each anywhere in an entry, any case), entries grouped (components
  by node type), an entry's documentation in its tip, ✔ at what is chosen now. What cannot fit comes
  last, dim, with the reason in words, and so does a component whose description the library
  refuses, with the library's reason; picking it still makes the edit, and the compile says what
  is wrong. Up, Down, PageUp, PageDown move (in the tree of programs Left and Right fold and
  open), Enter or a click picks, Esc closes. The pickers of programs are a window of their
  own (📂 Open above); the others open where they were asked for.
- *A component changed.* Click a node's component: another of the same node type is picked, and
  the knobs it does not declare and the edges at ports it has not are dropped, which the log
  says; an output node at a port it has not stays and says so.
- *Background menu* (right click): add a node, add an input node (its type is picked), add an
  output node (what it shows is picked), paste.
- *Node menu:* component, unit, API and devices (each a picker; devices only where the
  unit has several or some are stated), rename, copy, duplicate, remove (an output node has no
  copy or duplicate). An input node's menu has its
  type; what an output node shows is changed in the source.
- *Edge menu:* timing and fusion, one entry per word a script has for them, each labelled
  with its word and what it is (`late: handed on to the next frame`; an edge has one mark, so
  a timing takes the place of a fusion mark and back), the edge's own knobs and each gate's knobs as rows, add a gate (a gate is removed in the source), `observe as` a name,
  `show in the view`, `to X.port instead` / `from X.port instead` for the other ports the edge
  fits, remove.
- *Port menu:* on an output port, `output` (an output node of it) and `show in the view`; on any
  port, each wire there moved to another port it fits, or unbound.
- *Selecting.* A click selects, Shift+click adds or takes away, Shift+drag on the background
  selects what a rectangle holds; dragging a selected node moves all that is selected.
- *Copy, paste, duplicate, delete.* Ctrl+C copies the lines of the program's source that made
  what is selected (of a shipped program too) to the clipboard. Ctrl+V pastes source lines from
  the clipboard (from here or another editor) at the end of the function building the
  structure, on its structure: a name bound or given there already is made free with a number;
  a line using a name bound neither in what is pasted nor there is refused at its line. Ctrl+D duplicates; Delete removes the selection with its
  edges. These keys are the window's while a text is
  not being typed; a tile that has the keyboard keeps its own keys.
- *The Text pane.* The program's source (above).
- *The Inspector.* What is selected in full: a node's component, node type, placement (unit,
  devices and API asked for, what it runs in), ports with what is bound, knobs; an edge's type,
  timing, fusion, whether observed, knobs, gates and how it came out; nothing selected: the
  program's own page (below).
- *The Knobs pane.* Every knob of the shown program without searching the canvas: a heading per
  node (its name and component), per edge and per gate that has knobs, the rows under it as the
  inspector draws them (below). A change there is the same edit as on the canvas, undone alike.
  The filter on top keeps the headings and knob names that have each of its words.
- *The Inputs pane.* Every input node of the shown program without searching the canvas: a
  heading per input (its name, type and what feeds it, as a folded node says it), its lines
  under it as the inspector draws them (the boundary, below): each field with its mark, the
  world, the world's settings, paused, `empty value`, `not read`. A change there is the same
  command as on the node, undone alike. The filter on top keeps the headings and the lines
  that have each of its words. `show inputs` brings it in front.
