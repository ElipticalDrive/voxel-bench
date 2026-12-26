# Target architecture: symbolic form
#
# Derived from the document in architecture/, statement by statement, in its sections and its order.
# The prose is the authority. Where this file and the prose disagree, this file is wrong and
# is corrected; a change of meaning is made in the prose first (by its rules) and then here.
# Its use: a design, a step or a piece of code is held against rules by their ids, and a rule
# that cannot be written down sharply shows where the prose is vague.
# Checked by scripts/spec.py (every word declared, every reference real, sections as in the
# document). `scripts/spec.py G12` prints a rule.

## Notation
# sort A, B < C         kinds of things (B is a kind of C)
# enum E = X | Y | ..   the values of E; `..`: never complete, more are added as needed
# fn f : A -> B         an attribute. {B}: a set, [B]: a sequence, B?: may be absent
# rel r(A, B)           a relation: holds or does not
# const c : A           one named thing
# ID who mode formula   a rule; indented lines continue it
#   who   o        the owner's statement (o:MM-DD: dated 2026-MM-DD)
#         p        the agent's statement, the document's ◇: holds as the others do; the owner may overrule it
#   mode  is       a definition: what a word means
#         must     always holds
#         never    never holds
#         may      a freedom, not to be taken away
#         default  holds when the user chose nothing; the user can change it
#         accept   a cost or risk taken knowingly; not a defect
#         open     undecided
# Formulas: all x: S | F    some x: S | F    no x: S | F    one    =>  <=>  =  !=  <  <=
#   and  or  not  in  if then else  when  unless  only (nothing else does).
#   Words of one or two characters are variables. "Quoted text" is prose not made symbolic.
#   [G12] names a rule. `--` starts a remark.
sort Any, Bool, Nat, Percent, Value, Time
const Owner, Agent, User, Project, Architecture, Core, Compiler, System, Host, Editor, Code : Any
rel knows(Any, Any)        -- x's code or data depends on y
rel names(Any, Any)        -- x's text holds y's name
rel decides(Any, Any)      -- x chooses y
rel declares(Any, Any)     -- x states y about itself, in its own data
rel shows(Any, Any)        -- x puts y before the user (never silent)
rel alters(Any, Any)
rel builtin(Any)           -- fixed in the code, not a setting
rel setting(Any)           -- the user's to set
rel refuses(Any, Any)      -- x does not run y and shows its reason
rel touches(Any, Any)      -- making x changes y's files
rel rules_out(Any, Any)
rel goal(Any, Any)
fn files : Any -> {Any}
fn count : {Any} -> Nat

## Vision
sort Technique, Result
enum Direction = Breadth | Depth
enum WorldKind = Voxels | Meshes | Splats | DistanceFields | NeuralFields
enum WorldSize = WorldsBeyondMemory
enum RendererTrait = Lossy | NoMeshes | NoLighting | NotRealTime | OutOfCore
enum Platform = IntelCpu | AmdCpu | NvidiaGpu | AmdGpu | IntelIntegrated | Windows | Linux | X11 | Wayland
enum LongRange = AsLibrary | MachineModel | CompiledOnTheMachine | PrecompiledSubset | BestBuildMode | NodeOverDevices
rel in_scope(Any), supported(Platform), useful(Result), explores(Any, Direction)
fn performance, speed, quality : Any -> Any

V1  o  is     Project = "a research project, and a toolkit for building and testing ultra-high-performance renderers of voxel worlds"
V2  o  must   all d: Direction | explores(Project, d)        -- Breadth: the range of algorithms; Depth: how fast each renders
V3  o  must   all t: Technique | in_scope(t)                 -- any technique, in time; also those that will not be the fastest
V4  o  is     performance(x) = (speed(x), quality(x))        -- the quality reached at that speed
V5  o  must   goal(Project, "understanding how techniques behave") and not goal(Project, "picking a winner")
V6  o  must   all r: Result | useful(r)                      -- a slow technique, a negative result
V7  o  must   in_scope(Voxels) and in_scope(Meshes)          -- very large, mostly static worlds; fair amounts of mesh animation
V8  o  must   all t: RendererTrait | in_scope(t)             -- OutOfCore: needs the disk or the network
V8b o:12-13 must in_scope(WorldsBeyondMemory)                -- held whole by no renderer and no one machine; how its parts arrive: [G25]
V9  o  never  in_scope(Splats) or in_scope(DistanceFields) or in_scope(NeuralFields)   -- as the world
V10 o  must   all p: Platform | supported(p)
V11 o  never  some c | knows(c, IntelIntegrated)             -- it runs through the standard APIs
V12 o  never  "code hostile to other instruction sets or platforms" unless "a technical reason"
V13 o  never  some x: LongRange | rules_out(Architecture, x)
              -- AsLibrary: secondary. MachineModel: learns the user's machine as long as allowed, stoppable,
              -- schedulable, picks pipelines. CompiledOnTheMachine: the compiler ships with the product.
              -- BestBuildMode: user-started, takes as long as it needs. NodeOverDevices: one node's work split.

## Values
enum Cost = AtRun | BeforeRun
rel safeguard(Any), threshold(Any), optimised(Any), correct(Any), shared_by_additions(Any)
rel redundant(Any, Any), same_algorithm(Any, Any), essential_difference(Any, Any)
rel before(Any, Any)

A1  o  never  some t: Technique | not in_scope(t) and "it is expected to lose"            -- exploration
A2  o  must   decides(User, "what is wired to what")                                     -- creative freedom
A3  o  must   all x | safeguard(x) => "a powerful tool that states the cost and lets it run is preferred"
A4  o  must   "the next thousand techniques arrive without special cases"                -- generality; see [P3]
A4a o:12-04 must "components are generic as structures are: what several share is written once and drawn on, never copied from one into the next"
A5  o  must   goal(Project, "speed") and "speed is pursued by general means"             -- see [S2]
A6  o  must   decides(User, "the use of system resources")
A7  o  never  some x | threshold(x) and builtin(x)                                       -- defaults may be chosen [K5]
A8  o  never  "a different pipeline run in place of the one asked for"                    -- nothing silent
A9  o  must   all x | "x is left out or fails" => shows(System, x)
A10 o  never  "correctness guessed or judged in advance"                                 -- it is tested: see Correctness
A11 o:11-29 must all x | optimised(x) => correct(x) and before("everything is correct", "anything is optimised")
A12 o:11-29 must all x | optimised(x) => shared_by_additions(x)                          -- what future additions will share
A13 o  must   goal(Project, "live tools, immediate feedback, views that show how a renderer runs")
A14 o  never  "a limit built in for later"                                               -- the architecture is settled before it is built on
A15 o  is     redundant(x, y) <=> same_algorithm(x, y) and "written again to accommodate a combination of features"
A16 o  must   all x, y | same_algorithm(x, y) and ("they differ by device, API or mechanism" or essential_difference(x, y))
                => not redundant(x, y)                                                   -- essential: precision, layout, a trade-off

## Philosophy
sort Structure, Node, Edge, Program, Renderer, Pipeline
rel valid(Structure), generic(Any), special_case(Any), pairing_code(Any)
rel same_behaviour(Program, Structure) -- equal outputs for equal inputs of the whole system
rel uses(Any, Any)
fn compiled : Structure -> Program
fn cost : (Any, Any) -> Any
fn boundaries : Structure -> {Any}

P1  o:12-21 is all r: Renderer | "r is a structure of parts built by a Rust program, and nothing else"
              -- objects handed references to the objects they read or contain; the system sees the structure
P1a o  never  knows(System, "a fixed list of stages") or knows(System, "a set of blessed shapes")
P1d o:12-21 never knows(System, "a required step")           -- some pipelines blur the lines between steps
P1b o  is     all p: Pipeline | p = "any valid structure from the inputs to the outputs"
P1c o  must   all r: Renderer | "r fits the structure"
P2  o  must   all g: Structure | generic(g) unless decides(Owner, "this case is not generic")
P3  o  never  some x | special_case(x) or pairing_code(x)     -- generic rules always win; fusion included
P4  o  never  some n: Node | knows(n, "what lies outside it")
P5  o  may    all g: Structure | boundaries(compiled(g)) != boundaries(g) when same_behaviour(compiled(g), g)
              -- boundaries are abstract: they exist in the description; fusion is the use of this freedom
P6  o  must   cost("composition", AtRun) = 0                  -- cost(.., BeforeRun) is fine
P7  o  must   all f, g | not uses(g, f) => cost(f, g) = 0     -- a feature costs only the pipelines that use it
P8  o  must   "an algorithm can exploit the data structures it is fast with" and [P4]
              -- no conflict: a node asks of its neighbour only a specific interface, the point of typing
P9  o:11-29 must all g: Structure | "g keeps its logical purity under these rules until compilation"
P9a o:11-29 may  "compilation bends the rules" only when "correctness is guaranteed"

## Derived principles
# No rules: the page is the agent's reading of the owner's words, not the owner's text; a principle the owner
# confirms is written into Philosophy (and its rules here).

## Vocabulary
sort Component, EdgeType, Port, Function, Knob, State, Device, Api, Kernel, Gate, Frame, Batch
sort Input < Port, Output < Port, InputNode < Node, OutputNode < Node
fn component : Node -> Component
fn nodes : Structure -> {Node}
fn edges : Structure -> {Edge}
fn state : Node -> State
fn functions : Any -> {Function}          -- of a component, a node or an edge type
fn inputs : Any -> {Input}
fn outputs : Any -> {Output}
fn knobs : Any -> {Knob}
fn src : Edge -> Output
fn dst : Edge -> Input
fn node : Port -> Node
fn type : Any -> EdgeType                 -- of a port or of an edge
fn timing : Edge -> Timing
fn devices : Any -> {Device}              -- of a kernel, of a node
fn apis : Device -> {Api}
fn idealness : (Any, Any) -> Percent      -- of a result against a reference's result
rel has_control(Any)                      -- decides itself when it runs
rel requested(Frame)
enum Hardware = Rasteriser | RayQueries

O1  o  is     all c: Component | c = (state(c), functions(c), inputs(c), outputs(c), knobs(c))   -- a reusable unit
O1z o:12-23 must all c: Component | "c states the default value of each of its knobs; it may be any value, not necessarily off"
O1c o:12-24 must "a knob stated without a default has the global default, 0, and a warning says so"
O1y o:12-23 never some x | builtin(x) and "x could be tuned"   -- it is a knob or is derived, in components too; a component's own layout may keep fixed numbers, each named with why
O1w o:12-23 must all k: Knob | "k working in steps states the step's size in its own natural unit (1: whole numbers); the system takes a value to the nearest step in one place, before any code reads it, compiled or set live alike; nothing is refused for lying between steps; a value outside its range is accepted"
O1x o:12-23 must all k: Knob | "the nature of k is logarithmic" => "k is logarithmic"   -- its range walked evenly in ratio; its value the plain number
O2  o  is     all n: Node | "n is an instance, like an instance of a struct, of" component(n) and not has_control(n)
O3  o  is     all e: Edge | e = (src(e), dst(e), timing(e))   -- a binding of an output to an input, with a timing
O4  o  is     all t: EdgeType | t = "a contract of what an edge carries: an interface, not one piece of data"
O5  o  is     all g: Structure | g = (nodes(g), edges(g))     -- the whole description of a renderer
O6  o  is     InputNode = "named nodes marking the boundary" and OutputNode = "named nodes marking the boundary"   -- [G6]
O7  o  is     all t: Technique | "a way of rendering or of part of it; often several nodes" and not knows(System, t)
O8  o  is     all d: Device | d = "a slot of the run's device configuration (cpu, gpu, gpu1, ..)"  -- [D1]
O9  o  is     all a: Api | a = "the interface by which software speaks to a device's hardware"
              -- scalar code, WGSL through wgpu, AVX2, AVX-512
O10 o:11-29 never Rasteriser in Api                           -- a technique: a node type using the hardware through an API that reaches it
O10a p never  RayQueries in Api
O11 o  is     BackEnd = (Device, Api) and not "a structure of execution"
O12 o  is     all k: Kernel | k = "a region of separate executive control" and count(devices(k)) >= 1
              -- the word names only this; a node that walks rays through a data structure is a walk
O12a p is     all b: Batch | b = "consecutive calls on one engine holding words, driven from its device; its checks are made once at its end"  -- not a unit of the topology
O13 o  is     all g: Gate | g = "a simulated gap between domains, placed on an edge"
O13a o must   "a kernel places control; a gate simulates a gap for data; either exists without the other"
O15 o:12-21 never knows(System, Frame)                      -- no system-wide frame; before: "one output set of data"
O15b p is     "an older line's frame is one value of the group its outputs travel in; the previous frame that group's value before it"
O18 o:12-21 is "a program: Rust code building a structure of parts, values and units through the library's API, by hand or generated"
O19 o:12-21 is "a group: values marked as arriving together, synchronous with each other, asynchronous with everything else, compiled so"
O20 o:12-21 is "a topology: the machines and devices used, how they are connected, what crosses between them; described through the API"
O21 o:12-21 is "a unit: an item of the topology, a CPU or a group of CPUs, or a GPU's domain of control"
O21a p is     "the kernel of older lines is a unit"
O22 o:12-21 is "a split: a type's own way of dividing a value into pieces, joining them, and running work on pieces"
O16 o  is     idealness(x, y) = "the degree, as a percentage, to which x matches what a guaranteed-correct reference y gives"
O17 p  is     System = "everything outside the nodes that drives them: the compiler and what runs its output"
O23 p  is     "folding, since 2026-12-22: removing what lies outside the features switchable at run time [F4a]"
O24 o:12-24 is "a section: a piece of a program's structure running at its own pace; 'part' stays for the pieces of a type"
sort BackEnd

## The program
R1  o:12-21 must "a renderer is set up by a program: plain Rust calling the library through a formal API; the system sees the structure as the code describes it"
R2  o:12-21 is "the API is the description, not a graph format; the program is never limited by what a graph can say; graph files and graph text are retired"
R2a o:12-24 is "the Rust program is the primary way to describe a whole pipeline; a graph is no concept of the architecture or of the APIs"
R3  o:12-21 may "a program is written by hand or generated"
R4  o:12-21 never "a program needs a shape: a renderer function with fixed steps"
R4a p  never  "the library names a camera, an image or rays as a step"
R5  o:12-21 must "a hard-compiled program of the system on each machine's CPU sets programs up, runs them, compiles, swaps built code and logs failures"
R6  o:12-21 must "what calls the renderer is in charge; the system places work inside a unit it is given, never beyond it"   -- [D24]
R7  p  may    "an opaque part: Rust the system schedules but does not look into, neither fused nor checked part by part; it can stand on no other device"
R7a o:12-22 may "a program defines components of its own: the structure takes such a component value, which the host adds to the library it compiles with; it meets the same checks as a library component"
R7b o:12-24 may    "a program defines a node type of its own, as a struct in its Rust, and uses its nodes like any other"
R7f p  may    "a program's own node type comes without a reference; its nodes are shown as unchecked, never as correct"
R7c o:12-23 must "one program stands for one structure; the component a node runs and where it runs are named settings given to the program, not another program"
R7d p  is     "the same structure: the same nodes, by name and node type, joined by the same edges, an edge's marks (late, asynchronous, not fused) part of it; a node's component, unit, knob values, the fields of an input node and which declared inputs its component reads are no part of it"
R8  p  may    "a program rebuilds parts of its structure between values; a decision inside one value's making belongs to a part"
R9  o:12-22 never "a renderer's code holds an entry point"
R9a o:12-22 must "a renderer's code holds a struct of one fixed name, instantiated by a separate Rust project linking the renderer; so renderers are loaded and unloaded without recompiling"
R9b p  must   "the struct implements a trait of the library building the structure from its fields; the project linking it is a small host made for each renderer; unloading a renderer ends its process"
R10 o:12-22 must "the viewer (the GUI) does the work facing the user; one or more persistent background worker processes are responsible for the renderers linked into them and manage their state; a worker is the go-between for its renderer's inputs and outputs"
R10a o:12-22 may "renderers run in containers, and running statistics are collected per process"
R10b p is     "a worker is the hard-compiled program of the system [R5] for the renderers it links"
R10c p must   "the statistics of a process tell the renderer's own time apart from the transfers"
R11 o:12-22 must "a hot swap starts a new renderer process and gives it the old one's connections; a renderer's pieces are not swapped"
R11a o:12-22 never "internal state or GPU memory passes from the old renderer process to the new"   -- their layouts may differ
R11b o:12-22 must "of the connections by which inputs and outputs travel (the stream to the viewer's display widget, the incoming view data, file handles), those the contracts of both workers with the viewer state pass over; the old worker's others are deleted; those only the new one needs are created"
R12 o:12-22 must "a swap is warm, mostly hot: the new worker renders a few values of its outputs before it is swapped in, so no large hitch shows"
R12a p is     "the contract between the viewer and a worker is the program's declared boundary (its input and output nodes and their edge types); no second schema of it"

## The structure
enum Timing = InFrame | Iterated | Late | Async
rel accepts(Input, EdgeType), bound(Output, Input), wired_by(Edge, Any)
rel casts_rays(Any), fits(Component, Node), unwieldy(Node)
rel preset(Any), reaches(Any, Node), via_boundary(Any)
rel observed(Edge), gated(Edge), exists_in(Edge, Program), output_of(Any, Structure)
rel takes_async(Input), joined(Node, Node, Structure), waits_for(Any, Any), fails(Any)
rel first(Frame), resized(Edge, Frame)   -- the extent of e's own grid differs from prev(f)'s; never for a value with no grid extent
fn value : (Any, Frame) -> Value          -- what a port holds in a frame
fn at_end : (Output, Frame) -> Value
rel states_start(Input)   -- it names another input of its node, whose value it starts as
fn start : (Input) -> Input
fn edges_into : Input -> {Edge}
fn prev : Frame -> Frame
fn empty : EdgeType -> Value              -- no items; a grid of empty elements
fn producer : Edge -> {Node}
fn arrived : (Edge, Frame) -> [Value]     -- values the producer finished, not yet taken, oldest first
fn queue : Edge -> Nat                    -- how many finished values may wait
fn method : Any -> Any
fn sinks : OutputNode -> {Any}

# Wiring
G1  o  may    all o: Output, i: Input | accepts(i, type(o)) => bound(o, i)
G2  o  must   all e: Edge | wired_by(e, User)                 -- the user adds nodes and wires them freely
G2a o  never  some g: Structure | alters(System, g)            -- nothing dropped, rewritten or filled in behind their back
G2b o:12-25 never some i: Input | count(edges_into(i)) > 1      -- an input takes one edge
G2c o:12-25 may "a node type declares a list input: its members are inputs of one stated type, each taking one edge; the node handles their timing and conflicts itself"
G3  o  must   all x | casts_rays(x) => decides(x, method(x))
              -- primary, discovery, shadow, bounce, mesh shadows, later others: each its own method and
              -- data structure, independently or shared
G4  o  must   all c, d | "c and d are alternative mechanisms for one job" => some n: Node | fits(c, n) and fits(d, n)
G4a o:11-29 must "several ways of implementing a technique are all built: as knobs where the difference lies at the level of the technique, generic down to the level of the node"
G4b o:11-29 must all n: Node | unwieldy(n) => "n is split into nodes"
G5  o:12-21 must "starting points are Rust programs: the shipped renderers are programs"
G5a o  never  some x | preset(x) and knows(Code, x)           -- no presets, bases or kinds of pipeline

# The boundary
G6  o:11-30 must all g: Structure, x | reaches(x, g) or output_of(x, g) => via_boundary(x)
              -- the structure meets the rest of the program only at named input and output nodes
G6a o:11-30 must all n: InputNode | decides(Editor, "what feeds n") and all n: OutputNode | decides(Editor, sinks(n))
              -- by the user's connections; render coordinates come in from the editor
G6b o:11-30 may  all n: OutputNode | sinks(n) in "one display or several, a file, nothing (headless), something else"
G6c o:11-30 default all n: OutputNode | sinks(n) = "the first display"
G6d o:11-30 never some n: Node | knows(n, "where its inputs come from or what its outputs are used for")
G7  o:11-30 must "analysis happens inside the structure, ahead of the output node"
G7f o:12-09 must "the renderer only renders: the program using it talks to it through the input nodes and receives its results through the output nodes; an edge that carries both ways [G27] carries back through its input node; the renderer does no post-processing and generates nothing"
G8  o:11-30 must   all x | x in "camera, time, the world with its changes" => via_boundary(x)
G8a o:11-30 never  some x, n: Node | reaches(x, n) and not via_boundary(x)
G8b o:11-30 never some g: Structure | "g generates its own world" -- the world and the camera data are inputs to the renderer
G8f o:12-07 never some g: Structure | alters(g, "the world") or alters(g, "the view") -- it converts them into another form
G7z o:12-24 may "a node gives a second view beside the one handed in, of another size with the same camera; the one handed in stays as it is"
G9  o:11-30 must all n: InputNode | "n is typed, and its value is set by the caller of the renderer"
G9v o:12-07 is  all n: InputNode | "n is code outside the structure handing data in"
              -- the program's way of talking to the renderer, in the structure's own representation
G9i o:12-02 must all n: InputNode | "n tells what it holds (its type and the parts of it its readers read); a value is set with what it is made of, and one of another type or other parts is refused, naming n, what it holds and what was given"
G9a o:11-30 may  "compilation reduces the distinction of input nodes to a much lower-level interface"
G9x o:12-08 never some n: InputNode + OutputNode | "n is a part of the structure" -- its look of a node keeps the structure's nodes knowing nothing of the outside; it is the interface between outside and inside
G9y p  may   all n: InputNode | "n holds knobs that are no part of the value it hands in, read only by the code outside the structure"
G9b p  must   all n: InputNode | "n carries a plain value (a pose, a size, a time, a set of world changes); the nodes behind it make of it what they like"
G9h o:12-01 must "the camera data describes everything the renderer needs to know about what it is to render, given the world; the lens shift and every other property of the camera itself are part of it and arrive at its input node, never as a knob of a node inside the structure"
G9u o:12-07 never "a world contains or offers views"
G9w o:12-07 must "what restricts or prepares a view (only level or only orthographic views for a component accepting no other; lights placed for the viewer's convenience from what is in view) is a knob of the view input, work of the editor's side, never a node of the renderer"
G9z o:12-08 must "the view input describes which view inside the world is rendered; the day (hour, latitude, day of the year) describes the world to be rendered and is a knob of the world input; a world's sky and lights following it are the editor setting the structure's inputs by itself, no part of the structure"
G9c o:11-30 must "the size of a render is a knob of the view, arriving with the view's data at its input node, agnostic to where the picture is used; nothing states a display's size, and fitting the picture to a window or screen is done by whoever shows it"
G9g o:11-30 may  "changing the size requires a rebuild"
G9d o:11-30 never knows(Core, "a screen as a domain")          -- only a grid sized by that input
G9e p  never  knows(Core, "an image") or knows(Core, "a colour") or knows(Core, "a screen")
G9f o:11-30 must all n: OutputNode | "n carries any stored type; the program outside decides how to show or save it, a colour on a display by its own mapping (owner, 2026-12-08)"
G9j o:12-07 must all n: OutputNode | "n is handed to its reader as words by default; a reader sharing the device n lives on may ask for it where it lives (the device's buffer, laid out in its type's stored form), and then it is not read back"
G9k o:12-07 must all n: OutputNode | "n, asked for by nobody, is not read"
G19 o:12-22 must "the view requests the format each output is given in; GPU memory shared between processes is one format it can request"
G19a o:12-22 must "the transfers of inputs and outputs are asynchronous: nobody expects a value to arrive at a given time"
G10 p  is     output_of(x, g) <=> x in "the image; state that affects later images; what the user asks to observe"
G10a p must   all e: Edge | observed(e) or gated(e) => exists_in(e, compiled(g))
G10b p may    all e: Edge | not (observed(e) or gated(e)) => not exists_in(e, compiled(g))
G10c p never  output_of("a timing", g)                        -- timings are measurements

# Post-processing
G7a o:12-09 never "post-processing is part of the renderer's structure"
G7b o:12-09 is  "every post effect (tone curves, depth of field, anti-aliasing, history clamps, sharpening and the like) is a library component, checked against its reference as every component is"
G7c o:12-09 must "the program runs the post effects after the structure, in the order the user chose, on what the structure gives out at its output nodes (colour, hits, distances)"
G7q o:12-09 is "post-processing refines the constructed image and is no part of generating it (anti-aliasing, tone mapping, motion blur and the like)"
G7r o:12-09 must "compositing constructs the frame, so it is rendering, inside the structure"
G7s o:12-09 is "a post effect needs either the present frame's outputs alone or also information over time; temporal refinement is post-processing, its history held as [G7l] states"
G7t o:12-09 must "the same aim reached by taking more samples while the image is made (multisampling: several rays per pixel, rays through a lens, rays spread over the frame's time) is generating, so a component of the structure; reached by working on the finished image, it is a post effect"
G7u o:12-09 must "one post-processing step is always there: bringing the renderer's output to the view's size by resampling; a structure may give an image of another resolution or sample count, and that step brings it to the view's; the resolve of a multisampled image is this step; fitting the result to a display is not part of it"
G7v p is "the resampling step is a post effect like any (a checked library component, exchangeable), the one that cannot be absent"
G7w o:12-09 may "what is compiled merges across the divisions the description states (structure, post effect, mapping to a display), whichever is faster, as long as it is functionally identical" -- they are of the description, as the lines between nodes are [P5]
G7x p must "that the merged form is functionally identical is shown as fusing is: the merged form against the divided one; the checking of a structure stays at its outputs in the divided form"
G7i o:12-09 must "a post effect is a component under the same rules as any other (typed inputs, devices, knobs, a reference), only run by the program instead of the structure"
G7j o:12-09 must "the chain of post effects (which ones, in what order, their knobs) is a setting of the program (the editor), outside the renderer"
G7k o:12-09 never "a part of the renderer holds the chain of post effects"   -- the program may keep it with its own local state
G7l o:12-09 must "a temporal post effect's history is held by the program, one per post effect, and restarted when the view or the world jumps"
G7d o:12-09 must "an output node is named for what it gives (colour, distance, the hit), never for a post effect that reads it; no structure is made for a post-processing technique, one structure serves every chain of post effects"
G7e o:12-09 may "a structure holds output nodes nobody reads; such an output, and whatever only it needs, is inactive: not compiled in, costing nothing; turning a post effect on or off changes nothing the renderer holds, it is settled at compile as a requested feature is" -- replaces the proposal refusing every post effect whose input no output node gives
G7p o:12-09 must "the check of a structure's validity made before compilation covers the whole structure, the outputs nobody reads and what only they need included; an inactive output that passes it is taken as valid, and nothing is compiled for it"
G7m o:12-09 must "where a post effect needs an output the structure lacks, the editor finds the edge by its type, as inputs are matched to worlds [G8e]: one candidate, it offers to add the output (a general output named for what it gives, kept from then on); several, it names them and the user picks; none, the post effect is refused, naming what is missing"
G7n o:12-09 never "a structure is edited silently"

# The world's input
G7g o:12-09 must "the world's input only provides information: it states what exists and selects nothing for a view; choosing what matters for a view (which lights reach a pixel, how much detail) is rendering, done by components in the structure"
G22 o:12-26 must "saving a world is an operation in the contract of the world's storage: it gives out what the storage holds in a raw form, to memory or straight to a file in a format others can read; what is saved is what that storage holds"
G22a p  must   "what is saved leaves by an output node and the program writes the file, so the renderer still changes no world; materials and lights are saved by the world's other parts"
G8z o:12-24 may    "only what supplies an authoritative world gives a measure of completeness, and only where that world may be compared with another"
G8e p  must   "which world feeds an input is chosen by the program around the structure (the editor, a command, a test), never by the structure; there is no default world: where several worlds could feed an input and none is chosen, the input is refused, naming it and those worlds; where one could, it does"
G8c o:11-30 must "the world keeps the data of what it ideally looks like (material colours, sky, lights), itself or in an entity it owns; a shading node's contract is to render that accurately"
G8d o:11-30 accept "a world lacking some kind of data cannot support the nodes that need it: nothing provides their inputs"
G8g o:12-07 must "the world is one edge, its value in three parts: geometry, materials, lighting; a structure has one world input, the world's changes arriving with it"
G8h o:12-07 must "a node states which parts of the world it reads [T14d]; a part no node reads costs nothing; the world states what it uses of each part [F6l]"
G8i o:12-08 is  "lighting is one thing: the world's lighting part is what it stores and gives of its light, and the feature lighting requested with the view is what makes a node read it"
G8j o:12-08 never some g: Structure | "g is lit" and "the world fed to g states no lighting part"
G8k o:12-08 never "an edge type for lights"   -- lights (what shines) reach a node only as the world edge's lighting part
G8u o:12-24 may "what arrives at a point of a surface is a result a node computes, as hits and colours are, and travels on an edge; lights do not [G8q]"
G8v o:12-24 must "a shading takes from other nodes the share of a light seen from a point (from 0 to 1) and the light arriving from other surfaces, so any shadow technique goes with any bounce technique: N + M, not N x M"
G20 o:12-24 must "coloured shadows are a feature: a light's share is one number, and one per colour where the feature is requested; what is not requested costs nothing [F4]"
G20a p must   "a share technique not supporting coloured shadows is refused where they are requested, as with any feature; the feature concerns the share, not the shading's colour"
G20b o:12-24 must "ambient occlusion is a share of its own, how open the sky is at a point, from 0 to 1, with its own node type and reference; it is no part of the light arriving from other surfaces"
G8q o:12-23 must "the world is the only distributor of lights; a node may stand as a filter taking the lights and giving a new, pruned version of them, or the list of the ids of the lights taken into account"
G8l o:12-08 is  "the lighting part holds a list of lights; a sun is a direction light; sunlight is no concept within the structure"
G24 o:12-26 is  "a light states its colour and its intensity and is of one of four kinds: direction (parallel, uniform; a softness, its angular size), point (a diameter), ambient (uniform, without direction), area (shining from a surface)"
G24a o:12-26 may "a light carries a texture where its kind allows one, as if on a sphere around it: the light leaving in a direction is changed by the texture's transparency there"
G24b p is  "a light's texture is a feature [F1c]"
G8m o:12-13 is  "a light's size (a softness, a diameter, an area) is one feature (extent), stated by the view beside lighting, read only by the lights input of a shading casting rays across a light; without it every light that has a size is seen at its centre by one reduction; a view asking it is refused for a structure holding a reader that sees lights only at their centre" -- [G8l]
G8n o:12-23 is  "bounced light and ambient occlusion are features of the one shading by the world's lights, as a light's size is, with no shading type of their own; where both are asked only the bounces are rendered"
G8r o:12-23 must "the picture, the reference too, always follows the threshold of faint lights, with no toggle for it; the view requests the threshold, a tunable number on a logarithmic knob"
G8s p is  "the threshold's unit is stops below the view's white"
G8t p is  "a light counts at a point where its strength there reaches the threshold; leaving out lights that nowhere reach it changes nothing in the picture"
G8o o:12-23 is  "the medium type is one meaning, what a medium between the eye and a surface does to the light; the light it scatters in (the sky's, the lights') are features that may be left out"
G8p p  is  "the sky's light is scattered evenly and unshadowed (closed form), a light's by the share of it seen from each part of the ray (a march), taken from another node as a shading takes it [G8v]"
G21 p  is  "the world's media are a list by material: the first fills the space no cell fills, the one at number m the cells of material m; past the end there is none"
G21a o:12-25 is "two touching cells letting light through, of one material, have no border: one continuous body whose inner faces dim, colour and count as nothing"
G21b o:12-25 is "two touching cells letting light through, of different materials, have a border and no surface: no face dims or colours the light there, but what changes from one medium to the next acts, so refraction there stays possible"
G21c o:12-25 is "towards empty space a cell letting light through has its surface"
G21d p must "whether a cell lets light through is said by its material's number; the border is decided in one place, for the eye's rays and those towards a light alike, which tells whoever asks where along the ray the medium changes [G21a] [G21b]"
G21e p must "media are met along a ray by distance, each over the stretch inside it; a body of touching cells of one material is one stretch [G21a]"
G21f p is  "two node types realise media: one gives, over any stretch of a ray, the share of the light one medium keeps and the light it adds; the other walks the camera's ray and gives the colour seen through them [G8o]"
G21g p is  "media between surfaces are a feature: with it a surface's light is dimmed by the media before that surface alone, the shading asking the same node over the stretches behind the first surface; without it the media of the whole ray are applied to the finished colour"

# Loading a world in parts
G25 o:12-26 must "every world can be loaded in parts while the renderer runs: this holds for every world edge, always, and is no mode and no kind of world"
G26 o:12-26 must "what is asked for is that a region, any region and not necessarily a chunk, be part of the world: the wish goes back along the world edge until something can provide the region, by generating or retrieving it, and the region goes forward into the storage that lacks it; where nothing can provide it, the answer that comes back is that the region failed"
G27 o:12-26 must "whatever takes a world edge directly as its input, the storages foremost, coordinates through that edge; it carries both ways, also where it is serialized: one pipe"
G27a p must   "what travels is a state, never a single message: back, the regions wanted, each with its detail and its priority; between the storages, what each holds; the newest state counts"
G27b p must   "a region stays while it is wanted; any other may go when space is needed"
G27c p default "everything is wanted"                        -- where nobody states a wish; this costs nothing
G27d p may    "a storage provides a region to another storage on the same edge, only at the detail asked for"
G27e p is     "the source and the providers behind it (memory, disk, a generator, a server) are a chain, each passing on what it cannot give; they decide only how a region asked for is got"
G27f p must   "a region that cannot be given is marked cannot ever or not now, the second asked for again; empty space is a region given, no failure; the mark reaches whoever stated the wish, never a technique [G8w]"
G30 o:12-26 must "whatever takes a world edge directly either implements some way of communicating over it or states that it is a passive reader; there is no default"
G30a p must   "one stating neither is refused before code is made, by name"
G30b p is     "a passive reader decides nothing and provides nothing: it takes what arrives"
G31 o:12-26 may "each side of the world edge has a strategy of its own for how it talks: a loading algorithm can be smart, using inside knowledge of the world's storage"
G31a p may    "a side states what it knows as optional hints in terms common to all: the unit it takes in cheapest, the room left, what a region costs to give, take or drop"
              -- a side stating none loses nothing but speed
G31b p never  "a hint says which component a side is"         -- nothing is written per pair [P3]; a strategy using the hints does better
G33 o:12-26 must "the storage mechanism decides when to load and what, by its strategy; a user may override that strategy with one of their own, and the system ensures that they can"
G32 o:12-26 may "whatever takes a world edge directly implements any number of such strategies; which one it uses is a knob of that node"
G32a p must   "the knob's values are the strategies the node states, with parameters as an edge type's ways have them [T23a]; where it takes one of the program's own, that is given there as any choice of a component is, without rewriting the storage; written in the common terms [G31a], one strategy serves every storage that takes strategies"
G28 o:12-26 must "a heuristic informs the strategy [G33], computed from the view approximately and without rendering: what is visible and what affects the image"
              -- so that whoever writes a strategy need not find out what matters
G28a p must   "the heuristic is given by a replaceable node over the view and the world, or by the program; a storage knows no view: its strategy reads the heuristic and what the other side states, and asks for regions"
G28b p must   "that node counts an absent part as see-through, and takes in what lies towards the lights where shadows are requested and a radius around what is visible where bounces are"
G29 p  never  "something waits for a region"                  -- it arrives in a later run, as an ordinary change of the world
G29a p must   "what is made from a storage and not from the world edge follows that storage"
G8w o:12-24 must   "every technique is agnostic to whether it reads part of a world or all of it, and is never told that something is missing"
G8x o:12-24 must   "what stands in the place of an absent part of a world is decided by what supplies the world, written in the program's Rust"
G8y o:12-23 may    "worlds larger than memory are queried and serialised by nodes and by the program's code"
G23 o:12-26 must "the renderer knows of no server; the parts of a world arrive as changes of the world input, wherever they come from"

# Colour
G9m o:12-07 must "colour leaves the renderer in one form, stated by the colour type: linear signed fixed point, 1.0 being the full white of SDR"
              -- a precedent: scRGB's 16-bit form; so G9e still holds; stated as the form its values are written in [T11a] [T11b]
G9l o:12-08 is "values of the form below zero are colours outside the primaries, kept for the mapping to a display of wider gamut"
G9n o:12-07 must "the view carries the form's knobs: the white point (a default and the user's offset from it), the headroom above white in whole bits (none: SDR), the precision in bits after the point"   -- the headroom and the precision need recompilation [F6p]
G9t o:12-08 default "the white point is 203 cd/m2, BT.2408's reference white"
G9o o:12-07 must "the precision requested is met or exceeded, never missed"
G9p o:12-07 may  "a component uses smaller numbers wherever they still meet the precision, chosen at compile time"   -- no cost while running
G7y o:12-10 default "the precision is 8 bits after the point, a floor a carrier may exceed; the final rounding to a display's codes is the mapping to the display's, not the form's"   -- working data holds more [G9o]
G9q o:12-08 must "light becomes the form inside the structure, as part of the shading and lighting; the form is the working data wherever it is pertinent, and the common form of the colour the structure gives out"
G9r o:12-08 must "there is one structure in a renderer, agnostic to what its outputs go to; the mapping to a display is done by the program (the editor) after the structure: it applies the display's curve, clips to the headroom the display states and rounds to its codes, SDR or HDR"
G7o o:12-09 must "the mapping to a display only converts to the display's codes (its curve, the clip to its headroom, the rounding) and does no tone mapping; a tone curve is a post effect [G7b], working in the common form of the colour [G9q]; the resampling to the view's size [G7u] stands before it"
G9s o:12-08 must "a component's declared rounding loss (the largest difference it was seen at, in steps of floating point, per device) is held against the precision requested by measuring the scored output's difference in the form's own steps (2^-precision) at the top of the headroom range: at most half a step"   -- G9o is a check

# Timing
G11 o  may    "edges run in both directions and form cycles"
G11a o must   all e: Edge | timing(e) in Timing               -- each edge says when its value arrives
G11b o:12-21 must "everything asynchronous as far as possible: nothing aware of timing but what uses it; the timing-critical assumes nothing of the timing outside itself"
G11c o:12-21 never "a part given the role of providing a clock"
G11d o:12-21 must "data that should arrive associated, and can be guaranteed to, is marked as one group and compiled so"
G11e p  is    "a group is a type whose members travel together; members made by different sections are assembled by one joining section, the only place that waits"
G11x o:12-23 may "a type states that its values are changes: a section running less often than they arrive receives every one, in order, not only the last"
G11y o:12-23 must "long work can be interrupted to handle a call, so that each section defines how it deals with work longer than the period of its updates"
G11z p  is     "the interruption is cooperative: the section asks at points of its own choosing whether a newer value waits, and goes on, starts anew or takes it in; a section saying nothing finishes first and pays nothing"
G11f o:12-21 must "readers wait as little as possible; several sections may share a process, where one has execution at a time"
G11g p  must  "the runtime schedules: a section runs when the inputs it needs are there, on its unit's cores; async serves the waiting kinds of work"
G11h p  must  "a chain whose sections provably run in lockstep is collapsed into one synchronous block, fused by the rules of fusion"   -- agreed by the owner 2026-12-21
G11l o:12-23 may  "sections are merged wherever one compiled output can hold them and stays correct; a merge that can lose something is a compile-time option"
G11i p  may   "a deterministic schedule as a run option; checks compare values matched by what they were made from, shown empirically"
G12 p  is     "an edge with no mark carries the value its writer makes in the same run of the section; an asynchronous edge is marked"   -- the choice left to the agent by the owner, 2026-12-24
G13 o  is     timing(e) = Iterated => [N9]
G14 o:11-30 is all e: Edge, f: Frame | timing(e) = Late =>
                value(dst(e), f) = (if not (first(f) or resized(e, f)) then at_end(src(e), prev(f))
                                      else if states_start(dst(e)) then value(start(dst(e)), f) else empty(type(e)))
              -- a history's input states that it starts as the present colour [G17h]
G14d o:12-07 must "the frame's number (which frame this one is, counted from the first) belongs to the view and is fed with it from outside"
              and no n: Node | "n keeps a count of frames of its own for the frame's number"
G14a o:11-30 is "last frame's value of an open function is the function over its node's state as it stood at the end of the frame before"   -- a copy paid only where the state is written before the caller runs
G14b o:11-30 must "the empty value of an open type is stated by the edge type, as code per API"
G14c o:11-30 must all e: Edge | "type(src(e)) states no empty value, or has neither it nor a stored form" and timing(e) in "Late, Async" => refuses(Compiler, e)   -- TypeMismatch [L4]
G15 o  is     timing(e) = Async <=> "the arrival cannot be known at compile time relative to frames"
              -- loading from disk or the network, a slow rebuild
G15a o must   all e: Edge | timing(e) = Async => takes_async(dst(e))      -- only certain nodes; storage nodes among them
G15b o must   all e: Edge | timing(e) = Async => "the node sees nothing different in the input; it is invoked at a time not known in advance"
G15c o accept "the nondeterminism of asynchronous edges"                  -- fundamental to networking and disk access
G16 p  must   all i: Input | takes_async(i) <=> declares(i, "asynchronous")
G16a p must   all e: Edge | timing(e) = Async and not takes_async(dst(e)) => refuses(Compiler, e)   -- TypeMismatch [L4]
G17 o:11-30 is all e: Edge, n: Node | n in producer(e) <=> joined(n, node(src(e)), g)
              -- joined: by edges whose timing is not Async
G17a o:11-30 must all e: Edge | timing(e) = Async => "producer(e) runs under control of its own, as a program on a thread of its own"
G17b o:11-30 never some e: Edge, f: Frame | waits_for(f, producer(e))
G17c o:11-30 must all e: Edge, f: Frame | timing(e) = Async =>
                value(dst(e), f) = (if count(arrived(e, f)) = 0 then empty(type(e)) else "the oldest of arrived(e, f)")
              -- each finished value reaches the input in exactly one frame, oldest first
G17d o:11-30 must all e: Edge | fails(producer(e)) => fails(compiled(g))   -- with the producer's failure
G18 o:11-30 must all e: Edge | "the producer starts its next value only once the frame took the last"
G18a o:11-30 default all e: Edge | queue(e) = 0               -- one value ahead, nothing queues
G18b o:11-30 must all e: Edge | setting(queue(e))             -- a knob of the edge: memory is the user's to control
G17e o:12-24 must "a feature switch changing which nodes a section other than the main one holds makes another section: it starts fresh, and finished values still waiting to be read are lost"
G17f o:12-24 must "the main section, the one the program itself runs, keeps its state when a switch changes its nodes, except state that must be reset as related to what the switch changed"
G17g o:12-24 must "state is reset where anything it was made from, however far back, in its own section or in another it reads, late edges included, is now made otherwise (a history of a colour whose lighting was switched off); a loaded world stays"
G17h o:12-24 must "a history that starts over begins with the present frame's own colour"
G17i o:12-24 must "a node swapped for another component: its own state in memory and what was made from it start over; the loaded world and the state of nodes not made from it stay"   -- [G17g]
G17j o:12-24 must "what a node keeps on disk outlives the swap, under a label: the data it was made from, the component and settings that made it, its stored form"
G17k o:12-24 must "data on disk is read again only where it was made from the data asked for now; else it is left alone and made anew"
G17m o:12-26 must "data on disk is written by the storage's operation that saves a world [G22], its input held in the same run as the data it is labelled by; the section may wait for the read, the picture never [G17b]"
G17n o:12-26 may  "any component whose stored form is the same edge type reads what another left, a lossy maker's included; whoever chooses that is responsible for it"
G17l o:12-24 must setting(kept_limit("data of nodes on disk")) and "a command clears it"   -- as [C17b] for builds

G18c o:11-30 is "where the source of an asynchronous edge is joined to the structure's outputs the frame is the producer: each value reaches the input in the next frame, without the reset on a change of size"
G18d o:11-30 is "on a cycle of asynchronous edges only, a reading producer has taken a value when it starts its next run; its first run reads the empty value"
G18e o:11-30 is "where the frame is the source and a producer the reader, when queue(e) values wait untaken the frame's newest value replaces the oldest of them; the number replaced is shown"   -- [G17b] and [G18b] both stand

## Edge types
enum Domain = Once | Grid | Items | Open | ..
enum Family = Sources | Volumes | PrimitiveSets | Queries | ScreenFields | ..
sort TypeFunction, Layout
rel required_class(Any), breaks_generic_rules(Any), complete(Any)
rel stored(Any), run_in_reader(Any), compiled_into_caller(Any)
rel optional_fn(TypeFunction), present(TypeFunction, Any), has_default(TypeFunction)
rel crosses(Any, Edge), adapter(Any), chosen_at_run(Any), chosen_at_compile(Any)
rel one_meaning(EdgeType), used(Any, Structure), optimised_out(Any, Program)
rel written_once_per_type(Any), private(Any), cursor(Value), looks_inside(Any, Any)
fn domain : Any -> Domain                  -- of a type's function, of a node's function
fn layout : State -> Layout
fn element : EdgeType -> Layout            -- the type's element declaration
fn raw_layout : EdgeType -> TypeFunction   -- the optional function giving a raw layout
fn field : Any -> EdgeType                 -- the generic screen field of a value type
fn family : EdgeType -> Family
fn lacks : (Node, Any) -> Bool
fn function_of : (Api, Output) -> Function

T1  o  is     "a new edge type is defined" <=> some x | required_class(x) and breaks_generic_rules("x kept as the algorithm's own state")
              -- required_class: a class of data structures an algorithm requires to work at all
T1a o  must   "otherwise the data structure stays the node's state"
T2  o  never  complete(EdgeType) or complete("the types of nodes")          -- scaling adds them
T3  p  must   all t | "t is a new type of node or edge" => all x | touches(t, x) => x = t or uses(x, t)
T3a p  never  some t | "t is a new type of node or edge" and (touches(t, Core) or "an unrelated component touched")
T4  p  never  knows(Core, "a list of types") or knows(Compiler, "a list of types")
T4a p  must   all t: EdgeType, x | knows(Core, x) and "x is about t" => declares(t, x)
T5  p  must   "a new type the general rules cannot handle" => "the missing rule is added in general terms, speaking of declared properties and never of that type"

# What a type is
T6  o  is     all t: EdgeType | t = functions(t) and all f: TypeFunction | domain(f) in Domain
              -- Once: once per frame. Grid: a finite grid. Items: a finite set of items. Open: open arguments (a ray)
T6a o  may    all f: TypeFunction | domain(f) in (Grid or Items) => stored(f) or run_in_reader(f)
T6b o  must   all f: TypeFunction | domain(f) = Open => not stored(f) and compiled_into_caller(f)   -- only called
T6c o  never  "a separate kind of code edge"
T7  o  may  all n: Node | "n gives several outputs, of several types, from one state"
T7a o  must all n: Node, o: Output | o in outputs(n) and not used(o, g) => optimised_out(o, compiled(g))
T7b p  may    all a: Api, o: Output, u: Output | function_of(a, o) = function_of(a, u)   -- functions named per output
T8  p  must   all t: EdgeType | one_meaning(t)
T8a p  is     not one_meaning(t) <=> "a consumer would have to ask who produced a value"   -- then there are two types
T9  p  must   all t: EdgeType | "t is stated as what any future producer must provide, never what today's one producer does"
T10 o  must   all v, w | v != w => field(v) != field(w)       -- one generic type, the value type a parameter
T10a o must   all x | "x is written once per type" => "x is written once for all screen fields"
T11 p  must   all x | x in "delay by a frame, transfer between devices, gating, conversion" => written_once_per_type(x)
              -- or once for all types; works on every edge carrying the type
T11a p may    "a type states the form its values are written in: a function of one value per API, reading knobs needing recompilation that reach the writer [F6p], leaving a value already in the form unchanged"
T11c o:12-12 must "the type states once, beside itself, that it has a form and its knobs, naming no API; the function's code for each API stands in an extension of that API, part of the API to the rest of the code; shared code holds no API's language for it"
T11d o:12-12 must "a type stating a form that some API's extension lacks is refused, naming the type and the API"
T11b p must   "every value of a type stating a form that a node writes passes through it, on an output or to a reader fused with it, on every device; the system applies it knowing only that the type states one [T4a]; no component writing the type does it itself"
T11e o:12-23 must "an edge type supplies its own generators, declared with it beside its stored form and comparison: their code in the type's own directory, the type listing them, for each part a reader may read its reference generator first [Q11s]"

# What crosses an edge
T12 o  must   all n: Node | private(layout(state(n)))
T12a o must   all n: Node, e: Edge | crosses(layout(state(n)), e) =>
                (stored(e) and "the layout that crosses is" element(type(e))) or present(raw_layout(type(e)), src(e))
T12b o may    all i: Input | present(raw_layout(type(i)), i) => uses(node(i), raw_layout(type(i)))
T12z o:11-30 must "adapters [T13], optional functions chosen at compile time [T14], cursors [T15], observing any edge [G10a], the frame cap and requested speed [O15a] [Q19], and meshes are all proven while the foundation is built, before scaling"
T13 o  may    all n: Node, x | lacks(n, x) => some a | adapter(a) and "a gives n the feature x, even if slower"
              -- good pairings are fast, poor ones still work
T13a o must   all a | adapter(a) => chosen_at_compile(a) and not chosen_at_run(a)        -- never a fallback while running
T14 p  must   all f: TypeFunction | "f only makes a data structure faster" => optional_fn(f) and has_default(f)
              -- is this whole cube empty?; not a type of its own
T14a p must   all i: Input | chosen_at_compile("the consumer's code, from what i offers")
T14b o:12-01 may "an edge type states a capability function that not every provider gives; a consumer states that it requires it; a structure binding it to a provider without it, and without an adapter giving it, is refused with the reason"
T14c o:12-01 must "what a type tells that some providers must do extra work to give (a hit's real surface orientation) is paid for only where a consumer uses it: the work and what carries it are removed at compilation from every pipeline that does not [P7]"
T14d o:12-01 may "a type states parts that providers give on demand; an edge's value holds the parts its readers state they read, traced back through the nodes that carry them; nothing else holds or computes them"
T14e o:12-01 must "a port read with a part by one reader and without it by another gives one value, with the part; the reader that does not read it ignores it; nothing is computed twice and no node is made twice for it"
T14f o:12-07 may "a part names the parts of the same value it is computed from (a hit's place on the face, from its orientation); asking it asks them too, on every edge that holds it"
T14i p  may    "a type gives, once, the parts that follow from what each of its values holds; such a part is computed only where a reader reads it, and a node whose values differ states them itself"
T14g p  may    "a type holds its parts as members, each a value of its own with its own stored form; a node reading a part is given that member alone; a member no node reads is neither fed, stored nor bound"
T14h p  may    "a part has parts by the same rule: a member is a type with parts given on demand or with members of its own, read as PORT.PART.PART, to any depth"
T14j o:12-24 is "the identity of what crosses an edge is a line of descent: the most recent place, going backwards, where the data was split into copies, what that was split from in turn, back to where it entered"
T14k o:12-24 is "what is too coarse for another edge type to own it (a world, a view) has no identity; a type of named members [T14g] has none, its members have, to any depth [T14h]"
T14l o:12-24 is "two walks over one storage give the same data; two storages of one world are two copies of it, which nothing guarantees the same"
T14m p  must   "which inputs the data of an output comes from is stated once per node type, never by a component; an output of a type with one input needs no statement"
T14n p  is     "an output passes identity on where a function writing it reads one of the inputs its data is of [T14m] and does not itself write state; else its node begins a new one, the same for all its outputs that do"
T15 p  may    all v: Value | cursor(v) => not looks_inside("the caller", v)
              -- handed back, kept and passed in again: walks through hierarchies do not restart at the top

T15a o:12-23 is "the placements of repeated meshes are an edge type of their own, an instance buffer"
T15b p may   "an instance buffer places copies of one mesh, several meshes being several pairs of mesh and buffer; it is an optional input of the techniques that support it and needs no feature; without it a mesh stands once, in place; the two-level form (one search tree per mesh, placed per copy) is the same input, the list of copies"

# A first taxonomy (incomplete by nature; not yet checked against today's techniques)
T16 p  is     family(t) = Sources       <=> "t enters the system from outside"          -- camera, the world and its changes, chunk supply, instance buffer
T16a p is     family(t) = Volumes       <=> "t answers questions about space"           -- voxel volume, heightfield
T16b p is     family(t) = PrimitiveSets <=> "things to enumerate, then draw or trace"   -- quads, boxes, points, triangles
T16c p is     family(t) = Queries       <=> "asked along a ray, answers with a hit"     -- ray query
T16d p is     family(t) = ScreenFields  <=> "values laid over the screen"               -- ray start, depth, hit, mask, tile set, colour

# Splitting
T20 o:12-21 may "every type implements its own splitting, to give specialised units of work, and ways of executing on split types"
T20a o:12-23 must "an edge type controls the splitting algorithms for its data"
T20b o:12-24 may "an edge type has several splitting algorithms"
T21 o:12-21 may "a group of CPUs in the place of one (a work group): the same code on each member, its input of the group type, split going in and joined coming out"
T21b o:12-22 is "whatever defines a type defines its split; the split type is a type of its own, and splitting gives a bundle of its values"
T21c o:12-22 is "a bundle is joined by the opposite of the function that split it, carried with the bundle; the user may override it"
T21d o:12-23 may "a grid node with no input in pieces on a work group: its own grid's size gives the pieces, by its output type's split; a type stating none is refused by name"
T21e o:12-23 must "a grid written by a scatter on a work group is written whole by each member and joined by the scatter's own combine, where it does not depend on the order of what lands"
T21f o:12-23 never "a scatter whose combine depends on the order of what lands on a work group"   -- refused, naming the combine
T21g p  is     "rounds, the members of a work group and the devices of a split node share one join per combine, through the stored form; a grid whose extent is read in pieces is refused by name"
T21a p is     "splitting and joining are generic parts over any type stating its split; the automatic split stays a compile option"
T22 p  must   "a split type states how far a piece reads into its neighbours, which piece answers a query crossing pieces, and what happens when the answer lies in another"

## Nodes

# Serialization
T23 o:12-26 must "an edge type provides its own ways of turning its data into a raw stream and back, the handling of missing pieces included, since it alone knows the data"
T23a o:12-26 may "an edge type has any number of ways, chosen by a knob whose values are the set of them; a way has parameters, knobs too"
T23b o:12-26 may "a generic node takes any edge whose type provides a way, calls it, and shows that way's knobs as its own"
T23c p  is     "such a node relies on the type's interface alone, as a split does, and still knows nothing outside itself [N3]"
T23d p  must   "the program names the type to read back, a stream being bytes; the stream begins with its type, its way and the way's parameters; one beginning with others than those asked for is a failure"
T23e p  is     "the one stored form by which values cross devices is the way every stored type has without stating more, and the one a gate uses [I1d]"
enum Access = OwnIndex | AnyIndex | ByCall | ..
enum Write = OwnState | OneAtOwnIndex | Scatter | Emit | ..
enum Combine = Unique | Nearest | Stated | ..
enum Need = Always | Optional | OneOfGroup
rel loops(Function), bounded(Function), ends(Any), pure(Function)
rel connected(Input), reads(Function, Input, Access), writes(Function, Write)
rel entirely_own(Component)              -- declared in its own data and code
rel emits_work(Node), on_device_rounds(Any)
fn need : Input -> Need
fn group : Input -> {Input}
fn backends : Function -> {BackEnd}
fn combine : Function -> Combine
fn band : Function -> Nat                -- how many consecutive calls run as one band; 1: each alone
rel state_from_declared_reads(Function)  -- the state it writes is set from its declared reads alone
fn grid_size : (Function, Frame) -> Nat   -- the grid a scatter writes into, from a value it reads or its own knobs
fn cycle : Edge -> {Function}            -- functions on a path from the input's readers to the value's writer
fn round_value : (Input, Nat) -> Value
fn written : (Edge, Nat) -> Value
fn joined_value : (Output, Nat) -> Value -- every round's value joined

N1  o  must   all n: Node | n = (state(n), functions(n)) and not has_control(n)   -- no loop of its own; never decides when it runs
N2  o  may    all f: Function | loops(f)
N2a o  must   all f: Function | bounded(f) and ends(f)        -- every loop bounded, every call finite: control returns
N3  p  never  some n: Node, i: Input | i in inputs(n) and knows(n, "which component is on the other end of i")
              -- it knows its inputs only as things to read or call through their types
N3a o:12-26 must "a node expects good data and is faithful to what it is given: apart from the region it states [L5a], it neither doubts nor repairs its inputs"
N4  p  must   all i: Input | declares(i, need(i))             -- Always, Optional, or one of a group of alternatives
N4a p  must   all i: Input | need(i) = OneOfGroup => some u: Input | u in group(i) and connected(u)
N4b p  may    all n: Node, i: Input | i in inputs(n) => knows(n, connected(i))
N5  p  must   all c: Component | entirely_own(c)
N5a p  must   all c: Component | "c uses existing types" => all x | touches(c, x) => x in files(c)
N5b p  never  some c: Component, x | names(x, c) and not x in files(c)

# What a function states
N6  o  must   all f: Function | declares(f, domain(f)) and declares(f, "how it reads each input: Access")
                and declares(f, "what it writes: Write") and declares(f, pure(f)) and declares(f, backends(f))
                and (writes(f, Scatter) => declares(f, combine(f))) and declares(f, band(f))
              -- Access: at its own index, at any index, by calling. Write: its own state, one value at its
              -- own index, a scatter with a combine (unique, nearest wins, as its element's type states), items emitted
N6w p  must   "each output of a component is written by exactly one of its functions"
N6f o:12-23 may "a function states that its calls run in bands: consecutive calls in the domain's order (items in order, a grid row by row) sharing room its code declares and waiting for each other, as the threads of one group on a GPU"
N6g p  must   all f: Function | band(f) > 1 => (domain(f) = Items or domain(f) = Grid)
                and (no i: Input | reads(f, i, OwnIndex))
              -- a band of no call is a mismatch of facts; each refusal names the function
N6h p  must   all f: Function | band(f) > 1 => "at most the largest band each API it has code for runs (scalar any, WGSL 256); a wider one is refused, naming both"
N6d o:12-25 may  "any function of a node writes the node's state, several of them too; their safety from each other is the node's own plan, and failing at it is the node being incorrect, no matter of its contract"
N6b o  must   all f: Function | writes(f, State) and not declares(f, reads(State)) => state_from_declared_reads(f)
              -- a function states what it reads, its own state included; the checker runs it twice on equal
              -- reads from different starting states and shows a differing one
N6i o:12-24 must "with the feature of not doing unchanged work again [F8], a pure function folding changes into its state is not run when every change it reads is empty and its other reads are as at its last run; one that has to run regardless states itself not pure, or reads something that moves"
N6a o  may    "the list of facts grows when a technique needs more"
N6c p  is     all f: Function | pure(f) unless "f states otherwise"
N7  p  must   all f: Function, k: Frame | writes(f, Scatter) => declares(f, grid_size(f, k))
              -- stated from a value f reads (the output's size the camera data carries, one element per pixel)
              -- or from its own knobs (o:12-25)
N7a p  must   all f: Function | writes(f, Scatter) => "the API gives every index the empty value first and combines what lands"
N7b p  may    all f: Function | writes(f, Scatter) => "f runs several times per call"
N7c o:11-30 never "a function whose scatter's API runs it several times per call writes anything but scatters"   -- any other scatter may sit beside other writes
N7d o:11-30 is "a once-a-frame function has no index: it reads the whole of an input; 'at its own index' stated on one is a mismatch of facts"
N7e p  must   all f: Function | combine(f) = Stated => "the element's type states the combine once (name, ordered or not, empty element), naming no API; each API's extension holds its code by name; a node scattering so where it lacks it is refused, naming the type and the API"
N7f p  must   all f: Function | combine(f) = Stated => "the rounds join it by the same combine, earlier first; an API landing values in any order refuses an ordered combine, and one it cannot land, by name"

# Work that creates work
N8  o  must   all n: Node | emits_work(n) => "the work is returned to the caller, which decides whether to call again"
N9  p  is     all e: Edge | timing(e) = Iterated => "node(src(e)) emits the new work into src(e), bound back to its input dst(e)"
N9a p  must   all e: Edge, k: Nat | timing(e) = Iterated =>
                round_value(dst(e), k) = (if k = 0 then value(start(dst(e)), f) else written(e, k - 1))
N9b p  must   all e: Edge | timing(e) = Iterated => "the system repeats, as one block until e carries no items," cycle(e)
N9c o:11-30 must all e: Edge | timing(e) = Iterated and "e carries other than a set of items" => refuses(Compiler, e)   -- TypeMismatch [L4]
N9f p  must   all e: Edge | timing(e) = Iterated and "src(e) is items emitted without the statement that the work ends when fed back" => refuses(Compiler, e)   -- TypeMismatch [L4]
N9d o:11-30 is "cycles of iterated edges sharing a function are one block, repeated until none of its iterated edges carries items; each fed input takes its own edge's value of the round before, empty when that round wrote none"
N9e o:12-02 must all e: Edge | timing(e) = Iterated and "no path of edges neither late nor asynchronous leads from the reader of dst(e) to the writer of src(e)" => refuses(Compiler, e)   -- TypeMismatch [L4]
N9g p  must   "an iterated edge into an input stating no start, or whose start is unconnected, is refused by the input's name"
N10 o:11-30 must   all o: Output, k: Nat | "o is an output of the cycle read after it" => value(o, f) = joined_value(o, k)
              -- emitted items one after the other; a unique scatter: each index from the round that wrote it
N10a o:12-01 must all e: Edge | timing(e) = Iterated and "type(src(e)) has no stored form" => refuses(Compiler, e)   -- TypeMismatch [L4]
N10b o:12-01 must all o: Output | "o is an emission or a scatter of the cycle read after it, and its type has no stored form" => refuses(Compiler, o)   -- TypeMismatch [L4]
              -- the system counts, copies and joins values only through the stored form
N11 p  must   "each round ends" and "that the rounds end is the component's to ensure"   -- tiles shrink to a pixel
N12 o:11-30 may  on_device_rounds(x) only when correct(x)
              -- rounds and joins kept on the device holding the values, no wait between rounds: an optimisation, after correctness

## Devices, APIs and kernels
rel supports(Device, Api), same_rules(Device, Device), opens_device(Any), maps_slots(Any)
rel crosses_devices(Edge), part_of_library(Any)
rel native_values(Api), allocates(Api), fuses_code(Api)
rel shares_resources(Api, Api), share_data(Node, Node)
rel drives(Kernel, Node), offers(Any, Any), open_fn(Function), runs_where(Function, Function)
rel unit(Any), host_step_inside(Any), holds_words(BackEnd), split(Node), splittable(Function)
fn kernel : Node -> Kernel
fn api : Node -> Api
fn caller : Function -> Function
fn node_of : Function -> Node
fn stored_form : EdgeType -> Layout
fn slots : Api -> {Device}
fn room_needed : Node -> Nat
fn room : Node -> Nat
fn checks : Any -> Nat                     -- waits for the device made by a unit's checks

# Topology
D20 o:12-21 is "a topology states the machines and devices used, how they connect and what data is transferred, described through the API"
D21 o:12-21 is "a unit is a CPU, a group of CPUs standing in its place, or a GPU"
D21a o:12-23 may "units together own more cores than the machine has; it is said where it happens (probably more processes than cores, balanced by the operating system)"
D21b o:12-23 is "in the topology's eyes a whole GPU is one unit, which describes inside it how its work is divided; calls in bands are supported there"
D22 o:12-21 may "GPU code invoked through draw calls"
D22a o:12-21 must "GPU code with a domain of control of its own runs as a specialised unit, its data bridge optimised in compilation"
D22b o:12-21 never "persistent GPU kernels relied on everywhere"
D23 p  is     "units on one machine share its memory; across machines an edge is a gate with a real far end; purposes of machines are no concepts of the system"
D23a p  must   "the two ends of an edge between machines compare what each runs: the cut (each unit, node and edge), and per component its declared ports and functions and the digest of each part of code it runs; a component whose code is not known stands on no far machine; a difference is named by the part that differs, both values said"
D23b o:12-25 may  "a machine names a fallback, a unit of the machine the program runs on: where it does not answer, at compile or in a run, what stood on it runs there, with a warning naming both"
D23c p  must   "every node on a machine naming a fallback has code for the fallback; judged at every compile, the machine answering or not, and refused by the node's name"
D23d o:12-25 must "the sections of a machine lost start fresh on its fallback, and what was made of them starts over; everything else keeps its state"
D23e p  must   all p: Program | diverted(p) => (diverted(p) unless compiled_anew(p))   -- no return by itself; a restart tries the machine first
D24 o:12-26 never "the system moves work from one device to another by itself"   -- it runs what the program states
D24a o:12-26 may "the system shows a suggestion of a placement with the gain expected of it"
D24b o:12-26 may "a program holds code that moves work between devices"

# Devices
D1  o  must   all d: Device, e: Device | same_rules(d, e) and "d and e are told apart only by" (apis(d), apis(e))
              -- even where that makes unwise things possible
D1a o  must   all x | "x is a rule (scheduling, state, growth, emission, crossings, fusion)" => "x is stated over devices and APIs, never for one kind of device"
              -- no separate architecture for CPUs
D2  o  never  some c: Component | knows(c, "hardware") or opens_device(c)
D2a o  must   maps_slots(Host)                                 -- the host maps device slots to hardware
D2b p  must   "a structure names device slots only, each GPU of a machine a slot of its own; the run says which hardware each slot is; a slot it does not give is refused by name, no other device standing in for it"
D3  o  may    all e: Edge | crosses_devices(e)                 -- and so kernels
D3a o  accept all e: Edge | cost(e, "crossing devices")        -- known and accepted
D3b p  must   all e: Edge | crosses_devices(e) and stored(e) => "the value crosses through" stored_form(type(e))

# APIs
D4  o  must   all c: Component, a: Api | supports(c, a) => "c has an implementation for a"
D4a o  is     all a: Api | some d: Device | supports(d, a) and some e: Device | not supports(e, a)   -- supported by some devices, not others
D5  p  must   all a: Api | part_of_library(a)                  -- like a component or an edge type
D5a p  must   all a: Api | declares(a, native_values(a)) and declares(a, allocates(a)) and declares(a, fuses_code(a))
                and declares(a, slots(a)) and declares(a, "how to open a back end on a slot")
              -- native_values: its own language's values, else words in the device's buffers
D5b p  never  some a: Api, d: Device | names(Core, a) or names(Core, d)
D5c p  must   all a: Api, x | touches(a, x) => x in files(a)
D5d p  must   "value types of the core itself are declared by every API that needs them"
D6  o  may    all a, b | shares_resources(a, b) and "nodes n, m of a, b in one kernel" => share_data(n, m)   -- CUDA with Vulkan

# Units
D7  o  must   all k: Kernel, n: Node | kernel(n) = k => devices(n) in devices(k)
D7a o  never  some n: Node | "n carries a device outside kernel(n)"
D7b o  must   all n: Node | decides(n, api(n)) and (count(devices(kernel(n))) > 1 => decides(n, devices(n)))
D8  p  must   all g: Structure, k: Kernel, n: Node | drives(k, n) => declares(g, drives(k, n)) and "the compiler places control accordingly"
D8a p  never  some n: Node, k: Kernel | drives(k, n) and knows(n, k)
D9  o  may    all k: Kernel, x | not offers(k, x) => refuses(k, x)          -- "you can't do that here"
D9a p  must   all k: Kernel, x | offers(k, x) <=> "x follows from the APIs devices(k) support"   -- never from a kind of device
D10 p  must   all f: Function | open_fn(f) => runs_where(f, caller(f)) and compiled_into_caller(f)   -- whatever unit its node is in
D10a p must   all f: Function | open_fn(f) => "its component has code for the caller's API" and
                "the state it reads reaches the caller's device in a form the component itself gives"   -- [T12]
D11 p  is     unit(u) <=> "u is consecutive calls on one back end b" and holds_words(b)
D11a p never  some u | unit(u) and host_step_inside(u)
D11b p must   all u | unit(u) => "a count the device wrote (items emitted) is read there by the calls after it"
D11c p must   all u | unit(u) => checks(u) = 1                -- emission outgrowing its room, a state needing to grow: once, at the unit's end
D11d p must   all u | unit(u) and "a check fails" => "u runs again from the states it started with, the grown ones moved across by their own code"
D11e p must   all n: Node | declares(n, "the bindings its growth decides on")   -- read with that check

# Kernels of several devices (may come later than the rest)
D12 o  may    all n: Node | count(devices(n)) = 1 or split(n)  -- screen tiles, ray batches
D13 p  must   all n: Node | split(n) => "a share of its calls runs on each of devices(n); a grid function covers the part given and writes one value per index of it"
D13a p must   all n: Node | split(n) => "the system joins the shares through each output's stored form"
D13b p is     splittable(f) <=> "every call depends on its own index alone" and not writes(f, OwnState) and band(f) = 1
D13c p must   all n: Node, f: Function | split(n) and f in functions(n) => splittable(f) or open_fn(f)
              -- open functions run where their callers run, so a node of only those splits trivially

# Devices that cannot allocate while they work (a GPU)
D14 o  must   all n: Node | not allocates(api(n)) and room_needed(n) > room(n) =>
                "the system reads room_needed back, gives larger room with the old contents moved across by the node's own code, and runs the call again"
D14a o accept "a wait for the device when growth is checked"
D15 p  must   all f: Function | writes(f, Emit) and not allocates(api(node(f))) =>
                "items go into room the system gives; on overflow more is given and the call runs again from the node's state as before the call"
D15a p may    all f: Function | writes(f, Emit) and writes(f, OwnState)
D15b o:12-01 must all a: Api | not native_values(a) => "a runs by [D14] and [D15], whatever its code can do"
              -- allocates(a) matters only when native_values(a)
D15c o:12-01 may  all x | "x is an API or a node" => "x holds state and memory of its own"
              -- some APIs rely on such things
D15d o:12-01 must all n: Node | "n is agnostic to any state changing except that which an edge connecting n to that state explicitly describes"

## Control and compilation
enum Outcome = Fused | StoredWhy | OpenCompiledIn | OpenCalled
enum Mark = Fuse | Apart | Unmarked
enum BuildMode = Background | WaitFirst
sort Option, Build, Rule
rel affects_result(Any), has_setting_default(Option), runs(Any, Any)
rel fusion_rule(Rule), speaks_of(Rule, Any), applies(Rule, Edge), meets(Rule, Mark)
rel same_grid(Function, Function), same_backend(Function, Function), every_read_fused(Function)
rel bitwise_equal(Any, Any), hand_written_fusion(Any), needed_by(Any, Any)
rel own_compiler(Any), necessary(Any), ready(Build), failed(Build), replaces(Any, Any)
rel compared_beside(Any, Any), cached(Build), keeps_cache(Api), driver_caches(Api)
rel restart_needed(Any), linked_against_running(Build), difference(Any, Any)
fn mark : Edge -> Mark
fn outcome : Edge -> Outcome
fn writer : (Function, Input) -> Function
fn dynamic_form : Any -> Program           -- inputs called indirectly, every output stored
rel has_code(Function, Any)                -- f states code for the API named
fn build_mode : Program -> BuildMode
fn comparisons : Any -> Nat                -- frames run beside what is replaced
fn instruction_set : Build -> Any
fn kept_limit : Any -> Any

# Control
C1  o  never  some n: Node | has_control(n)                    -- control lies outside the nodes
C1a p  must   decides(System, "what is called, when, in what order, and where results are held")

# Compile-time options
C3  o:11-29 must all x | not affects_result(x) => x in Option and setting(x)
              -- anything not significantly affecting the deterministic functions of a structure's execution: fusion,
              -- when and how code is built, caching, the order of work the system chooses
C3a p  must   all o: Option | has_setting_default(o)
C3b p  must   all o: Option, g: Structure | valid(g) => runs(System, g) when "o is off"

# Fusion
C4  o:11-29 is "fusion" = "an input to the compiler, given on the structure and shown there" and not "fusion" in Api
C4a o  may  all e: Edge | mark(e) in Mark                 -- asked to be fused, kept apart, or unmarked
C4b o  must all e: Edge | mark(e) = Unmarked => "the general rules decide outcome(e)"
C4c o  must all e: Edge, r: Rule | mark(e) != Unmarked and not meets(r, mark(e)) => refuses(Compiler, e)   -- with the rules' reason
C4d o  must all e: Edge | shows(compiled(g), outcome(e))
              -- Fused; StoredWhy: stored, and why; an open function compiled into or called by its caller
C5  p  must   all r: Rule | fusion_rule(r) => all x | speaks_of(r, x) => some n: Node | declares(n, x)
              -- so a new node fuses without anyone writing code for it
C5a p  must   all e: Edge | (no r: Rule | applies(r, e)) => "the boundary stays"
C6  p  is     all f: Function, i: Input, w: Function | w = writer(f, i) =>
                (outcome("f reading i") = Fused <=>
                  domain(f) = Grid and reads(f, i, OwnIndex)
                  and pure(w) and same_grid(f, w) and "w writes only that one value: OneAtOwnIndex" and band(w) = 1
                  and "w reads nothing but at OwnIndex or ByCall"
                  and same_backend(f, w) and fuses_code(api(node_of(f))))
              -- the first rule: f computes the value in place, calling its writer compiled in
C6a p  must   all w: Function | "the value is still stored for any other reader" and (every_read_fused(w) => not runs(System, w))
C7  o  must   all o: Output | "read by a fused part and by an unfused one" => "fused where fused, and also written to a buffer for the other reader"
C8  o  accept "fusing two parts makes no difference to speed"  -- existing compilers optimise across the boundary either way
C8a o:11-29 may "the program later states overrides of those compilers' own choices"   -- not designed yet
C9  o  accept all g: Structure | not bitwise_equal("fused outputs", "unfused outputs")   -- a driver merges a multiply and an add
C9a o  never  some x | threshold(x) and builtin(x) and "x is a tolerance between fused and unfused"
C9b o  must   decides(User, "the degree of fusion")           -- and so exactly how things look and work
C10 o  may    some x | hand_written_fusion(x)
C10a o never  some x, y | hand_written_fusion(x) and needed_by(x, y)   -- outside the architecture: everything works without them
C10b o accept "hand-written fusions show how to write a better general fuser: ongoing upkeep"

# Compilers
C11 o  must   uses(System, "existing compilers: rustc, the GPU driver")
C11a o never  some x | own_compiler(x) unless necessary(x)     -- necessary: for performance or by another rule here
C12 p  default "node functions are written in Rust and WGSL; the machinery generates the control around them"
C12a p never  looks_inside(System, "functions") unless "a measured gap demands it"

# Builds
C13 o  must   all c: Component | "c ships compiled once as dynamic_form(c)"
C13a o must   all g: Structure | valid(g) => runs(dynamic_form(g), g)      -- at once
C13b o must   all b: Build | "b is the optimised build, checked against the dynamic form" and ready(b) => replaces(b, dynamic_form(g))
C13d o:12-24 must all f: Function | has_code(f, "the scalar API") => "the dynamic form of f calls element(f)" and not "it states again what element(f) works out"
                and "a loop several components share is written once, with their type"   -- [A4a] [C13]
C14 p  default all p: Program | build_mode(p) = Background
              -- the dynamic form runs at once; the built form replaces it between two frames when every build is ready
C14a p must   all b: Build | failed(b) => shows(System, b) and "the dynamic form runs on"
C14b p may    all p: Program | build_mode(p) = WaitFirst      -- waiting for the builds before the first frame
C15 o:11-29 must all x, y | "x is built code" and replaces(x, y) => compared_beside(x, y) and shows(System, difference(x, y))
C15a o:11-29 must setting(comparisons(x)) and comparisons(x) >= 0          -- a lever of the operator; none included
C15b o:11-30 must [C15] when build_mode(p) = WaitFirst and [C15] when "code is rebuilt for a knob change"
C15c p default comparisons(x) = 1
C15d p never  some x, y | difference(x, y) != 0 and refuses(System, x)       -- a difference is shown, not refused
C16 o  must   all b: Build | "b is made for the user's machine" and cached(b)
C16a o:11-29 must all b: Build | "b is native code" => "b is loaded into the running program and replaces the dynamic form" and not restart_needed(b)
C16b o:11-29 must all b: Build | linked_against_running(b)    -- the core and the parts are shared libraries; the build links against those very files
C17 o:11-30 default all b: Build | instruction_set(b) = "the machine's own"   -- a compile option, on
C17a o:11-30 default kept_limit("builds on disk") = "4 GB"
C17b o:11-30 must setting(kept_limit("builds on disk")) and "a command clears old builds"
C17c o:11-30 must "the limit is one for all builds on disk, whichever API keeps them; single builds can be deleted by a user who wants more control"
C18 o:11-30 must all a: Api | driver_caches(a) => not keeps_cache(a)

## Speed
rel native_equivalent(Any, Any), near_or_equal(Any, Any), general_means(Any), gap(Any, Any)
rel recorded(Any), runtime_flag_in_hot_path(Any), slow_as_asked(Any), yardstick(Any)
rel beyond_noise(Any), logged(Any), made_by_default(Any), estimate_in_ballpark(Any)
rel gathered_in_background(Any), invalidates(Any, Any)

S1  o  must   all x, y | native_equivalent(y, x) => near_or_equal(speed(x), speed(y))   -- fused or not
S2  o  must   all x | "x reaches speed" => general_means(x)
S2a o  must   all x, y | gap(x, y) and "y is hand-written" => recorded(gap(x, y)) and "closed by a better general rule or compiler"
S3  o  never  some x | runtime_flag_in_hot_path(x) or "wider records or extra passes for those who do not use them"   -- [P6]
S4  o  accept all p: Pipeline | slow_as_asked(p)             -- a poor structure for its algorithm, a costly shading model
S5  p  must   all y | yardstick(y) <=> "y is a hand-written equivalent that exists"
S5a p  must   all x | difference(x, "its yardstick") != 0 and beyond_noise(x) => logged(x)   -- explained or not
S6  o:11-29 never some y | yardstick(y) and made_by_default(y)
S6a o:11-29 must estimate_in_ballpark(x) => "enough"         -- shader alone, known costs, existing yardsticks
S6b o:11-29 may  "a new yardstick is written" only when "numbers look clearly off and the cause cannot be found otherwise"
S7  o  must   gathered_in_background("performance data") and not waits_for(Any, "performance data")
S7a o  never  invalidates("a new measure or method", "old data")

## Correctness and ideal-ness
sort Score, Region, Policy, NodeType, Reference < Component
rel pass_fail(Any), fixed_tolerance(Any), fixed_floor(Any), trade(Any)
rel hand_checked(Reference), scored_against(Any, Reference), lossy_by_design(Component)
rel freedom(Any, Any), alias(Component, Component), same_result(Component, Component)
rel source(Component), probes_contract(Reference), reaches_into(Any, Structure)
rel checked_against_known_form(Structure), sampled(Any)
rel judged_per_circumstance(Any)
fn score : Any -> Score
fn equal_fraction : Score -> Percent
fn distances : Score -> Any                -- how far off the others are, in the type's own measure
fn last_recorded : Any -> Score
fn node_type : Any -> NodeType
fn reference : NodeType -> Reference
fn region : Any -> Region                  -- the inputs a technique accepts, stated as a fact
fn modes : Knob -> {Any}
fn range : Knob -> Any                     -- the lowest and highest value worth setting
fn policy : Any -> Policy                  -- corner cases: a ray starting on a shared face, a graze, a tie
fn wanted : Any -> Any                     -- the speed, timing and consistency the user asks at run time

# The scale
Q1  o  never  some x: Result | pass_fail(x)
Q1a o  must   all x: Result | idealness(x, y) in Percent and "x is valid"   -- everything in the range is valid; admits deliberate artifacts
Q1b o:12-24 is "a technique lossy by design has no standard it must reach: its score measures the algorithm, whose correct implementation is verified before; passing is the judgement of whoever weighs the score against what the renderer is to achieve"
Q2  o  must   "an objective number of quality" and "it guards against quality regressions"   -- quality is subjective all the same
Q2a p  is     "that number" = idealness(x, y)
Q3  o:11-30 is all s: Score | s = (equal_fraction(s), distances(s))
              -- a wrong cell and a distance one rounding step away are told apart
Q3a o:11-30 never some x | fixed_tolerance(x)
Q4  o:11-30 must all x | score(x) >= last_recorded(x) unless trade(x)   -- one below is said, never failed [Q4e]
              -- trade: a technique or knob lowers quality in exchange for something else; tolerated
Q4a o:11-30 never some x | fixed_floor(x)
Q4e o:12-23 must "a score worse than its record fails nothing: it is reported as an output of the test, so whoever runs it gets the feedback"
Q4f p  must   "lost coverage is no lower score: an output recorded and no longer compared, or fewer elements compared than recorded, fails until recorded anew"
Q4b o:12-01 must "over random inputs a score is a distribution (of the inputs fuzzed, how often each score occurred), recorded and shown for every technique; where one number is needed it is taken from the distribution by standard statistical practice"
Q4c p  is     "the one number is the median with the range from the 5th to the 95th percentile; a new set of scores is judged against the recorded distribution by a two-sample rank test (Mann-Whitney), worse being a finding; a technique recorded exact is found worse at any score below 100 %, said and failing nothing [Q4e]; a single score below everything recorded is reported with its seed, no failure by itself; the search for such scores (fuzz) ends non-zero when it finds one, which says found, not failed"
Q4d o:12-01 must "a new set of scores that is better than the recorded distribution by the same rank test at the same level replaces it (a later fall back to the old scores is then worse); the replacement is shown when it happens"
Q5  o  must   "testing measures exist to catch compiler bugs that a continuous score could hide"

# Two levels
Q6  o:11-30 must "nodes are checked during development" and "a compiled pipeline is checked at compile time, for following the rules"   -- its results are scored against nothing [Q18]

# Node types and references
Q7  o:11-29 must all c: Component | scored_against(c, reference(node_type(c)))   -- by a fuzzer or generator; per node, not per structure
Q7a o:11-30 never some n: Node, g: Structure | "n is tested against the whole structure g"
Q8  o:12-24 is all n: Node | node_type(n) = ("inputs(n), each named and of an edge type", "outputs(n), each named and of an edge type")
              -- as a function's signature; never its functions' facts, which say how and not what
Q8b p  must   all c: Component | "c uses the port names of node_type(c)"          -- so a component stands in another's place with nothing rewired
Q8e o:12-25 must "a node type's contract names every input any component of it can have, each of one of four kinds: in all and needed by all; in all and needed by some; in some and needed by all that have it; in some and needed by some of those"
Q8f o:12-25 must "each component states which of its type's inputs it has and which of them it needs"
Q8g p  must   "a component whose statement does not fit its type's contract is refused by the input's name, and so is a structure leaving unconnected an input its component needs"
Q8h p  must   "a type names each output as given by all components or by some; one given by some is compared with nothing unless a reference gives it, and the check says so; reading an output the component lacks is refused by its name"
Q8a o:12-23 must "an input a component does not need adds something used where it is connected and never makes another node type; it need not belong to a feature"
Q8c o:12-24 must "an optional input the component lacks is simply not given, never a refusal, whatever the type's references take; the structure, its source and what is saved still hold the edge, so another component of the type that has the input, put there, reads it again with nothing rewired"
Q8d o:12-24 must "an edge so unread costs nothing: a node only it reads does not run; the compiled structure and the editor say it stands unread, as information and not as a fault"
Q9  o:11-30 must all t: NodeType | some r: Reference | r = reference(t)          -- trivial ones too
Q9a o:11-30 is all t: NodeType | reference(t) = "the type's contract, stated symbolically and functionally"
Q9b o:11-30 must all c: Component | "node_type(c) differs from every existing one" => "c comes with reference(node_type(c))"
Q9k o:12-23 never some t: NodeType | "an existing node type covers the job of t"   -- no two types are redundant
Q9e o:12-01 must all c: Component | declares(c, "what c is within node_type(c): its reference, or one compared with it") and "the checks act on the stated value, never on the name of c"
Q9f o:12-01 must "a node type defines a set of metadata present in every node of that type, describing what each one is; whether a node is a reference lives there; the node type describes the metadata's form and each node has its own value of it"
Q9g o:12-01 may "a node type has several references, to accommodate different subtypes and policies"
Q9h o:12-01 must "a node type is declared as a library part in one place: its named inputs and outputs with their edge types and the form of its nodes' metadata (fields, each with allowed values); a component states its type and takes its ports from it; a component whose code does not fit that type or whose metadata does not fit the form is refused with a plain message"
Q9j o:12-04 must "a field that is a subtype lists no values in the type's declaration: its allowed values are those the type's references state, so a new value (an effect, a projection) arrives with its reference and touches no file of the type"
Q9i o:12-01 must "the checks know four meanings of what a node is: reference, compared with it, generator (makes sampled values of an edge type), probe (turns an open output into stored values); a type's metadata form says which of its values carry which meaning and may add fields of its own; what only probes a source's contract is that source type's reference"
Q15e o:12-01 must "corner cases and edge cases are the same thing and may be the domain of any reference; whatever of a node no reference covers is flagged, so that what has references can be tracked; references may be a little behind"
Q9c p  must "a node whose type only its own technique has is checked the same way: its reference is the simplest node of that type; what the rounds leave when run to the end is compared; corner cases by the stated policy [Q15] and by the component's other implementations against its CPU one"
Q10 o:11-30 must all r: Reference, x | scored_against(x, r) => hand_checked(r) and before(hand_checked(r), scored_against(x, r))
              -- hand-checked tiny worlds with known answers
Q10a p must   "a reference has two known answers at least, so that an answer planted in another's place is caught"
Q10b p must   "each decided mode of a corner case a reference declares [Q15] is covered by a known answer worked by hand at that mode, which another mode of the case would fail; a run per mode, never per pair of modes"
Q14 o:11-30 must all c: Component | source(c) => probes_contract(reference(node_type(c))) and not scored_against(c, "another's output")
Q14a o:12-02 must "the node type of a source declares what checks its contract"
Q14b o:12-02 must   "a source's node type declares its checks as node types, by the edge types they take (the source's outputs) and give, never by a component's name [N5b]; the references of those types check it; a declared type that takes something else, or of which the library has no reference, is refused with a plain message naming the source's type and the edge types; one declaring none has no reference, as any other node type without one"

# Checking a component
Q11 p  must   "generators make values of the type's edge types for the input nodes of a structure holding both nodes, which runs and compares their outputs: stored values element by element, open functions by calling both with generated arguments"
              -- worlds and their changes, cameras, rays, frame sizes
Q11g o:12-09 must all n: Node | "component(n) is no generator" and "a generator feeds an input node from outside, reading only other generators' values"   -- it may be compiled and run together with the structure it feeds, on any device
Q11a p must   all c: Component | lossy_by_design(c) => "c scores lower against its type's reference" and not fails(c)
              -- a top surface filling overhangs, a coarser level of detail
Q11c o:12-07 must "a component whose loss is rounding states per device the largest difference it was seen at, in rounding steps; a score beyond it, or on a device with no bound stated, is said beside the score and fails nothing (o:12-23)"
Q11v o:12-25 must "a stated precision is no line of failure: whether a result is out of all proportion is for the developer to look at and judge"
Q11w o:12-25 must "a component whose precision depends on a value it is given (a setting or an input that chooses it) states its precision for each such value"
Q11k o:12-23 must "a check is its name: the component, its reference, the API and device it runs on, its setting; what fed it is not recorded; its inputs are a sequence derived deterministically from that name and the node type's declared inputs (or stated by the type), so the generators and procedures are the same for a given name, and adding, changing or removing a generator renames no check and adds none"
Q11s o:12-23 must "an edge type's simple reference generator is a set of cases picked by hand; in a check every input is fed by its type's reference generator while one input at a time is tried against the type's other generators; inputs a node type states to be of the same data vary together, then each alone among those that agree (o:12-24)"   -- a sum, never a product
Q11t p  must   "a fault seen only in a mix of two inputs' generators is found by adding the case to a type's picked cases where the type's contract needs it, else to the component's own [Q11x]"
Q11x o:12-24 may "a technique has test cases of its own, as long as they raise no annoying false alarms"
Q11y p  must   "a component states cases of its own for an input, each with its reason; they are fed after what the input's type lists, once, in its check alone, the other inputs as usual; a difference found there names the case and its reason; no other component is fed them, and one stating none is checked as before; the type's list keeps what the type's contract needs"
Q11z p  must   "which case of a list a frame feeds follows from the seed, the frame and the list, never from how much a check runs, so a case appended changes only the places that come to give it; a list holding more cases than a check has places (seeds times frames) is refused, with the advice to state on a component what it alone needs"
Q11u p  must   "a type made from other types' values lists generators too, reading other generators' values: the function of a reference of a node type giving it or, read where no reference has code, the simplest technique's; the function stands in the type's directory and the component declares it from there, its known answers or check vouching for the generator; a type lists the fewest that together meet its corner cases and optional functions; but for a component's own cases in its own check [Q11y] nothing else feeds a check, so a part added feeds none until a type lists it; a type read by some input and listing no generator is refused by name with the library's metadata"
Q11d o:12-10 may  "a reference states, beside the contract a component is held to, the truth it approximates; the component's record also says the largest distance from the truth, which never fails a check; one grown is said as any score worse than its record [Q4e]"
Q11m o:12-26 must "techniques of antialiasing share one aim, so they are measured against one standard: supersampling, brought to the pixels by a good resampler; no algorithm of antialiasing is itself a standard"
Q11n p must   "a technique's own exact form still shows that its code does what it says; the standard of [Q11m] is a measurement beside it"
Q11b p may    "a function run once a frame states that the state it writes only chooses among samplings the checks hold equally good; no check demands that losing an update of it lower a score; the check runs the technique with that state at several values and requires their scores to agree within a spread the function states"
              -- a frame counter choosing a jitter, or the phase of a checkerboard
Q11e o:12-26 must "a technique that needs time to settle states so in its metadata; its score is then also a list, the mean of the scores of the frames in each range between powers of two (frame 1; 2; 3-4; 5-8; ...), eight at most, so at most 128 frames; coarse on purpose, it shows how long settling takes; a measurement, never a pass or a fail"
Q11f p  must   "how a technique settles [Q11e] is a run of its own beside the ordinary check: frame 1 is fed the generators' first values, and from frame 2 on every input stands still at what the generators give at their next seed, as one may give the same value every frame, the frame's number going on; an input that is the technique's own output of the frame before is given that output by a late edge, the reference's its own; it is the input stating what it starts as that the node type does not call another's value of before, and the output is the one of its type"
Q11h p  must   "how a technique settles [Q11e] is measured at the default knobs and the first place of each API alone; the record holds a line per output, a list of at most eight numbers for the share of elements differing and for the largest steps of each kind counted in steps, each with its worst frame"
Q11i p  must   "a frame of a technique settling [Q11f] is compared with the reference's same frame, which finds a late fault, and with the reference's last, the settled result, which shows how far there is to go (its worst frame from frame 2 on); where some frame of each of the reference's last two ranges differs from its last, the record says that the reference still changes"
Q12 p  must   all t, x | freedom(t, x) => "x scores fully"    -- a contract leaving freedom is judged by what it shows
Q12a o:11-28 must all c, d | same_result(c, d) => alias(c, d)  -- accepted in its place, for consistency
Q13 o:11-30 must all t: Technique | declares(t, region(t)) and "generators sample inside region(t)" and names(score(t), region(t))
              -- a column march exact only for level cameras
Q13a o:11-30 may  all k: Knob | declares(k, modes(k))
Q13b o:11-30 must all k: Knob, m | m in modes(k) => "the check tries m"
Q13g p  must  all k: Knob | "the modes of k and the features left out vary one at a time, never as a product"
Q13d o:12-08 may  all k: Knob | "the reference follows the technique's mode of k: it declares a knob of the same name with modes(k) and computes each"
Q13s o:12-10 may "a node type, or one value of its subtype, states a relation between its inputs' sizes its techniques accept (a field at an integer multiple n of the view per axis, n up to a stated bound); the check feeds each multiple by providers sized from one shared view; the score names the multiple"
Q13c p  may   all k: Knob | declares(k, range(k)) and "a value outside range(k) is accepted, nothing clamped"
Q13e p  must  all k: Knob | "each end of range(k) that is not its default is checked, the reference at the same value where it declares k, judged by the loss the component states alone [Q11a] [Q11c] (exact where it states none; no wrong element where it states rounding, a difference beyond its bound said and failing nothing)"
Q13h o:12-23 must "the records are a measured mapping from the accuracy demanded of a component to the error it gives, so choosing an accuracy picks the setting giving that error margin; the settings showing how the error depends on a knob are recorded, its range's ends at least"
Q13u p must  "what was not tried does not count as right: a check in which an output equals the input it was compared with everywhere is refused (a setting leaving out a feature and a knob's end apart), and so is a declared feature that no input reads"
Q13f p  must  "each part of an output its code tests is withheld alone, with the parts needing it [T14f]; all that remains equals bit for bit the same way with every part asked; no score or record per part withheld; the reference's ranked answers past rank 0 [Q15f] are excepted"
Q13r o:12-02 may  "a region takes a number from a knob of the node stating it, naming the knob; the test of membership and the generator staying inside receive the knob's value; the number in the node is the knob's default"

# Corner cases
Q15 o:11-30 must all t: Technique | decides(t, policy(t))    -- a casting algorithm determines its own corner-case policy (a shared face, a ray starting on a surface at t = 0, a graze, a tie)
Q15a o:11-30 must all t: Technique | "the reference emulates policy(t) when checking t"   -- no change of architecture
Q15h o:12-25 must all t: NodeType | "the definition of t describes each corner case that can arise in it, with its possible answers and whether it may be left free; one is added as a technique brings it up; that only known cases are listed is a known limit"
Q15b o:12-25 must "a technique states the answer it gives to each case, as a property of itself (per API where its implementations differ), and may offer a knob to give another; that sets the reference, so that both do the same work, only then is a score fair; the reference says which cases of its type it covers and by which knob, whose modes are the answers; a case not stated is checked under the reference's default and scores as measured (o:12-01)"
Q15i p  must   "a corner case is described in one place: adding one touches the node type, the references covering it and the techniques stating it; a case or an answer a component names that its type does not describe is refused"
Q15j o:12-25 must "a corner case no reference covers refuses no node: the node is marked as not fully tested, the case named, wherever its score or its description is shown; a score is official only where a reference exists that does the same work"
Q15k p  must   "a corner case a technique says nothing of marks it as not fully tested alike [Q15j]"
Q15c o:12-01 may "a policy leaves a case free (any of the tied): the reference gives every answer the case allows and a result that is one of them scores equal; the score names the cases left free"
Q15f o:12-02 must "the reference gives the answers of free cases [Q15c] by a rank, a knob it declares: with cases free it answers, of each element, the one of that rank among the distinct answers allowed; the check runs ranks 0, 1, 2, ... until one gives no answer that is new for any element, and the union is the allowed answers; a reference with a case that can be left free declares its rank and the most answers it gives of an element, else it is refused naming its node type; one still giving new answers past that many is refused, saying so; it stays a node of the same type, its outputs no sets"
Q15g o:12-25 never "a score fails for a corner case: a technique giving another answer to one than it states is said beside its score, naming the case, as a score worse than its record is [Q4e]"
Q15d o:12-01 must "how a scatter's combine decides a tie is a fact of the API implementing the combine, stated by the API; a component scattering through it inherits it, and the check reads it from the API the component is placed on"

# Checking a pipeline
Q18 o:12-23 never "a pipeline is judged by another pipeline, one written by hand or one derived from its nodes"   -- structures grow exponentially: no test pipeline for each
Q18a o:12-23 accept "losses, each within its own part's bound, add up to a poor picture; correct parts validly wired are something their author did not mean"
Q18b o:12-23 never "a check, score, warning or workaround is made for an outcome of [Q18a]"
Q18c p  must   "a pipeline is held by its parts: each component against its node type's reference on the same inputs"   -- [Q7]
Q18d p  must   "a pipeline is held by its joints: each edge type once for each way it can travel (into a device and out of one, between two engines each way, late, asynchronous), held to the same structure with that edge travelling plainly"
Q18e p  must   "a pipeline is held by the compiler's checks: each transformation (fusion, splitting, placement, rounds) on and off for one and the same structure, on a fixed number of structures drawn by seed; equal wherever equality is guaranteed, else measured"
Q18f p  must   "a shipped pipeline compiles, runs and breaks no rule; its picture is given no score"
Q16a o:11-30 never some x, g: Structure | "x is a check" and reaches_into(x, g)
Q17 o:11-30 never some g: Structure | checked_against_known_form(g)
Q17a o:11-30 is  valid(g) <=> "g follows the rules enough to compile"   -- what it does after that is anyone's bet; [L1]
Q17b o:12-09 must "the post effects a program runs after its structure's output nodes [G7c] are no part of holding the structure, each being checked against its own reference"
Q17e o:12-09 never "checking a structure includes post effects or states a bound for a chain of them"
Q17f o:12-09 accept "a post effect may enlarge what the structure's stated loss allows; it is left to be judged"
Q17g o:12-09 may "the user describes a test of a whole system, a structure with post effects run on its outputs, as a kind of its own that is not the checking of a structure"
Q17k o:12-22 never "correctness is tested where the work would grow beyond linear in the techniques"
Q17l o:12-23 never "a test enumerates placements"   -- the pieces are tested, not the structures: each component on each device by its own checks, each edge type crossing once each way, of the rest a fixed seeded number per run
Q18g o  must   "a pipeline's speed, timing and consistency are judged against" wanted(User)
Q19 o  must   decides(User, wanted(User))                  -- at run time: "60 fps" = one frame exactly every 16.666.. ms
Q20 o  must   judged_per_circumstance(Renderer)              -- judging one once is not a fair test
Q21 o  must   sampled(Structure)                              -- not every structure can be verified by enumeration

## Validity and failure
enum Invalid = TypeMismatch | MissingInput | NoImplementation | FeatureNotOffered | UntimedCycle | SelfReference | GeneratorNode
rel compiles(Structure), executes(Structure), intended_image(Structure), not_yet(Any), gap_in_system(Any)
rel lives_on(Any), compiled_anew(Program), restart_offered(Program)
rel diverted(Program)      -- runs without a machine lost, on the fallback that names
fn reason : Any -> Any
fn invalid : Structure -> {Invalid}

L1  o  is     all g: Structure | valid(g) <=> compiles(g) and "g runs without errors"
L1b o  may    all g: Structure | valid(g) and not intended_image(g)
L1a o  must   all g: Structure | valid(g) => executes(g)
L2  o:11-30 is all g: Structure | compiles(g) <=> all i: Input | need(i) = Always => some o: Output | bound(o, i) and accepts(i, type(o))
L2a p  is     all x | not_yet(x) => gap_in_system(x) and "listed and lifted"        -- never a property of the structure
L3  o  must   all g: Structure | valid(g) => all i: Input | (need(i) = Always => connected(i)) and [N4a]
              -- some inputs are optional, some alternative interfaces
L3a o  must   all n: Node, e: Edge | "n cannot support e" => not valid(g) and shows(System, reason(e))
L3b o  must   all n: Node, x | uses(n, x) and not offers(kernel(n), x) => not valid(g)
L3c o:12-01 must "a connection may be invalid for a technical reason; the refusal says plainly that the action is invalid and states the technical reason; no message misleads about why"
L4  p  must   all g: Structure | not valid(g) <=> count(invalid(g)) > 0
              -- by what nodes, edges and units declare and nothing else: mismatched types, a needed input missing, no
              -- implementation for a node's devices and API, a cycle with no timing to break it, a statement of a function that its
              -- place cannot keep [N6h]; each refusal names the place and the reason
L4c o:12-08 must all g: Structure, n: Node | "component(n) is a generator" => GeneratorNode in invalid(g) and shows(System, reason(n))
              -- by its meaning alone; the reason names the node and says it belongs outside the structure, feeding an input node
L4d p  must   "a group made only of input nodes, read asynchronously, is refused by name"   -- until a program needs it: then built [L2a]
L4b o:12-01 must "late edges whose open functions call each other in a cycle are a self-reference error, of its own kind, not a type mismatch: each call around the cycle asks for a frame further back, without end"
L4a p  never  some c: Component, x | refuses(c, x) and x in "a named partner, a pairing, a position, a count"
L7  o:12-24 must "inputs of one node expected to be of the same data [Q11s] but given different copies of it, or one holding more than another, are shown as information when the structure is built, no warning and never a refusal; the node handles nothing itself; having several storages of one world shows nothing by itself [T14j]"
L7a p  must   "the line names the node, its two inputs, where their lines of descent part and the features one side lacks; the command line and the editor both show it"
L7b p  is     "two inputs are of the same data where each line of either is a line of the other, or that line gone on [T14j]"
L8  o:12-26 must "where a part of a renderer fails the renderer has failed; the system does not rescue the part: its duty is to say usefully what happened"
L8a p  is     "a machine's fallback is no rescue: the program names it beforehand, and the system never chooses one"   -- [L6a]
L5  o  must   all x | fails(x) => shows(System, x) and lives_on("the program around the renderer")
              -- defined behaviour: a build that errors, a device limit, a crash
L5a o:11-30 may  all n: Node, x | "x is an input outside region(n), met while running" => refuses(n, x) and fails(compiled(g)) and shows(System, reason(x))
              -- a failure like any other, reading the same from every API
L6  o:11-30 must all p: Program | fails(p) => (fails(p) unless (compiled_anew(p) or diverted(p))) and restart_offered(p)   -- its state may be half-written
L6a o:12-25 must "a machine lost in the middle of a run is a live divert of its work, where it names a fallback, or an error that stops the run"

## Gates and isolation
enum Isolation = WorkerProcess
rel serialized(Any), through_network_stack(Gate), platform_specific(Any), needs_admin(Any)
rel loss_safeguard(Gate), shared_server(Renderer, Renderer), forced_async(Edge)
rel hangs(Any), timed_out_by(Any, Any), survives(Isolation, Any)
fn gates : Edge -> {Gate}
fn latency : Any -> Time
fn frame_time : Frame -> Time

I1  o  may    all e: Edge | "the value of e is bytes" => count(gates(e)) >= 0   -- in one place or several
I1d o:12-01 must all e: Edge | gated(e) and "type(src(e)) has no stored form, and is not an open function crossing by the state it runs over" => refuses(Compiler, e)   -- TypeMismatch [L4]
              -- a gate sends bytes, and a value is bytes only in its type's stored form
I1a o  must   all e: Edge | gated(e) => serialized("what crosses e") and "latency, bandwidth and loss act on the bytes as over a real network"
              -- serialization cost is part of the simulation
I1b o:11-30 must "an edge carrying an open function is gated like any other: the state it runs over (its node's words and those of every node it calls) crosses and is rebuilt on the far side, where the function runs over it"
I1c o:12-01 must "a stored value an open function reads is part of the state that crosses: its stored words beside the nodes' words"
I2  o  must   all g: Gate | through_network_stack(g) and not platform_specific(g)
              -- a local server and a local client actually run and talk over real connections, on any platform
I2a p  must   "latency, bandwidth and loss are applied by a relay of the bench's own between them" and not needs_admin("the relay")
I2b o:11-30 must "a gate really serializes everything sent through, sends it to itself through a local server and a local client, and deserializes it: a network with a loss emulator on it"
I2c o:11-30 must "a lost piece leaves a hole of zeros; a type's encoding and decoding must work with those zeros"
I2d p  may   "a knob of the gate chooses resending instead; jitter and reordering are added as wanted"
I3  o:12-26 must "what loss does to a value is its type's to handle [T23]" and no g: Gate | loss_safeguard(g)
I3a o  may    all r, s | not shared_server(r, s)             -- renderers need not share a server side
I4  o:11-30 must all e: Edge | gated(e) => "timing(e) is unchanged"
I4a o:11-30 must all e: Edge, f: Frame | gated(e) and timing(e) = InFrame => waits_for(f, e) and frame_time(f) >= latency(gates(e))
              -- the gate's latency is added to the frame
I4b o:11-30 never some e: Edge, f: Frame | gated(e) and timing(e) = Async and waits_for(f, e)
I4c o:11-30 may  all e: Edge | timing(e) = InFrame and "possible" => forced_async(e)   -- an option
I4d o:12-02 must "a gate and the node it gives values to are together an asynchronous node with an asynchronous input: values a caller sets on an input led through a gate to an asynchronous edge each arrive once, in order, as many waiting as the edge's knob lets"
I5a o  accept survives(WorkerProcess, "any crash") and cost(WorkerProcess, "a copy of the world and frame transfers")
I6  o:11-30 never some x | hangs(x) and timed_out_by(x, System)   -- a frame may take any time
I6a o:11-30 may  setting("a limit for a hanging worker") and not builtin("a limit for a hanging worker")
I6b o:12-24 must "a call of a function run on a GPU under the CPU's management (a draw or a dispatch the host submits, no kernel of the GPU's own in charge) has a time limit as a knob, in milliseconds, enforced: a call exceeding it fails the program, naming the call; 0 is no limit"
I6c p  default "the knob's default is far beyond any honest call; calls submitted together may take the sum of their limits, and have none if one has none"
I6d p  is     "a device computed on the processor is no GPU: it is slow without being stuck, so its calls have no limit"
I6e p  may  setting("how long a far machine is waited for") and not builtin("how long a far machine is waited for")   -- no limit by default

## Features
sort Feature
enum FeatureSet = Lighting | Textures | MeshesFeature | LevelsOfDetail | Transparency | Animation | WorldEdits | DebugViews | Hdr
rel universal(Feature), keeps_supported(Feature), asked_for(Structure, Feature)
rel built(Feature, Structure), bound_in(Feature, Structure), branched_on(Feature, Structure)
rel stated_by_user(Any), exists_only_with(Any, Feature)
fn supported_set : Structure -> {Feature}
fn left_out : Any -> {Feature}

F1  o  may    all f: Feature | not universal(f)
              -- Hdr: a headroom above none, requested like any feature [G9n]
F1a o:12-09 is "post effects are no feature of a renderer: library components the program runs after its structure [G7c], kept supported as such"
F1b o:12-24 is "a feature is a property of what the renderer is meant to give, or a technique that directly alters it; no thing in the code, where only its implementation in the nodes supporting it exists"
F1c o:12-26 is "whatever is a property of the picture and costs more to give is a feature"
F2  o  must   all f: FeatureSet | keeps_supported(f)
              -- with animated non-voxel instances integrated with the world, lighting integrated with meshes,
              -- transparent meshes and voxels among them
F2a o  accept "most likely no more features are added"       -- the set is in effect constant
F2b o:11-30 is "animation of meshes, lighting integrated with meshes, transparent meshes, transparent voxels (conducting some amount of light), the emulation of refraction, and every other particular effect of light are each a feature"
F2c o:11-30 may all f: Feature | "f is supported by nodes of its own or within nodes"
F2d o:12-01 is "bloom, the emulation of light's interaction with fluids (haze and fog, the cyan tint under water) and every other interaction of light with a surface are each a feature"
F2e o:12-01 must "while the foundation is built: the mechanism of features (lighting first) and one mesh path; the other features arrive in scaling as additions of features, except a feature whose later addition would leave technical debt avoidable only by supporting it now, which is supported now"
F2f o:12-07 must "textures are a feature the bench cannot be without: every block can have a texture, a picture on its faces in place of one flat colour"
F2g o:12-07 must "textures are two layers: one texture map per world, a single picture loaded once from an embedded file or generated, a value of the world's materials part; a block type's description holds per face ids into the map and, as a feature, the coordinates of the face's corners in it [F2l]; a shader reads a texture only through that mapping"
F2l o:12-08 must "a block face stating no texture coordinates is the unit square over its picture, its corners at 0,0 1,0 1,1 and 0,1"
F2t o:12-24 must "a face's mapping is the standard one: coordinates at each corner, interpolated over the face; turning and mirroring follow from the coordinates and have no means of their own"
F2u o:12-24 is  "coordinates that are not whole numbers are a feature the view can request; without it a face's coordinates are rounded to the nearest whole ones that fill a full square, so a block's face shows exactly one full picture, also where they run from 0 to 2; repeating a picture belongs to the feature"
F2h o:12-07 is  "mip levels are levels of the texture map"
F2i o:12-07 must "whether the texture map is virtual is decided by a measurement"
F2o o:12-22 is  "texture read footprints are a feature; a footprint of zero width, its value without the feature, is a sample at a point"
F2k o:12-08 is  "textures are data as well as images: a texture of the map may describe a property of a material (the share of light it lets through) as well as an image mapped on a block's face"
F2r p  must "the most samples along a footprint's long axis (anisotropic filtering) is a knob of the view, 1 being one sample; no shader names a filter; the one read of materials holds it, references read through the same filter, and a test of its own checks the filter against the exact mean over the footprint"
F2q o:12-23 must "the share of light a material lets through is a plain number of the material, which a texture may refine; transparency needs no textures"
F2s p  must "what passes a surface is its material's number [F2q] times its texture's share, per colour, the number alone where no texture is mapped; a ray towards a light is reduced by it at each surface met, as the eye's ray is"   -- per colour in a share: [G20]
F2j o:12-07 is  "textures on meshes are a feature of their own: the corners' coordinates into the texture map [F2m] are a part of the triangles type held only with that feature; meshes made from blocks take them from the block type's face mapping"
F2m o:12-08 must "every mesh states coordinates into the texture map for each corner of its triangles, never optional; so a hit, on a block or a mesh, always has a place in the texture map"
F2n o:12-08 must "textures requested are met wherever the structure can do them: a world stating no textures counts as one whose every texture is its material's plain colour and is rendered with plain colours; only a structure that cannot do textures makes the request invalid"
F3  o  must   all g: Structure | declares(g, supported_set(g)) -- including its devices and node configuration
F3a o  never  some g: Structure, f: Feature | asked_for(g, f) and not f in supported_set(g)
F3b o  must   all x | "x is a report" => names(x, left_out(x))
F4  o  never  some g: Structure, f: Feature | not uses(g, f) and (built(f, g) or bound_in(f, g) or branched_on(f, g))
              -- overruled in part 2026-12-22 by [F4a]: a feature of the switchable set is built and branched on while off
F4a o:12-22 must "a pipeline supporting a set of features has a way to switch some or all of them on and off without recompiling, so they can be tried out"   -- stated as probable
F4b o:12-22 accept "redundant or near-redundant paths in the compiled output, as long as they are bounded"
F4c p  must   "folding removes what lies outside the set switchable at run time, not everything the present request leaves unused; the set is stated with the pipeline, by knobs of the view; its paths are kept compiled as programs each folded for its combination: the present one and those a single switch away, never every combination"
F4d p  never  "a hot path carries a flag for a switch: a switch chooses between compiled paths, the one switched to taking over what runs"   -- [S3]; what becomes of a section's state [G17e, G17f]
F4e o:12-23 may "a switchable feature is built in as long as it costs nothing while the program runs; a reasonable growth of the build is no cost"
F4f o:12-23 is   "a renderer supports as many features as fit a reasonable size; a shader may serve several purposes as long as a feature that is off costs nothing"
F4g p  must "that a feature that is off costs nothing is measured, not assumed"
F5  o  must   all g: Structure | "supported_set(g) is determined from g at compile time" and not stated_by_user(supported_set(g))
F5a p  must   all g: Structure | "supported_set(g) is worked out from what its nodes each declare"
F5b o:11-30 must "the features supported are inferred from the structure, traced through it in the types of its edges; two outputs of one structure may hold different sets"
              -- since 2026-12-07 each such output is fed from a view input of its own
F5c o:12-07 never some n: Node, f: Feature | "the compiler makes n twice for f"
              -- a feature wanted both ways is two view inputs, the nodes after each written in the program; so no node is refused for holding state
F6  o:12-07 must all g: Structure, f: Feature | requested(g, f) => "f is a knob of a view input of g"
F6n o:12-08 is "a knob may need recompilation, a different kind of knob and no less a knob: changing it is complete only once every node whose code it changes is recompiled"
F6o o:12-08 is "a feature supported or requested is a knob needing recompilation [F6n], boolean in most cases rather than generic"
              -- overruled in part 2026-12-22 by [F4a]: a feature of the switchable set is requested by a knob needing none
F6p o:12-08 is "the headroom and the precision are knobs of the view needing recompilation [F6n]: a change of either is complete only once every node whose code it changes is recompiled"
F6a o:12-07 must "support is a rule of every edge: an input asks for support, and an edge at which a feature asked for is not supported makes the structure invalid, the reason at that edge; the same at every interface"
F6b o:12-07 must "the statement is exhaustive: an edge type defines in one place the kinds of information its values carry, and every feature states the kinds it concerns, so whether support is asked is decided for every feature and every edge; nothing is supported or unsupported by silence"
F6c o:12-07 is "a request is no rule of its own: the features requested are what the view fed to the structure uses, and the structure's view input must support them by the rule of every edge"
F6q o:12-12 must "support is asked by the edge: an output is asked to support a feature only when the input on the other side asks for it, an input asking the features requested of it that concern a kind its type carries; an output asked a feature it does not support refuses the structure before compilation, naming the output and the edge into the reader where support is lost"
F6r o:12-12 is "an edge type declares once, knowing no node, the kinds of information its values carry; a feature states the kinds it concerns; at a structure's output what shows or takes it asks, as any input does; an output nobody asks is asked nothing; nothing is stated per port [F6q]"
F6s p  is "an input does not ask for a feature that its own node brings to that kind of information itself: a node adding the light of a medium to colours takes colours without it [F6q]"
F6t o:12-24 is "where inputs expected to be of the same data hold different amounts of it, each feature is supported as far as the least accommodating of them supports it: by the rule of every edge, as each is asked [F6q]"
F6d o:12-07 is "a feature is something a renderer takes as input and makes use of, or an effect it can be asked for (texturing; lighting, the world's lighting part read [G8i]; rendering voxels at all, definitional; shadows and ambient occlusion); the type of an edge is the category of information the user sees; a part is a sub-type of information within a type; a form is the low-level interface or data type by which a type's information is sent between nodes, one type having several (a stored form is one); a feature is requested (starting at the view), supported (asked at the edge [F6q]) and used (what a value holds)"
F6e o:12-07 is "a type has one stored form, through which its values cross between devices: N types need N forms, never a converter per pair of forms"
F6f o:12-07 never some n: Node | "n states or contains a conversion between forms"
F6g p  is "a reader's code is chosen when the program is compiled, from what its input offers; the parts of a type are given on demand [T14d]; nothing is stated per port, and forms are neither ranked by preference nor chosen by cost"
F6j o:12-07 is "the user chooses the world and configures the view and needs no more; a structure is agnostic to both while they do not break its validity, known before anything runs; the editor offers the requestable features from it"
F6k o:12-07 must "a world able to give more than the view requests stays valid: validity is judged against what is requested"
F6l o:12-07 must "the world states the features it uses, the request defaults to all of them, validity is judged against the request; a world using transparency fed to a structure without it is invalid until the user turns transparency off, and the report names what was left out"
F6m o:12-07 is "stored forms that are types of their own today (an octree, a grid) stay separate types, not merged into forms of one type now"
F7  o:11-30 must "the first feature built" = Lighting        -- lit or unlit
F7a o:11-30 must all n: Node, f: Feature, x | exists_only_with(x, f) => declares(n, exists_only_with(x, f))
              -- a fact on the functions and outputs that exist only with it
F7b o:12-09 must "a port reading a part only with a feature, where its providers give that part on demand, declares that feature, as a port existing only with it does"
F8  o:12-24 must "not doing work again where nothing changed is a feature: requested through the view, shown beside the others in the editor, switched while the renderer runs; a pipeline not requesting it runs everything in every run and pays nothing for it [P7]"
F8a p  must "it is a feature of the system itself: it concerns no kind of information [F6b], so no edge asks for it and no component or type states anything of it; every view requests it by a knob needing no recompilation, on where nothing is said; it is of the whole program, requested while any view requests it; no value rests on it"

## The editor
rel editing_allowed(Any), diagnostic_on(Any, Any), at_fault(Any), applies_live(Any)
rel holds_knob_values(Any), rebuilt(Any), remade(Node)
fn views : Any -> Any

E1  o:12-25 is "the document" = "the program's Rust source"
E1f o:12-25 must "a program is shown and edited in its source; the editor draws no graph of it"
E1d o:12-25 must "beside each line that makes a node stand its component (a click swaps it), its knobs, its time and errors, what it reads and who reads it; an edge is observed from there"
E1a o  must   editing_allowed("the document")                        -- always
E1b o  must   all x | at_fault(x) => diagnostic_on(x, reason(x))   -- on the line of the node or edge at fault
E1c o  must   all x | "x is a choice that cannot work" => shows(Editor, reason(x))
E1g o:12-26 must "the editor shows the structure as built: a knob that changes what is built changes what is shown; nodes one line made several times stand side by side at that line"
E1h p  must   "more than a few nodes made by one line are folded into one group with their count"
E2  o  must   [G6a]                                           -- the editor owns everything beyond the boundary
E3  o  must   "knobs and API are beside the node's line, devices beside its kernel's" and all x | "x can" => applies_live(x)
E4  p  must   all k: Knob, n: Node | "k of n changed live" => remade(n) and "state(n) starts over, as at the first frame"
E4a p  must   all k: Knob, x | "k changed live" and rebuilt(x) => holds_knob_values(x)   -- only code that holds knob values
E4b p  must   all i: Input | "a state i fills started over" => "the core states i" and "the program around gives i what is held now, whole: its first value joined with every change since, what a change took away kept as taken away" and "a part not remade, which hears it too, ends equal to one that was"   -- the core cannot make a whole world from changes
E5  o  must   views(Editor) = "how a pipeline is running, per pixel and per situation"
E7  o:12-22 must "the editor edits a program's Rust source, with full Rust editing" and "existing libraries are used for it rather than reinvented"
E8  o:12-22 must "the editor opens any Rust program at all that uses the library, with modules of its own, other libraries and any other code"
E8a p  is     "a program is a cargo package (a lone .rs file a package of one), built by cargo against this checkout's library and run in a worker process [R10]; opening it runs its code and needs the Rust toolchain at run time"
E8b p  must   "a choice made beside a line is written into the source where the structure recorded its place: a node made by a plain call is changed in its line; for one made in a loop, by a helper or from data the place is shown and the source is edited by hand; knobs stay live without a rebuild"
E9  o:12-22 must "every view the editor deals with is treated alike; routing views to viewing areas is a feature of the editor; a renderer knows only that the view requests its outputs, not how they are used"
E9a o:12-22 must "the editor changes the view by itself to switch off the features no visible view uses"
E10 o:12-22 may "several output views of one renderer, the user choosing the pane each is in"   -- one plausible design: each pane a docking bar of views, dragged between them
E11 o:12-22 is "renderers side by side serve visual quality, not speed: telling whether two renderers give images of similar quality and how they differ"
E11a p must   "timings are taken one worker at a time: workers sharing a GPU disturb each other's timings"

## Keeping to this document
rel changes(Any, Any), differs(Any), violation(Any), by_design(Any)
rel answered_by(Any, Any), binding_test(Any), judges(Any, Any)
rel run_with_every_change(Any), counted_by_cases(Any)

K1  o:12-26 may  all x | changes(x, "the document") => x = Owner or x = Agent
K1a o:12-26 never "a change by the agent is short-sighted"
K1b o:12-26 must "the document looks forward, is concise and clear, and repeats nothing"
K2  p  must   all x | "x is in the code" and differs(x) => violation(x) and recorded(x) and not by_design(x)
K3  p  must   all x | "x is a question open to the owner" => "x stays open" unless answered_by(x, Owner)
K5  p  must   all x | binding_test(x) => run_with_every_change(x)
K5a p  is     binding_test([N5a]) and binding_test([T3]) and binding_test([N5b])
              -- adding a component of existing types touches only its own files; adding a new type of node or edge
              -- touches only it and the components using it; the build fails if code outside a component names it
K5d o:12-08 may all c: Component | "c names, besides its own files, the module of each of its ports' edge types and that of its node type, for code several components of that type share"
K5b p  is     binding_test("with fusion off, sampled valid structures run, and their fused outputs' ideal-ness is measured")
K5c o:12-07 must all x | binding_test(x) => judges(x, "what a part's code refers to: paths, items, identifiers")
              and not judges(x, "texts shown to people: a type's sentence, hints, labels")
              and not judges(x, "comments")
K6  p  never  counted_by_cases("progress")                    -- never by cases made to work

## Open questions
X2  o:12-21 open "how the API exposes data types"
X3  p  open   "how a topology is written through the API"
