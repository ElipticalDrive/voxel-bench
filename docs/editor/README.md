# The editor

Reference for a person using the editor: what it shows, what each gesture does and what it keeps.
For a first look, take the [tour](../overview/editor-tour.md). The program's Rust source is the way
to describe a pipeline; the graph is the editor's view of it. The shipped renderers are Rust
programs built in, known by name (`spine`), the first edit of one making your own copy; a `.rs` file of your own opens in the
editor, built and run by its host ([Editing](editing.md)). `edit` takes a shipped renderer's name or
a `.rs` file's path. Names of parts and programs in this text are examples of what is typed.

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
