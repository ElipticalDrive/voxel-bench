## Post effects

The chain of post effects (which ones, in what order, their knobs) is a setting of the editor,
not of a program. The Post effects pane lists it in order: per effect its component, buttons moving
it earlier or later and removing it, and its knobs as rows like every other knob's. `add an
effect` offers the components refining a value of a type the shown program's outputs give (the
type its output carrying an input is of). `refines` names the program output the chain refines,
among the shown program's outputs of the type its first effect refines; named none, it refines the
only output of that type, and where several are, the chain is refused naming them. The chain is
given the views feeding the output it refines (traced by the program's edges), not every view.

`runs on` is the unit of the shown program an effect runs on (`chain-place N UNIT` in a
script), among those it has code for. Not chosen, it is the unit of what writes the output refined,
where the effect has code there, else the default unit: behind a picture made on the GPU, the
picture stays there. A program lacking the unit chosen is shown without the chain, the log naming
the unit.

The effects run in the program shown, as nodes behind its structure, though its source
and what stands beside it never show them. Adding, moving or removing one, or its place, leaves the rest of the
program running with all it holds. A jump of the view or the world starts the histories of the
effects over, and nothing else. The output refined is shown as the chain gives it, its value before
beside it as `NAME bare`, computed only while it is shown. A source's own program that cannot be
handed another structure is shown without the chain, and the log says so.
