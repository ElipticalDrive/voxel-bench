//! A script of the editor (`MR_EDITOR_SCRIPT=FILE`): one command per line, blank lines and
//! lines starting with `#` skipped. The commands are those the UI gives, the program shown being
//! the one meant; `-` takes a value out (its declared default, or none).
//!
//! ```text
//! open some.rs
//! open-beside some.rs
//! open-copy some.rs
//! new
//! select some
//! save
//! save-as target/some.rs
//! close
//! discard
//! undo
//! redo
//! restart
//! pause
//! run
//! hold on
//! show text
//! front keys
//! dock text right-lower
//! dock view centre
//! dock log window
//! tab keys right-lower 0
//! collapse left on
//! dock-size right 0.4
//! split 0.5
//! swap
//! scale 1.25
//! text-scale 1.1
//! picker list
//! picker-sort nodes down
//! hints off
//! source // A renderer.\nuse mr_core::structure::{Build, Structure};
//! source-keep file
//! source-keep mine
//! form text
//! form graph
//! open-as-text on
//! chain-add a_component
//! chain-knob 0 a_knob 0.5
//! chain-place 0 a_unit
//! chain-refines an_output
//! chain-move 0 0
//! chain-remove 0
//! preferences on
//! heard
//! pick node n
//! pick-also edge a.out b.in
//! pick input i
//! pick output o
//! pick -
//! pick node n of some
//! delete
//! move node n 120 -40
//! fold node n on
//! tidy
//! add-at some_component 120 -40
//! section status/builds off
//! filter some words
//! log-kind compiled off
//! copy-log
//! clear-builds
//! zoom 1.5
//! zoom 2 node n
//! look 300 120 1
//! fit
//! ask node 120 -40
//! ask node 120 -40 from a.out filter some words
//! ask node 120 -40 into b.in
//! ask component n
//! ask input 0 0
//! ask input-type i
//! ask output 300 0
//! ask output-from o
//! ask unit n
//! ask api n
//! ask on n
//! ask devices k
//! ask new-unit k
//! ask file filter some
//! ask file-beside
//! ask copy
//! ask worlds
//! ask goes o
//! choose some_component
//! menu background 0 0
//! menu node n
//! menu input i
//! menu output o
//! menu edge a.out b.in
//! menu out a.out
//! menu in b.in
//! dismiss
//! palette dock text
//! connect a.out b.in
//! rewire a.out b.in a.out c.in
//! drag from a.out 120 -40
//! drag into b.in 120 -40
//! drag edge a.out b.in into 120 -40
//! drag output o 120 -40
//! drag -
//! copy
//! paste
//! duplicate
//! cap 60
//! want -
//! fly 1 0 0.5 0.1 -0.1
//! speed 20
//! large 0
//! large -
//! fullscreen off
//! exact on
//! overlays off
//! add-node n some_component
//! remove-node n
//! rename-node n m
//! duplicate-node n m
//! component n some_component
//! unit n k
//! api n -
//! on n dev,dev1
//! knob n size 3.5
//! bind a.out b.in
//! unbind a.out b.in
//! rebind a.out b.in c.out b.in
//! timing a.out b.in late
//! fusion a.out b.in apart
//! edge-knob a.out b.in waiting 3
//! add-gate a.out b.in
//! remove-gate a.out b.in 0
//! gate-knob a.out b.in 0 latency 20
//! observe a.out b.in seen
//! add-unit k dev,dev1
//! remove-unit k
//! rename-unit k l
//! devices k dev
//! add-input i SomeType
//! remove-input i
//! rename-input i j
//! input-type i SomeType
//! input-field i w 64
//! add-output o n.out
//! remove-output o
//! rename-output o p
//! output-from o n.out
//! lock i x
//! lock i x 3.5
//! drive i x
//! world some_world
//! setting some_world size 64
//! setting some_world size -
//! goes o view
//! show-as o image
//! show-as o by t
//! show-as o table
//! show-as o -
//! max o t 40
//! max o t -
//! view-pane o left
//! view-pane o -
//! show-edge a.out b.in
//! show-port a.out
//! save-picture o target/o.png
//! point 0 120 40
//! point -
//! goes o file target/some.ppm
//! goes o nowhere
//! goes-also o view
//! goes-not o view
//! write o on
//! write-one o
//! option fuse 0
//! option fuse -
//! describe The first line.\nThe second.
//! insert let n = s.node("some_component");\nlet m = s.node("some_component");
//! wait 10
//! wait compiled
//! wait 1.5 s
//! window 1200 700
//! shot target/editor/some.png
//! quit
//! tour
//! ```
//!
//! `open` shows the program if it is open already, `open-beside` opens it another time,
//! `open-copy` opens it as a copy: a program of no file, which `save` refuses and `save-as` never
//! writes over the file read.
//! `hold` holds the worlds' values; `fly AHEAD RIGHT UP YAW PITCH` moves and turns the pose
//! flown (lengths, radians). `bind A.out B.in` adds an edge (a bare name is an input node);
//! `rebind` takes the edge between the first two ends to the last two; a timing is `in-frame`,
//! `late`, `async` or `iterated`; a fusion mark `rules` (none), `fuse` or `apart`; gates are
//! counted from 0. `pick` selects one item of the canvas (`pick -` none), `pick-also` another
//! beside it, `delete` removes what is selected. `move` puts a node's top left corner at a
//! place of the canvas, `fold` folds its knobs (an input's fields) away, `tidy` lays every node
//! out anew. `zoom` shows an item (or the graph) in the canvas's middle, `look X Y ZOOM` a
//! point, `fit` the whole graph until the next. A node's knob is set by `knob`. `describe` and `insert` take the rest of the line, `\n` ending lines in it.
//!
//! `pick ... of PROGRAM` shows that program, the item selected; `add-at` adds a node at a place, as
//! a component dragged onto the canvas. `section KEY on|off` opens or folds a group of the status
//! (`status/graph NAME`, `status/builds`) or the library (`library/type NAME`,
//! `library/component NAME`, `library/edge types`); `filter` says the words the library's entries
//! shown have, `log-kind` whether the log shows lines of a kind, `copy-log` copies the lines
//! shown; `clear-builds` removes every build kept on disk.
//!
//! The panes are graph, view, inspector, keys, status, library, text and log; their places the groups of tabs
//! left, right, right-lower and bottom, the centre and a window. `show` brings a pane in front
//! and opens its dock (`front`: its tab alone); `dock` takes it to a place (`tab`: among a group's
//! tabs, before the one now N-th there), `collapse` makes a
//! dock a strip, `dock-size` gives it a share of the window, `split` the upper right tabs theirs
//! of the right dock; `swap` is the toolbar's ⇄. `heard` takes the notice of a start away.
//!
//! `ask` opens a picker (`filter` and the words typed in it last): of the component of a new
//! node at a place, bound by a wire from an output or into an input; of another component of a
//! node; of a new input node's type or one's there; of what a new output node or one there
//! shows; of a node's unit, API or devices; of a unit's devices, or the first of a new unit; of a
//! program; of the one world; of where an output goes. `choose` picks one of its entries by its
//! key (its name; `-`: none stated; `New`: an empty graph), `menu` opens a menu, `dismiss` closes
//! either. `connect` binds as a wire dropped on an input does (what is bound there gives way);
//! `rewire` takes an edge to other ends likewise; `drag` holds a wire at a place of the canvas (a
//! new one, an edge's end, what an output node shows), `drag -` lets it go with nothing done.
//! `copy`, `paste` and `duplicate` are of what is selected; `insert` pastes source lines into the
//! program's source.
//!
//! `lock` makes a field of an input node the value typed (the one it has, or the one given), kept
//! in the program, `drive` what drives it again (the pose flown, the size of the view);
//! `world` says the one world, feeding every input it can, `setting` sets one of a world's settings. `goes` says
//! where an output goes, `goes-also` and `goes-not` add a place to those and take one out, `write` whether its files are written every frame, `write-one` writes the
//! frame shown. `show-as` says how an output or observed edge is shown in the view (`-`: as its
//! type is), `max` the largest value of a field's ramp (`-`: the 99th percentile of each frame's
//! finite values), `view-pane` takes it out of the view into a pane of its own at a place, or
//! back among the tiles of the view (`-`). `show-edge` observes an edge and shows it in the view, `show-port` what an
//! output port hands on; `save-picture` saves a tile as it is shown and beside it the value's
//! words, `point` shows the element at a pixel of a tile (counted from 0) as if pointed at. A
//! space in the name of a value is written `\s`. `option` says how the program is compiled.
//!
//! `wait N` waits N of the window's frames; `wait compiled` until every open program gave a frame
//! of its newest program, does not compile or failed; `wait SECONDS s` that long. `window W H`
//! asks for that size; `shot PATH` saves the window as a PNG. `quit` closes the editor, unsaved edits dropped. A
//! script with a line that is no command is refused whole before the window opens; a command
//! that cannot be made is said in the log and on the error output, and the script goes on.
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

use crate::command::Command;

/// Every command of a script: its word, its arguments, what it does. A line of the text form
/// above for each, and a line of the editor's document.
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("open", "PATH [SETTING...]", "show the program in that file, opening it if it is not open; a program given settings (NODE=COMPONENT, NODE.place=UNIT, NAME.KEY=VALUE) is opened anew with them"),
    ("open-beside", "PATH", "open the file another time, beside the one open"),
    ("open-copy", "PATH", "open the file as a copy: no file of its own, saving asks where and never writes that file"),
    ("new", "[PATH]", "a new program's source, its build empty, written to PATH (else the first free new.rs) and opened"),
    ("select", "PROGRAM", "show the open program of that name"),
    ("save", "", "save the program's source in its file"),
    ("save-as", "PATH", "save the program's source in another `.rs` file"),
    ("close", "", "close the shown program (asks first when it has unsaved edits)"),
    ("discard", "", "close the shown program, its unsaved edits dropped"),
    ("undo", "", "undo the last edit of the shown program"),
    ("redo", "", "redo it"),
    ("restart", "", "restart the shown program's renderer"),
    ("pause", "", "stop every renderer asking for frames and following edits"),
    ("run", "", "let them ask again, each program as it now stands"),
    ("hold", "on/off", "hold the worlds' values, or let them go on"),
    ("show", "PANE", "bring a pane in front, opening its dock"),
    ("front", "PANE", "bring a pane in front of its tabs"),
    ("dock", "PANE PLACE", "take a pane to left, right, right-lower, bottom, centre or window"),
    ("tab", "PANE GROUP N", "put a pane's tab in a group of tabs, before its N-th (from 0)"),
    ("collapse", "SIDE on/off", "make a dock (left, right, bottom) a strip, or open it"),
    ("dock-size", "SIDE SHARE", "a dock's share of the window"),
    ("split", "SHARE", "the upper right tabs' share of the right dock"),
    ("swap", "", "the view and the graph change places (the toolbar's arrows)"),
    ("scale", "N", "the interface scale (0.5 to 3)"),
    ("text-scale", "N", "the text scale beside it (0.5 to 3)"),
    ("picker", "tree/list", "programs shown as a tree of their kinds, or listed"),
    ("picker-sort", "name/changed/nodes up/down", "the listed programs ordered by name, last change or number of nodes"),
    ("hints", "on/off", "the hint line along the canvas and the view shown, or not"),
    ("source", "TEXT", "the shown program's source as that text says (`\\n` ends a line), typed, not saved"),
    ("source-keep", "file/mine", "its source's file changed on disk under unsaved text: take the file's, or keep the text typed (saving then writes it over the file's)"),
    ("form", "text/graph", "the shown program in the graph pane as its source or its canvas (the switch above the pane)"),
    ("open-as-text", "on/off", "programs opened shown as their text in the graph pane, or as their canvas"),
    ("preferences", "on/off", "the preferences window"),
    ("heard", "", "take the notice of a start away"),
    ("chain-add", "NAME", "the component NAME at the end of the chain of post effects run behind the programs (the editor's setting)"),
    ("chain-remove", "N", "the chain's Nth post effect taken out (from 0)"),
    ("chain-move", "N N", "the chain's post effect at the first place moved to the second"),
    ("chain-knob", "N NAME VALUE", "a knob of the chain's Nth post effect set (`-`: back at its default)"),
    ("chain-place", "N UNIT or -", "the unit the chain's Nth post effect runs on (`-`: that of what writes the output refined, where it has code there, else the default unit)"),
    ("chain-refines", "OUTPUT or -", "the program output the chain refines (`-`: the only output of the type its first effect refines)"),
    ("pick", "ITEM or -", "select one item (`-`: none); `ITEM of PROGRAM` shows that program"),
    ("pick-also", "ITEM", "select another beside what is selected"),
    ("delete", "", "remove what is selected"),
    ("move", "ITEM X Y", "put an item's top left corner at a place of the canvas"),
    ("fold", "ITEM on/off", "fold an item's knobs (an input's fields) away, or open them"),
    ("tidy", "", "lay every node out anew"),
    ("add-at", "COMPONENT X Y", "a node of a component at a place, as one dragged from the library"),
    ("section", "KEY on/off", "open or fold a group of the status or the library"),
    ("filter", "WORDS", "the words the library's entries must have"),
    ("log-kind", "KIND on/off", "show the log's lines of a kind, or not"),
    ("copy-log", "", "copy the log's lines shown"),
    ("clear-builds", "", "remove every build kept on disk"),
    ("zoom", "N [ITEM]", "show an item, or the graph, in the canvas's middle at a zoom"),
    ("look", "X Y ZOOM", "show a point of the canvas"),
    ("fit", "", "the whole graph, until the next"),
    ("ask", "WHAT [filter WORDS]", "open a picker (component, input, unit, api, world, ...)"),
    ("choose", "KEY", "pick an entry of the open picker by its key (`-`: none stated)"),
    ("menu", "WHERE", "open a menu: background X Y, node, input, output, edge, out A.out, in B.in"),
    ("dismiss", "", "close the open picker or menu"),
    ("palette", "[COMMAND ...]", "the palette: every command with what it does and its key; the words of one asked for in turn"),
    ("connect", "A.out B.in", "bind as a wire dropped on an input does (what is there gives way)"),
    ("rewire", "A.out B.in C.out D.in", "take an edge to other ends likewise"),
    ("drag", "WHAT X Y or -", "hold a wire at a place of the canvas (`-`: let it go, nothing done)"),
    ("copy", "", "copy what is selected"),
    ("paste", "", "paste the source lines copied last into the program's source"),
    ("duplicate", "", "another of what is selected"),
    ("cap", "FPS or -", "the frame cap (`-`: none)"),
    ("want", "FPS or -", "the rate wanted (`-`: none)"),
    ("fly", "AHEAD RIGHT UP YAW PITCH", "move and turn the pose flown (lengths, radians)"),
    ("speed", "N", "the speed flown at"),
    ("large", "N or -", "show tile N large (`-`: all)"),
    ("fullscreen", "on/off", "the active pane fullscreen, or not"),
    ("exact", "on/off", "one frame pixel per screen pixel, or scaled to fit"),
    ("overlays", "on/off", "the tiles' texts, or not"),
    ("add-node", "ID COMPONENT", "add a node"),
    ("remove-node", "ID", "remove a node with its edges"),
    ("rename-node", "ID NEW", "rename a node"),
    ("duplicate-node", "ID NEW", "a copy of a node under another id"),
    ("component", "ID COMPONENT", "change a node's component"),
    ("unit", "ID UNIT or -", "put a node in a unit (`-`: the default one)"),
    ("api", "ID API or -", "state a node's API (`-`: none)"),
    ("on", "ID DEV,DEV or -", "state the devices a node runs on (`-`: none)"),
    ("knob", "ID NAME VALUE or -", "set a node's knob (`-`: its default); VALUE is a number or the name of one of the knob's modes"),
    ("bind", "A.out B.in", "add an edge (a bare name is an input node)"),
    ("unbind", "A.out B.in", "remove an edge"),
    ("rebind", "A.out B.in C.out D.in", "take an edge to the last two ends"),
    ("timing", "A.out B.in T", "in-frame, late, async or iterated"),
    ("fusion", "A.out B.in F", "rules (none), fuse or apart"),
    ("edge-knob", "A.out B.in KNOB VALUE or -", "set an edge's knob"),
    ("add-gate", "A.out B.in", "add a gate to an edge"),
    ("remove-gate", "A.out B.in N", "remove gate N (counted from 0)"),
    ("gate-knob", "A.out B.in N KNOB VALUE or -", "set a gate's knob"),
    ("observe", "A.out B.in NAME or -", "the editor observes an edge under a name (`-`: not observed)"),
    ("add-unit", "NAME DEV,DEV", "add a unit with its devices"),
    ("remove-unit", "UNIT", "remove a unit"),
    ("rename-unit", "UNIT NEW", "rename a unit"),
    ("devices", "UNIT DEV,DEV or -", "a unit's devices"),
    ("add-input", "NAME TYPE", "add an input node"),
    ("remove-input", "INPUT", "remove an input node"),
    ("rename-input", "INPUT NEW", "rename an input node"),
    ("input-type", "INPUT TYPE", "change an input node's type"),
    ("input-field", "INPUT FIELD VALUE or -", "a field of an input node is the value typed, the editor's (`-`: the program's)"),
    ("add-output", "NAME A.out", "add an output node showing a port"),
    ("remove-output", "OUTPUT", "remove an output node"),
    ("rename-output", "OUTPUT NEW", "rename an output node"),
    ("output-from", "OUTPUT A.out", "what an output node shows"),
    ("lock", "INPUT FIELD [VALUE]", "make a field the value typed (the one it has, or the one given)"),
    ("drive", "INPUT FIELD", "what drives a field again (the pose flown, the size of the view)"),
    ("world", "WORLD", "the one world: it feeds every input of the program it can feed"),
    ("setting", "WORLD NAME VALUE or -", "set one of a world's settings"),
    ("goes", "OUTPUT WHERE", "where an output goes, there alone: view, nowhere or file PATH"),
    ("goes-also", "OUTPUT WHERE", "a place an output goes to beside where it goes"),
    ("goes-not", "OUTPUT WHERE", "a place an output goes to no longer, the others kept (the last: nowhere)"),
    ("show-as", "OUTPUT HOW or -", "image, by FIELD, table or `-` (as its type is): how a value is shown"),
    ("max", "OUTPUT FIELD VALUE", "a ramp's largest value (`-`: the 99th percentile of each frame)"),
    ("view-pane", "OUTPUT PLACE or -", "a value taken out of the view into a pane of its own there, its dock opened (`-`: back among the view's tiles)"),
    ("show-edge", "A.out B.in", "observe an edge and show it in the view"),
    ("show-port", "A.out", "show what an output port hands on"),
    ("save-picture", "OUTPUT PATH", "save a tile as it is shown, and beside it the value's words"),
    ("point", "TILE X Y or -", "show the element at a pixel of a tile (from 0) as if pointed at"),
    ("write", "OUTPUT on/off", "whether an output's file is written every frame"),
    ("write-one", "OUTPUT", "write the frame shown to the output's file"),
    ("option", "OPTION VALUE or -", "a compile option"),
    ("describe", "TEXT", "the program's description (`\\n` ends a line)"),
    ("insert", "TEXT", "paste source lines into the program's source, as pasting does (`\\n` ends a line)"),
    ("wait", "N/compiled/SECONDS s", "N frames; until all programs compiled or failed; that long"),
    ("window", "W H", "ask for that window size"),
    ("shot", "PATH", "save the window as a PNG"),
    ("quit", "", "close the editor, unsaved edits dropped"),
    ("tour", "[do/back/leave]", "a guided first graph, step by step; do: the step done for you; back; leave"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Command(Command),
    WaitFrames(u64),
    WaitCompiled,
    WaitSeconds(f64),
    Window([f32; 2]),
    Shot(PathBuf),
}

impl Step {
    /// Reads one line.
    pub fn parse(line: &str) -> Result<Step, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let bad = |w: &str| format!("`{w}` is not a wait: N, compiled or SECONDS s");
        Ok(match words.as_slice() {
            ["wait", "compiled"] => Step::WaitCompiled,
            ["wait", n] => Step::WaitFrames(n.parse().map_err(|_| bad(n))?),
            ["wait", n, "s"] => Step::WaitSeconds(n.parse().ok().filter(|s: &f64| s.is_finite() && *s >= 0.0).ok_or_else(|| bad(n))?),
            ["window", w, h] => {
                let side = |s: &str| s.parse().ok().filter(|v: &f32| (100.0..=20_000.0).contains(v)).ok_or(format!("`{s}` is no size of a window"));
                Step::Window([side(w)?, side(h)?])
            }
            ["shot", path] => Step::Shot(path.into()),
            ["quit"] => Step::Command(Command::Leave),
            _ => Step::Command(Command::parse(line)?),
        })
    }
}

/// Reads a script; an error names its line.
pub fn parse(text: &str) -> Result<VecDeque<Step>, String> {
    let lines = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())).filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    lines.map(|(i, l)| Step::parse(l).map_err(|e| format!("line {i}: {e}"))).collect()
}

/// What a script waits for.
enum Wait {
    Frames(u64),
    Compiled,
    Until(Instant),
    Shot,
}

/// A script being played.
#[derive(Default)]
pub struct Script {
    steps: VecDeque<Step>,
    wait: Option<Wait>,
}

/// What a script does in a frame.
pub enum Act {
    Command(Command),
    Window([f32; 2]),
    Shot(PathBuf),
}

impl Script {
    pub fn new(steps: VecDeque<Step>) -> Script {
        Script { steps, wait: None }
    }

    /// What it does this frame, up to its next wait; `compiled`: every open program's newest
    /// program is made, or is not to be.
    pub fn frame(&mut self, compiled: bool) -> Vec<Act> {
        match &mut self.wait {
            Some(Wait::Frames(n)) if *n > 1 => {
                *n -= 1;
                return vec![];
            }
            Some(Wait::Compiled) if !compiled => return vec![],
            Some(Wait::Until(t)) if Instant::now() < *t => return vec![],
            Some(Wait::Shot) => return vec![],
            _ => self.wait = None,
        }
        let mut acts = vec![];
        while self.wait.is_none()
            && let Some(step) = self.steps.pop_front()
        {
            match step {
                Step::Command(c) => acts.push(Act::Command(c)),
                Step::WaitFrames(n) => self.wait = Some(Wait::Frames(n)),
                Step::WaitCompiled => self.wait = Some(Wait::Compiled),
                Step::WaitSeconds(s) => self.wait = Some(Wait::Until(Instant::now() + Duration::from_secs_f64(s))),
                Step::Window(size) => acts.push(Act::Window(size)),
                Step::Shot(path) => {
                    self.wait = Some(Wait::Shot);
                    acts.push(Act::Shot(path));
                }
            }
        }
        acts
    }

    /// The picture asked for was taken.
    pub fn shot(&mut self) {
        if let Some(Wait::Shot) = self.wait {
            self.wait = None;
        }
    }

    pub fn ended(&self) -> bool {
        self.steps.is_empty() && self.wait.is_none()
    }
}
