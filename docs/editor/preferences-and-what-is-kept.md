## Preferences and what is kept

⚙ in the toolbar opens the preferences: what the kept files hold that the user sets. The
interface scale (also Ctrl+Plus, Ctrl+Minus, Ctrl+0) and, apart from it, the text scale (text
styles only), each from 0.5 to 3, `Reset` setting both to 1; the fly speed; the frame cap and the
rate wanted, each turned on (at 60 and 30 at first) or off; the hint line, on at first (kept
with the session as `hints off` when turned off); open graphs as text, off at first (kept as
`open-as-text on`; the text's `all notes` is kept as `notes all`). The chain of post effects is
kept with the session, a line `effect NAME KNOB=VALUE ...` per effect in order, and `refines
OUTPUT` where it names the output it refines.

What is kept is in the configuration directory: `$MR_EDITOR_CONFIG` if it is set, else
`multirenderer/` in `$XDG_CONFIG_HOME` (or `$HOME/.config`), on Windows in `%APPDATA%`.

| File | Holds |
|---|---|
| `scales` | the interface and text scales |
| `docks` | each pane's place, the tabs in front, collapsed docks, sizes |
| `recent` | the recent graph files |
| `sections` | the groups of the Status and Library opened and folded |
| `session` | the open graphs and how each is arranged, fed, run, checked; the camera, speed, cap, rate; the graph files listed or as a tree |
| `drafts/` | per running editor: the text of graphs with unsaved edits (of a program's source, that text), and a lock |
| `editor.ron` | the window's place and size (with none kept, the window opens at 80 % of its screen) and how far panes are scrolled |

Each file is lines of text; one that does not read is ignored and the log says so. A file is
written when what it says has changed, at most once a second. A draft whose editor's lock is
free is of an editor that ended without closing, and the next editor to start opens it again.
A script keeps nothing unless `MR_EDITOR_CONFIG` is set.
