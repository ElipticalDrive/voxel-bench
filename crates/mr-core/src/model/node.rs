//! A node's Rust object and what its calls and a native API's built code see when they run.
use super::*;

/// A node's Rust object as [`Any`], for code that knows its concrete type (a native API's
/// built code calling the component's own functions with it). Every type has it.
pub trait AsAny {
    /// The object as [`Any`].
    fn as_any(&self) -> &dyn Any;
    /// The object as [`Any`], mutable.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Any> AsAny for T {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A node in the dynamic form: its inputs read through the system and every output stored. It
/// has no control of its own: the system calls its functions, by index into
/// [`Component::functions`], when and as often as it decides.
pub trait DynNode: Send + AsAny {
    /// Runs function `function` (index into [`Component::functions`]) once for the call's index,
    /// reading and writing through `io`.
    fn call(&mut self, function: usize, io: &mut Io);
    /// Per output, the grid the value it wrote last was written over, where it hands on a
    /// value written elsewhere and knows it (the system's own nodes do); empty: none known.
    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        vec![]
    }
    /// The grid the value of input `input` is read over, where a node standing for others (the
    /// system's own) knows it of the one reading it: what a late value is fitted to, as to the
    /// grid of a function reading it at its own index.
    fn read_over(&self, _input: usize) -> Option<crate::GridSize> {
        None
    }
    /// Whether it only hands on (the system's own nodes): the value on its one output is the one
    /// on its one input, known to be written over the grid that one was.
    fn hands_on(&self) -> bool {
        false
    }
    /// For a joining part (the system's own): the split whose join joins what it reads, the
    /// one the bundle carries or a program's in its place ([`crate::split`]).
    fn joins(&self) -> Option<&crate::Splitting> {
        None
    }
    /// For a splitting part (the system's own): the split it divides by.
    fn splits(&self) -> Option<&crate::Splitting> {
        None
    }
    /// For the node's code in an API holding words: a number that changes whenever
    /// [`DynNode::words`] would.
    fn words_version(&self) -> u64 {
        0
    }
    /// For the node's code in an API holding words: the contents of its bindings, from the
    /// node's state where it lives (its layout is the component's own business).
    fn words(&self) -> Vec<Vec<u32>> {
        vec![]
    }
    /// [`DynNode::words`] for whoever holds them as they were at the version `since`
    /// ([`DynNode::words_version`]): `None` for a binding unchanged since then, whose words are so
    /// neither made nor compared again. As many as [`DynNode::words`] gives; all of them unless
    /// the node knows better.
    fn words_since(&self, since: u64) -> Vec<Option<Vec<u32>>> {
        let _ = since;
        self.words().into_iter().map(Some).collect()
    }
    /// For a node whose state lives in an API that cannot allocate while it runs (its
    /// functions writing state run there): called after the calls that ran there as one unit
    /// (see [`crate::Program`]), with `read(K)` giving its binding `K` as they left it. If its
    /// code asked for more room than its bindings have (in words of its own, read here), it
    /// returns the new contents of every binding, the old contents moved across; the system
    /// then replaces them and runs the unit again. `None`: nothing to grow.
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        let _ = read;
        None
    }
    /// The bindings [`DynNode::grow`] reads to decide whether it grows: the system reads them
    /// with the unit's other checks, in one wait; any other binding it reads costs a wait of
    /// its own.
    fn grow_reads(&self) -> Vec<usize> {
        vec![]
    }
    /// For a node whose code runs in an API holding words and may refuse an input outside what
    /// it accepts (code cannot stop there): the bindings its code marks a refusal in. The
    /// system reads them with the unit's other checks, in the same wait. Native code refuses
    /// by [`crate::refuse`] instead, where it meets the input; both read alike.
    fn refusal_reads(&self) -> Vec<usize> {
        vec![]
    }
    /// Given the bindings [`DynNode::refusal_reads`] names as the unit left them (`read(K)`):
    /// why the node refused, if its code marked a refusal. The run then fails, naming the
    /// node and `refused: REASON` (the text [`crate::refuse`] gives native code), and the
    /// program stays failed.
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        let _ = read;
        None
    }
    /// Whether [`DynNode::take_words`] is implemented: a node whose state lives in an API
    /// holding words can then have its open functions called natively elsewhere.
    fn takes_words(&self) -> bool {
        false
    }
    /// Makes the node's state what `words` (the contents of its bindings, as its code in the
    /// owning API left them) say; the inverse of [`DynNode::words`]. Called before a native
    /// call of one of its open functions when the owner's copy changed since.
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let _ = words;
        unreachable!("take_words called on a node that does not take words")
    }
}

/// What a call sees: the values bound to its inputs, places for its outputs, the extent of the
/// grid it knows and, for a function over a grid, the cells of it it covers.
pub struct Io<'a> {
    pub(crate) inputs: Vec<Option<&'a Value>>,
    pub(crate) outputs: Vec<Option<Value>>,
    /// Width and height of the grid the call knows ([`FnDecl::known_extent`]): a function over
    /// a grid its own; any other the grid it scatters into or writes whole first; `[0, 0]`
    /// for none.
    pub extent: [u32; 2],
    /// The cells of its grid a function over a grid covers: all of them unless its node is split,
    /// on a work group or across devices. It writes one value per cell of these, in their order,
    /// and the system joins the shares as the output's type says ([`crate::Split::join`]).
    /// Inputs read at its own index hold the whole grid (one element per index: an index past
    /// a value's end holds the empty element).
    pub cells: crate::Cells,
    /// For a function over items given a member's piece of a set: which of the set's items those
    /// are, and how many the set has ([`Io::items`]).
    pub(crate) share: Option<(crate::Cells, u32)>,
    /// Per output, whether nothing reads what the call writes there ([`Io::wants`]).
    pub(crate) unread: Vec<bool>,
    /// Per output, whether the system asks for its nearest-wins scatter's keys.
    pub(crate) keys_wanted: Vec<bool>,
    /// Per output, the keys handed.
    pub(crate) keys: Vec<Option<Vec<u32>>>,
    /// The program's count of calls through open values' dynamic forms.
    pub(crate) open_calls: std::sync::Arc<crate::OpenCalls>,
    /// Per input, its port's stored form.
    pub(crate) stored_in: Vec<Option<&'a Stored>>,
    /// Per output, its port's stored form.
    pub(crate) stored_out: Vec<Option<&'a Stored>>,
    /// The producers whose values the program running the call reads ([`Io::newer_waits`]).
    pub(crate) newer: &'a [crate::asynchronous::Feed],
}

impl Io<'_> {
    /// Where the values this call makes count their calls through dynamic forms.
    pub fn open_calls(&self) -> &std::sync::Arc<crate::OpenCalls> {
        &self.open_calls
    }
    /// Whether a newer value waits for the part running this call than those its run took: one
    /// of an asynchronous edge it reads arrived since the run began (or the producer of one
    /// failed). Asked by long work at points of its own choosing, which then goes on, starts
    /// anew or takes the newer value in (a part's next run takes it); a part never asking
    /// finishes its work first and pays nothing. Asked of the system's state, not of the
    /// inputs: an input node the caller sets is no such edge, and code of a device's own (a
    /// dispatch) is not interrupted; only a call the CPU runs asks.
    pub fn newer_waits(&self) -> bool {
        self.newer.iter().any(crate::asynchronous::Feed::waiting)
    }
    /// How many cells of its grid a function over a grid covers: one value per cell of each
    /// output it writes at its own index.
    pub fn count(&self) -> usize {
        self.cells.len()
    }
    /// The indices of those cells, each its column and its row, in the order the call writes
    /// their values.
    pub fn places(&self) -> impl Iterator<Item = [u32; 2]> + use<> {
        self.cells.spans(self.extent[0]).flat_map(|(y, xs)| xs.map(move |x| [x, y]))
    }
    /// The same indices, each as one number, the grid's cells counted row by row.
    pub fn indices(&self) -> impl Iterator<Item = u32> + use<> {
        self.cells.runs().to_vec().into_iter().flatten()
    }
    /// For a function over items: how many items the set has, and each of `given`, the items the
    /// call is given of it, in order, with its own index in the set. The call of a member of a
    /// work group is given a piece of the set; any other all of it.
    pub fn items<I: ExactSizeIterator>(&self, given: I) -> (u32, impl Iterator<Item = (u32, I::Item)> + use<I>) {
        let all = given.len() as u32;
        let (cells, count) = self.share.clone().unwrap_or_else(|| (crate::Cells::from(0..all), all));
        assert_eq!(cells.len(), given.len(), "a piece holds the items of its share");
        (count, cells.runs().to_vec().into_iter().flatten().zip(given))
    }
    /// The value on input `i` as the system holds it, if connected.
    pub fn value(&self, i: usize) -> Option<&Value> {
        self.inputs[i]
    }
    /// The value on input `i`, of the type the input declares.
    pub fn input<T: Any>(&self, i: usize) -> &T {
        self.input_if::<T>(i)
            .unwrap_or_else(|| panic!("input {i} has no value this run"))
    }
    /// The value on input `i` if it is connected (an optional or alternative input).
    pub fn input_if<T: Any>(&self, i: usize) -> Option<&T> {
        self.inputs[i].map(|v| {
            v.downcast_ref()
                .unwrap_or_else(|| panic!("input {i} is not a {}", std::any::type_name::<T>()))
        })
    }
    /// Stores output `i`. The program lets go of a value before it calls its writer again: a
    /// node that keeps what it gave in an [`std::sync::Arc`] patches it in place
    /// ([`std::sync::Arc::make_mut`]), copied only while a reader holds it.
    pub fn put<T: Any + Send + Sync>(&mut self, i: usize, value: T) {
        self.outputs[i] = Some(Box::new(value));
    }
    /// The value output `i` holds so far in this call, if one was stored.
    pub fn output(&self, i: usize) -> Option<&Value> {
        self.outputs[i].as_ref()
    }
    /// The value output `i` holds so far in this call, taken out (none left stored).
    pub fn take_output(&mut self, i: usize) -> Option<Value> {
        self.outputs[i].take()
    }
    /// Stores output `i` from a value as the system holds it (of the output's carried type).
    pub fn put_value(&mut self, i: usize, value: Value) {
        self.outputs[i] = Some(value);
    }
    /// Whether anything reads what the call writes to output `i` (a port of members: to one of
    /// its members). One nothing reads may be left out, with the work it alone needs: a value put
    /// there is thrown away. The answer stands for the whole call, so it is asked once, before
    /// any loop.
    pub fn wants(&self, i: usize) -> bool {
        !self.unread.get(i).copied().unwrap_or(false)
    }
    /// Whether the system asks for the keys of output `i`, a nearest-wins scatter: then the
    /// call must hand them ([`Io::put_keys`]), or it fails.
    pub fn wants_keys(&self, i: usize) -> bool {
        self.keys_wanted.get(i).copied().unwrap_or(false)
    }
    /// Hands the distance that won at each index of output `i`'s grid (`None` where nothing
    /// landed; indices past the end none), when [`Io::wants_keys`].
    pub fn put_keys(&mut self, i: usize, nearest: &[Option<f32>]) {
        self.keys[i] = Some(keys_of(nearest));
    }
}

/// The keys ([`crate::nearest_key`], 0 for none) of the distances that won.
fn keys_of(nearest: &[Option<f32>]) -> Vec<u32> {
    nearest.iter().map(|d| d.map_or(0, crate::nearest_key)).collect()
}

/// What code a native API built sees when it runs: what its bindings are bound to (by the
/// [`crate::Bind`]s its build returned, in order), places for the outputs it writes, and the
/// grid it covers whole.
pub struct Group<'a> {
    pub(crate) binds: Vec<Bound<'a>>,
    /// As [`Io::extent`].
    pub extent: [u32; 2],
    /// Width and height of every grid the function states ([`FnDecl::extents`]), in order.
    pub extents: Vec<[u32; 2]>,
    /// Whether the build is only asked whether its nodes' objects are of the types its code
    /// takes ([`Group::probing`]).
    pub(crate) probe: bool,
    /// While probing: the bindings whose node object is not of the type the code takes.
    pub(crate) unfit: Vec<usize>,
}

/// A node's Rust object as built code takes it ([`Group::node`]): the object itself, absent
/// only while probing, when the code returns before using it.
pub struct NodeRef<'a, T>(Option<&'a mut T>);

impl<T> std::ops::Deref for NodeRef<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        self.0.as_deref().expect("a node object, not used while probing")
    }
}

impl<T> std::ops::DerefMut for NodeRef<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        self.0.as_deref_mut().expect("a node object, not used while probing")
    }
}

pub(crate) enum Bound<'a> {
    Node(&'a mut dyn Any),
    Input(Option<&'a Value>),
    Output(Option<Value>),
    /// [`crate::Bind::Keys`]: whether asked for, and the keys handed.
    Keys(bool, Option<Vec<u32>>),
    Other,
}

impl<'a> Group<'a> {
    /// The Rust object of the node bound at `k` ([`crate::Bind::State`]), taken once. Built
    /// code takes its nodes first, then returns if [`Group::probing`].
    pub fn node<T: Any>(&mut self, k: usize) -> NodeRef<'a, T> {
        self.node_mut(k)
    }
    /// The Rust object of the node bound at `k`, to write its state; taken once.
    pub fn node_mut<T: Any>(&mut self, k: usize) -> NodeRef<'a, T> {
        match std::mem::replace(&mut self.binds[k], Bound::Other) {
            Bound::Node(n) => match n.downcast_mut() {
                Some(n) => NodeRef(Some(n)),
                None if self.probe => {
                    self.unfit.push(k);
                    NodeRef(None)
                }
                None => panic!("binding {k} is not a {}", std::any::type_name::<T>()),
            },
            _ => panic!("binding {k} is not a node, or was taken"),
        }
    }
    /// Whether the code is only asked whether its nodes' objects are of the types it takes: it
    /// takes them ([`Group::node`]) and returns, using nothing else.
    pub fn probing(&self) -> bool {
        self.probe
    }
    /// The value bound at `k` as given, of whatever type, if its input is connected.
    pub fn value_if(&self, k: usize) -> Option<&'a Value> {
        match self.binds[k] {
            Bound::Input(v) => v,
            _ => panic!("binding {k} is not an input"),
        }
    }
    /// The value bound at `k` ([`crate::Bind::Input`]).
    pub fn input<T: Any>(&self, k: usize) -> &'a T {
        self.input_if(k)
            .unwrap_or_else(|| panic!("binding {k} has no value this run"))
    }
    /// The value bound at `k` if its input is connected.
    pub fn input_if<T: Any>(&self, k: usize) -> Option<&'a T> {
        match self.binds[k] {
            Bound::Input(v) => v.map(|v| {
                v.downcast_ref().unwrap_or_else(|| {
                    panic!("binding {k} is not a {}", std::any::type_name::<T>())
                })
            }),
            _ => panic!("binding {k} is not an input"),
        }
    }
    /// Stores the output bound at `k` ([`crate::Bind::Output`]).
    pub fn put<T: Any + Send + Sync>(&mut self, k: usize, value: T) {
        match &mut self.binds[k] {
            Bound::Output(v) => *v = Some(Box::new(value)),
            // While probing nothing is bound but nodes, and nothing written is kept.
            _ if self.probe => {}
            _ => panic!("binding {k} is not an output"),
        }
    }
    /// Whether the system asks for the keys bound at `k` ([`crate::Bind::Keys`]).
    pub fn wants_keys(&self, k: usize) -> bool {
        matches!(self.binds[k], Bound::Keys(true, _))
    }
    /// Hands the keys bound at `k`, as [`Io::put_keys`].
    pub fn put_keys(&mut self, k: usize, nearest: &[Option<f32>]) {
        match &mut self.binds[k] {
            Bound::Keys(_, v) => *v = Some(keys_of(nearest)),
            _ => panic!("binding {k} is not keys"),
        }
    }
}
