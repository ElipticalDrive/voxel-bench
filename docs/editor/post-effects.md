## Post effects

The chain of post effects (which ones, in what order, their knobs) is a setting of the editor,
not of a graph. The Post effects pane lists it in order: per effect its component, buttons moving
it earlier or later and removing it, and its knobs as rows like every other knob's. `add an
effect` offers the components refining a value of a type the shown graph's outputs give (the
type its output carrying an input is of). `refines` names the graph output the chain refines,
among the shown graph's outputs of the type its first effect refines; named none, it refines the
only output of that type, and where several are, the chain is refused naming them. The chain is
given the views feeding the output it refines (traced by the graph's edges), not every view.
