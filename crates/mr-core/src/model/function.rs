//! A component's functions and the facts each states: domain, reads, writes.
#[cfg(doc)]
use super::*;
use super::Knobs;

/// How a value's stored words give a grid's width and height: declared once, as a `static`, and
/// the same shape is that one static. A static has one address; a function may have several (a
/// copy in each part of the build using it), so two uses of one function need not compare equal.
#[derive(Debug)]
pub struct Shape(fn(&[u32]) -> [u32; 2]);

impl Shape {
    /// The shape `of` the words gives.
    pub const fn new(of: fn(&[u32]) -> [u32; 2]) -> Shape {
        Shape(of)
    }
    /// The width and height `words` state.
    pub fn of(&self, words: &[u32]) -> [u32; 2] {
        (self.0)(words)
    }
}

/// How a node's own knobs give a grid's width and height: declared once, as a `static`, and
/// compared by its address, as a [`Shape`] is.
#[derive(Debug)]
pub struct KnobShape(fn(&Knobs) -> [u32; 2]);

impl KnobShape {
    /// The shape `of` the knobs gives.
    pub const fn new(of: fn(&Knobs) -> [u32; 2]) -> KnobShape {
        KnobShape(of)
    }
    /// The width and height `knobs` state.
    pub fn of(&self, knobs: &Knobs) -> [u32; 2] {
        (self.0)(knobs)
    }
}

/// What a grid's width and height are stated from (its indices run row by row, `width *
/// height` of them): what the running program changes is an input's value, what something
/// outside it controls a knob of the node.
#[derive(Clone, Copy, Debug)]
pub enum GridSize {
    /// A value: input `input` of the function's node, whose stored words `shape` turns into
    /// the size. The value's edge type states the shapes it gives. Two grids stated from the
    /// same value by the same shape are the same grid. The system reads the value before the
    /// function runs, as it reads any input the function reads. Exported by its own name
    /// (`Extent { input, shape }`).
    Extent {
        /// The input (index among the node's inputs) whose value states the size.
        input: usize,
        /// The width and height from the words of that input's stored value.
        shape: &'static Shape,
    },
    /// The node's own knobs, as they stand when the function runs: one set while the program
    /// runs gives the new size from the next run on. Two functions of one node by the same
    /// shape run over the same grid; those of two nodes never, each having knobs of its own.
    Knobs(&'static KnobShape),
}

impl GridSize {
    /// The input whose value states the size; none for one the node's knobs state.
    pub fn input(self) -> Option<usize> {
        match self {
            GridSize::Extent { input, .. } => Some(input),
            GridSize::Knobs(_) => None,
        }
    }
    /// The width and height for a node made of `knobs`, `words` giving the stored words of the
    /// value on an input; none where that input has none.
    pub(crate) fn of(self, knobs: &Knobs, words: impl FnOnce(usize) -> Option<Vec<u32>>) -> Option<[u32; 2]> {
        match self {
            GridSize::Extent { input, shape } => Some(shape.of(&words(input)?)),
            GridSize::Knobs(shape) => Some(shape.of(knobs)),
        }
    }
}

impl PartialEq for GridSize {
    fn eq(&self, other: &GridSize) -> bool {
        match (self, other) {
            (GridSize::Extent { input: a, shape: x }, GridSize::Extent { input: b, shape: y }) => a == b && std::ptr::eq(*x, *y),
            (GridSize::Knobs(x), GridSize::Knobs(y)) => std::ptr::eq(*x, *y),
            (GridSize::Extent { .. }, GridSize::Knobs(_)) | (GridSize::Knobs(_), GridSize::Extent { .. }) => false,
        }
    }
}

impl Eq for GridSize {}

/// What one call of a function covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Domain {
    /// Once per run.
    Once,
    /// Once per item of the set an input carries (its index).
    /// Once per item of the set carried by input `input`, in that input's order.
    Items {
        /// The input (index among the node's inputs) carrying the set.
        input: usize,
    },
    /// Once per index of a grid of the size stated ([`GridSize`]). Calls are told their index (column
    /// and row) and the grid's width and height.
    Grid(GridSize),
    /// Called with any argument by whoever reads the output (a ray, a cell). In the dynamic
    /// form the node hands over, once per run, a value whose functions readers call.
    Open,
}

/// How a function reads one of its inputs or the node's own state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// At the call's own index (pointwise). A once-a-run function has no index and states
    /// none.
    AtOwn,
    /// At any index (gather).
    AtAny,
    /// By calling the input's open functions.
    Calls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// What a function reads: one of its inputs, or the node's state.
pub enum Read {
    /// One of its inputs, read the way `how` says.
    Input {
        /// The input, by index among the node's inputs.
        input: usize,
        /// At which index it is read.
        how: Access,
    },
    /// The node's own state.
    State,
}

/// How a function writes an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// One value at its own index (for `Once`, the run's one value).
    One,
    /// Zero or more items into a set.
    Emit,
    /// Zero or more items of work into a set, which ends when fed back: bound to the input the
    /// node runs over by an iterated edge, a round's work leads to less, until none is emitted
    /// (a tile split into smaller tiles, until none is left to split). Apart from that
    /// statement, as [`Out::Emit`]; only such a write may be fed back to itself.
    Work,
    /// A value of open functions that readers call.
    Callable,
    /// Values written at any indices of the output, a grid of the size stated, any number per
    /// call, several landing on one index combined as stated. The domain need not be the
    /// output's: a function over items may scatter into a grid.
    Scatter(Combine, GridSize),
    /// The whole grid of the size stated, by the one call of a once-a-run function (each value
    /// may follow from those before it, as errors passed on along the rows): its node's own
    /// [`DynNode::call`] in a native API, never code built together.
    Whole(GridSize),
}

impl Out {
    /// Whether the write emits items into a set ([`Out::Emit`] or [`Out::Work`]).
    pub fn emits(self) -> bool {
        matches!(self, Out::Emit | Out::Work)
    }
}

/// How a scatter combines the values landing on one index. The list grows when a technique
/// needs more; every match over it is complete, so a further one is refused by the compiler
/// wherever it is not yet handled, never taken for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    /// Each value comes with a distance; the nearest wins (ties: any of them). An index
    /// nothing lands on holds what the function states as empty. Where the system asks
    /// ([`Io::wants_keys`], [`Group::wants_keys`]: the scatter's grids are joined, those of the
    /// rounds it is read after or those of the shares its node is split into),
    /// the function also hands it the distance that won at each index ([`Io::put_keys`]), as
    /// the built code of every API does ([`crate::Bind::Keys`]).
    Nearest,
    /// Each index is written at most once (by one call, once); an index nothing lands on holds
    /// the empty value.
    Unique,
    /// As the element's type states ([`crate::Element::COMBINE`]): every value landing on an
    /// index combined into it by the type's combine, in the order they land where it is ordered;
    /// an index nothing lands on holds the combine's empty element.
    Stated,
}

impl Combine {
    /// Whether a scatter of it hands the key that won at each index where the system asks
    /// ([`crate::Io::wants_keys`]): the grids of rounds and of shares join by those keys.
    pub fn keyed(self) -> bool {
        match self {
            Combine::Nearest => true,
            Combine::Unique | Combine::Stated => false,
        }
    }
    /// Joins `from`, a later grid of the scatter (elements of `size` words), into `into`, the
    /// join so far of earlier ones of the same extent, by this combine: unique, each index
    /// nothing landed on so far (all its words zero) taken from `from`; nearest wins, each index
    /// whose key in `keys` (`from`'s, then the join's, one per index) is strictly nearer, with
    /// its key (among equally near ones the earlier); stated, each index combined by `stated`,
    /// the native code of the type's combine ([`crate::CombineCode::Native`]). Keys and that code
    /// are asked only by the combine that needs them.
    pub fn join_words(
        self,
        size: usize,
        into: &mut [u32],
        from: &[u32],
        keys: Option<(&[u32], &mut [u32])>,
        stated: Option<crate::NativeCombine>,
    ) {
        assert_eq!(into.len(), from.len(), "a scatter's grid changed size between the grids joined");
        let pairs = into.chunks_mut(size).zip(from.chunks(size));
        match self {
            Combine::Unique => {
                for (a, w) in pairs.filter(|(a, _)| a.iter().all(|&x| x == 0)) {
                    a.copy_from_slice(w);
                }
            }
            Combine::Nearest => {
                let (keys, best) = keys.expect("a nearest-wins join is given its keys");
                for ((a, w), (&k, b)) in pairs.zip(keys.iter().zip(best.iter_mut())) {
                    if k > *b {
                        *b = k;
                        a.copy_from_slice(w);
                    }
                }
            }
            Combine::Stated => {
                let op = stated.expect("a stated join is given the code of its combine");
                for (a, w) in pairs {
                    op(a, w);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// What a function writes: the node's state, or one of its outputs.
pub enum Write {
    /// The node's own state.
    State,
    /// The output `port` (index among the node's outputs), written the way `how` says.
    Output {
        /// The output, by index among the node's outputs.
        port: usize,
        /// What the function writes into it.
        how: Out,
    },
    /// An output the function's code writes and nothing of the program reads: stated by the
    /// compiler alone, in the place of the [`Write::Output`] declared. Its value is kept
    /// nowhere; its place among the writes and its extent stand, as the code is written by them.
    Unread {
        /// The output, by index among the node's outputs.
        port: usize,
        /// What the function's code writes into it.
        how: Out,
    },
}

impl Write {
    /// The output written and how, read or not; none for the state.
    pub fn output(self) -> Option<(usize, Out)> {
        match self {
            Write::Output { port, how } | Write::Unread { port, how } => Some((port, how)),
            Write::State => None,
        }
    }
}

/// One function of a component and the facts it states. The list of facts may grow when a
/// technique needs more. A declaration starts from [`FnDecl::new`] and states only what
/// differs from it.
#[derive(Clone, Debug)]
pub struct FnDecl {
    /// The function's name, as the component's code and native objects know it.
    pub name: &'static str,
    /// What one call covers.
    pub domain: Domain,
    /// What it reads.
    pub reads: Vec<Read>,
    /// What it writes.
    pub writes: Vec<Write>,
    /// Whether it has no effect beyond what `writes` declares: its result follows from its
    /// arguments and the node's state it reads, nothing else. True unless stated false.
    pub pure: bool,
    /// The APIs it has code for.
    pub apis: Vec<&'static str>,
    /// For a once-a-run function writing only state: that state only chooses among samplings
    /// the checks hold equally good ([`Samplings`]).
    pub chooses: Option<Samplings>,
    /// How many calls run as one band: consecutive calls in the domain's order (items in
    /// order; a grid row by row) that share room the component's code declares and wait for
    /// each other, as the threads of one group on a GPU. 1: each call runs alone. Above 1 only
    /// over items or a grid, reading nothing at its own index, at most the largest band each
    /// API it has code for runs ([`crate::ApiFacts::band`]); never fused as a writer or
    /// split.
    pub band: u32,
}

/// A once-a-run function's write of state that only chooses among samplings the checks hold
/// equally good: a run counter choosing a jitter, or the phase of a checkerboard. Losing one
/// of its updates leaves a run sampled otherwise, not worse, so a check need not find it
/// worse; in return the check runs the technique with that state at several values and
/// requires its scores to agree, each share of equal elements within `spread` of the others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Samplings {
    /// How far apart the shares of equal elements (0 to 1) may be for different values of the
    /// state.
    pub spread: f64,
}

impl FnDecl {
    /// The function `name` over `domain`, stating nothing else: no reads, no writes, pure,
    /// code for no API, choosing no sampling, each call alone
    /// (`pure: false, ..FnDecl::new(name, domain)`).
    pub fn new(name: &'static str, domain: Domain) -> FnDecl {
        FnDecl {
            name,
            domain,
            reads: vec![],
            writes: vec![],
            pure: true,
            apis: vec![],
            chooses: None,
            band: 1,
        }
    }
    /// Whether it writes the node's state.
    pub fn writes_state(&self) -> bool {
        self.writes.contains(&Write::State)
    }
    /// Whether it reads the node's state.
    pub(crate) fn reads_state(&self) -> bool {
        self.reads.contains(&Read::State)
    }
    /// Whether it reads input `input`: by a read it states, or as the value its grid's extent
    /// or that of a grid it scatters into or writes whole is stated from (a grid the node's
    /// knobs size reads no input).
    pub fn reads_input(&self, input: usize) -> bool {
        self.reads.iter().any(|r| matches!(r, Read::Input { input: i, .. } if *i == input))
            || self.extents().any(|e| e.input() == Some(input))
    }
    /// The extents it states: its own grid's, then those of the grids it scatters into or writes
    /// whole, read or not, in write order.
    pub fn extents(&self) -> impl Iterator<Item = GridSize> + '_ {
        let own = match self.domain {
            Domain::Grid(e) => Some(e),
            _ => None,
        };
        own.into_iter().chain(self.writes.iter().filter_map(|w| match w.output() {
            Some((_, Out::Scatter(_, e) | Out::Whole(e))) => Some(e),
            _ => None,
        }))
    }
    /// Its [`FnDecl::extents`], to state otherwise.
    pub(crate) fn extents_mut(&mut self) -> impl Iterator<Item = &mut GridSize> {
        let own = match &mut self.domain {
            Domain::Grid(e) => Some(e),
            _ => None,
        };
        own.into_iter().chain(self.writes.iter_mut().filter_map(|w| match w {
            Write::Output { how, .. } | Write::Unread { how, .. } => match how {
                Out::Scatter(_, e) | Out::Whole(e) => Some(e),
                _ => None,
            },
            Write::State => None,
        }))
    }
    /// The extent of the grid a call knows ([`Io::extent`]): its own grid's, else that of
    /// the first grid it scatters into or writes whole.
    pub(crate) fn known_extent(&self) -> Option<GridSize> {
        self.extents().next()
    }
    /// The extent of the grid it writes output `port` (index) over, if it does: its own grid for
    /// one value at its own index, the grid stated for a scatter or one written whole.
    pub fn grid_written(&self, port: usize) -> Option<GridSize> {
        self.writes.iter().find_map(|w| match (*w, self.domain) {
            (Write::Output { port: p, how: Out::One }, Domain::Grid(e)) if p == port => Some(e),
            (Write::Output { port: p, how: Out::Scatter(_, e) | Out::Whole(e) }, _) if p == port => Some(e),
            _ => None,
        })
    }
    /// Its own grid's extent, where it reads input `input` at its own index of it.
    pub(crate) fn grid_read(&self, input: usize) -> Option<GridSize> {
        match self.domain {
            Domain::Grid(e) if self.reads.contains(&Read::Input { input, how: Access::AtOwn }) => Some(e),
            _ => None,
        }
    }
    /// Whether it writes output `port` (index), for something that reads it.
    pub fn writes_output(&self, port: usize) -> bool {
        self.writes
            .iter()
            .any(|w| matches!(w, Write::Output { port: p, .. } if *p == port))
    }
    /// Whether its code writes output `port` (index) and nothing reads it ([`Write::Unread`]).
    pub(crate) fn leaves_unread(&self, port: usize) -> bool {
        self.writes.iter().any(|w| matches!(w, Write::Unread { port: p, .. } if *p == port))
    }
    /// How its code writes output `port` (index), read or not, if it does.
    pub(crate) fn how_written(&self, port: usize) -> Option<Out> {
        self.writes.iter().filter_map(|w| w.output()).find(|w| w.0 == port).map(|w| w.1)
    }
}
