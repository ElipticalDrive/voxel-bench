//! A script of the editor (`MR_EDITOR_SCRIPT=FILE`): one command per line, blank lines and
//! lines starting with `#` skipped. The commands are those the UI gives, the graph shown being
//! the one meant; `-` takes a value out (its declared default, or none).
//!
//! ```text
//! open graphs/some.graph
//! open-beside graphs/some.graph
//! new
//! select some
//! save
//! save-as target/some.graph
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
//! collapse left on
//! dock-size right 0.4
//! split 0.5
//! swap
//! scale 1.25
//! text-scale 1.1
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
//! ask kernel n
//! ask api n
//! ask on n
//! ask devices k
//! ask new-kernel k
//! ask file filter some
//! ask file-beside
//! ask world i
//! ask goes o
//! ask reference filter some
//! choose some_component
//! menu background 0 0
//! menu node n
//! menu input i
//! menu output o
//! menu edge a.out b.in
//! menu out a.out
//! menu in b.in
//! dismiss
//! connect a.out b.in
//! rewire a.out b.in a.out c.in
//! drag from a.out 120 -40
//! drag into b.in 120 -40
//! drag edge a.out b.in into 120 -40
//! drag output o 120 -40
//! drag -
//! copy
//! paste
//! paste 120 -40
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
//! kernel n k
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
//! add-kernel k dev,dev1
//! remove-kernel k
//! rename-kernel k l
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
//! output-knob o some_feature 0
//! lock i x
//! lock i x 3.5
//! drive i x
//! world i some_world
//! setting some_world size 64
//! setting some_world size -
//! goes o view
//! show-as o image
//! show-as o by t
//! show-as o table
//! show-as o -
//! max o t 40
//! max o t -
//! show-edge a.out b.in
//! show-port a.out
//! save-picture o target/o.png
//! point 0 120 40
//! point -
//! goes o file target/some.ppm
//! goes o nowhere
//! write o on
//! write-one o
//! isolate process
//! isolate thread
//! option fuse 0
//! option fuse -
//! check off
//! check now
//! reference graphs/some.graph
//! reference -
//! describe The first line.\nThe second.
//! insert node n = some_component\nnode m = some_component
//! replace # A graph.\ninput i : SomeType\nnode n = some_component
//! wait 10
//! wait compiled
//! wait 1.5 s
//! window 1200 700
//! shot target/editor/some.png
//! quit
//! ```
//!
//! `open` shows the graph if it is open already, `open-beside` opens it another time.
//! `hold` holds the worlds' values; `fly AHEAD RIGHT UP YAW PITCH` moves and turns the pose
//! flown (lengths, radians). `bind A.out B.in` adds an edge (a bare name is an input node);
//! `rebind` takes the edge between the first two ends to the last two; a timing is `in-frame`,
//! `late`, `async` or `iterated`; a fusion mark `rules` (none), `fuse` or `apart`; gates are
//! counted from 0. `pick` selects one item of the canvas (`pick -` none), `pick-also` another
//! beside it, `delete` removes what is selected. `move` puts a node's top left corner at a
//! place of the canvas, `fold` folds its knobs (an input's fields) away, `tidy` lays every node
//! out anew. `zoom` shows an item (or the graph) in the canvas's middle, `look X Y ZOOM` a
//! point, `fit` the whole graph until the next. A node's knob is set by `knob`. `describe` and `replace` take the rest of the line, `\n` ending lines in it.
//!
//! `pick ... of GRAPH` shows that graph, the item selected; `add-at` adds a node at a place, as a
//! component dragged onto the canvas. `section KEY on|off` opens or folds a group of the status
//! (`status/graph NAME`, `status/builds`) or the library (`library/type NAME`,
//! `library/component NAME`, `library/edge types`); `filter` says the words the library's entries
//! shown have, `log-kind` whether the log shows lines of a kind, `copy-log` copies the lines
//! shown; `clear-builds` removes every build kept on disk.
//!
//! The panes are graph, view, inspector, keys, status, library, text and log; their places the groups of tabs
//! left, right, right-lower and bottom, the centre and a window. `show` brings a pane in front
//! and opens its dock (`front`: its tab alone); `dock` takes it to a place, `collapse` makes a
//! dock a strip, `dock-size` gives it a share of the window, `split` the upper right tabs theirs
//! of the right dock; `swap` is the toolbar's ⇄. `heard` takes the notice of a start away.
//!
//! `ask` opens a picker (`filter` and the words typed in it last): of the component of a new
//! node at a place, bound by a wire from an output or into an input; of another component of a
//! node; of a new input node's type or one's there; of what a new output node or one there
//! shows; of a node's kernel, API or devices; of a kernel's devices, or the first of a new
//! kernel; of a graph file; of the world feeding an input; of where an output goes; of the reference
//! graph. `choose` picks one of its entries by its key (its name; `-`: none
//! stated; `New`: an empty graph), `menu` opens a menu, `dismiss` closes either. `connect` binds
//! as a wire dropped on an input does (what is bound there gives way); `rewire` takes an edge
//! to other ends likewise; `drag` holds a wire at a place of the canvas (a new one, an edge's
//! end, what an output node shows), `drag -` lets it go with nothing done. `copy`, `paste` and
//! `duplicate` are of what is selected; `insert` adds a graph's text to what is there.
//!
//! `lock` makes a field of an input node the value typed (the one it has, or the one given), kept
//! in the graph's text, `drive` what drives it again (the pose flown, the size of the view);
//! `world` says which world feeds an input, `setting` sets one of a world's settings. `goes` says
//! where an output goes, `write` whether its file is written every frame, `write-one` writes the
//! frame shown. `show-as` says how an output or observed edge is shown in the view (`-`: as its
//! type is), `max` the largest value of a field's ramp (`-`: the 99th percentile of each frame's
//! finite values). `show-edge` observes an edge and shows it in the view, `show-port` what an
//! output port hands on; `save-picture` saves a tile as it is shown and beside it the value's
//! words, `point` shows the element at a pixel of a tile (counted from 0) as if pointed at.
//! `isolate` and `option` say how the graph is run and compiled, `check` whether the
//! first frame after each compile is compared with the reference renderer's (`check now`: the
//! frame shown), `reference` what that is (`-`: the default).
//!
//! `wait N` waits N of the window's frames; `wait compiled` until every open graph gave a frame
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

    /// What it does this frame, up to its next wait; `compiled`: every open graph's newest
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
