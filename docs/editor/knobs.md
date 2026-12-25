## Knobs

Wherever values are listed (node knobs, input fields, world settings, an edge's and a gate's
knobs, features, compile options) they are rows: a mark that says who sets the value (empty
where nothing applies), the value, the name (its documentation on hover). A knob with declared
modes is a menu of their names; on/off is a tick; a number is a text field, with a slider beside
it where the knob declares a range: the slider walks the range as the knob says (evenly, or
evenly in ratio, its middle then the geometric mean of the ends), a knob with a step in its
steps (its tip saying the step), and a value typed may lie outside the range; a stepped knob's
field shows the value its code reads, on its steps. A number applies
on Enter or when the field loses focus, never per keystroke; Esc takes the typing back. A value
that differs from its default is bright, one at its default dim; right-click on a row opens
`back to default`. A refused value stays in the field, red, with the reason under the row, until
it is changed.

**What a live change does.** A node's knob is set on the running program: the node is remade and
code holding its values rebuilt (the node shows `◔ building` meanwhile), and the value is written into the program's source, not saved (of a
shipped program, your own copy's, made then: [Editing](editing.md)). The remade node's state starts over, as at the first frame: the program says which
input nodes it reads, and the worlds feeding them give what is held now (the whole world, every
change since the first frame in it) in the same frame, also while paused. Nothing is compiled anew when a node's knobs are all that changed. An input
node's fields and a view's features are its knobs, the editor's (see the boundary): set live
the same way. The other knobs (an edge's, a gate's) are edits of the structure. A change of a world, a world's setting or a compile
option also compiles anew.
