# The editor

Reference for a person using the editor: what it shows, what each gesture does and what it keeps.
For a first look, take the [tour](../overview/editor-tour.md). The program's Rust source is the way
to describe a pipeline, and the editor shows and edits it there: beside each line stands what it makes. The shipped renderers are Rust
programs built in, known by name (`spine`), the first edit of one making your own copy; a `.rs` file of your own opens in the
editor, built and run by its host ([Editing](editing.md)). `edit` takes a shipped renderer's name or
a `.rs` file's path. Names of parts and programs in this text are examples of what is typed.

Files:

- [Starting it](starting-it.md): the commands that open it
- [The window](the-window.md): panes, tabs, menus and the layout
- [Editing](editing.md): changing the program
- [Beside the lines](beside-the-lines.md): what each line makes, what it costs, and the marks there
- [Knobs](knobs.md): setting knobs
- [The boundary](the-boundary.md): the program's inputs and outputs
- [The view](the-view.md): the rendered picture and flying in it
- [Status, Library and Log](status-library-and-log.md): the Status, Library and Log panes
- [Keys and gestures](keys-and-gestures.md): every key, gesture and menu item
- [Post effects](post-effects.md): effects after the program
- [Preferences and what is kept](preferences-and-what-is-kept.md): preferences and the files written
- [The script hook](the-script-hook.md): driving the editor by a script
- [What it does not do](what-it-does-not-do.md): its limits
