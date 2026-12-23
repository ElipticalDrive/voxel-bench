# The editor

Reference for a person using the editor: what it shows, what each gesture does and what it
keeps. The graph is the document: a graph file, or a copy of a shipped renderer, is what is opened,
edited, saved, run and flown. The shipped renderers are Rust programs built in, known by name
(`spine`); wherever a graph is asked for, one of those names or a graph file's path is given. A
renderer's Rust source of one's own (`.rs`) opens too, built and run by its host ([Editing](editing.md)).
Names of parts and graphs in this text are examples of what is typed.

Files:

- [Starting it](starting-it.md): the commands that open it
- [The window](the-window.md): panes, tabs, menus and the layout
- [The canvas](the-canvas.md): how the graph is drawn and its marks
- [Editing](editing.md): changing the graph
- [Knobs](knobs.md): setting knobs
- [The boundary](the-boundary.md): the graph's inputs and outputs
- [The view](the-view.md): the rendered picture and flying in it
- [Status, Library and Log](status-library-and-log.md): the Status, Library and Log panes
- [Keys and gestures](keys-and-gestures.md): every key, gesture and menu item
- [Post effects](post-effects.md): effects after the graph
- [Preferences and what is kept](preferences-and-what-is-kept.md): preferences and the files written
- [The script hook](the-script-hook.md): driving the editor by a script
- [What it does not do](what-it-does-not-do.md): its limits
