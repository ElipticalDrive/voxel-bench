### Checking a component

- **◇** Generators make the values of the type's edge types (worlds and their changes, cameras,
  rays, frame sizes) for the input nodes of a structure holding both nodes. A generator is no node
  of any structure: it feeds an input node from outside, reading only other generators' values,
  though it may be compiled and run together with the structure it feeds, on any device (owner,
  2026-12-08 and 2026-12-09). The outputs are compared: stored values element by element,
  open functions by calling both with generated arguments. A component that is lossy
  by design (a top surface filling overhangs, a coarser level of detail) scores lower against
  its type's reference instead of failing someone else's.
- Generators are the edge type's own ([Edge types](edge-types.md)). One of them is its simple
  reference generator, which feeds a set of test cases picked by hand to try the various
  behaviours, rather than generating cases. In a check every input is fed by its type's
  reference generator, while one input at a time is tried against the type's other generators
  (owner, 2026-12-23): inputs add up, they never multiply. Inputs a node type states to be of
  the same data (hits, and the query they were asked of) are fed from one source: they vary
  together, then each alone among those that agree (owner, 2026-12-24). **◇** An input a node
  type states to be another input's value of the frame before (the last camera, of the camera)
  is fed what that other one was fed in the run before; in the first run, which has none
  before it, what that other one is fed then, so that run is scored too. **◇** A fault seen
  only in a mix of two inputs' generators is found by adding the case to a type's picked cases
  where the type's contract needs it, and else to the component's own.
- A technique may have test cases of its own, as long as they raise no annoying false alarms
  (owner, 2026-12-24). **◇** A component states them for an input of its own, each with its reason.
  They are fed after what the input's type lists, once, in that component's check alone, the
  other inputs fed as usual, and a difference found there names the case and its reason. No
  other component is fed them, and one stating none is checked as before. So the type's list
  keeps what the type's contract needs, and nobody pays for a case only another needs.
- **◇** Which case of a list a frame feeds follows from the seed, the frame and the list, never
  from how much a check runs, so a case appended changes only the places that come to give it.
  A list, a type's or a component's own, holds no more cases than a check has places for (its
  seeds times its frames): a longer one, some case of which no check would meet, is refused,
  with the advice to state on a component what that component alone needs.
- **◇** A type made from other types' values (a ray query, a field of hits) lists generators
  too, reading other generators' values: the function of a reference of a node type giving it,
  or, where the type is read where no reference has code (an open type on a GPU), the simplest
  technique's. The function stands in the type's directory and the component of that node type
  declares it from there, so that component's known answers or check vouch for the generator.
  A type lists the fewest that together meet its corner cases and optional functions. But for a
  component's own cases in its own check, nothing else feeds a check: a part added to the library feeds none until a type lists it. A type
  read by some input and listing no generator is refused by name with the library's metadata
  (proposal, 2026-12-23).
- A component whose loss is rounding states, per device, the largest difference it was seen
  at, in rounding steps (proposal accepted by the owner, 2026-12-07); a score beyond it, or on
  a device with no bound stated, is said beside the score and fails nothing: tests measure
  (owner, 2026-12-23). The bound is a statement of precision and no line of failure, which
  would be an artificial one; whether a result is out of all proportion is for the developer
  to look at and judge (owner, 2026-12-25).
- Where a component's precision depends on a value it is given (a setting or an input that
  chooses the precision), it states its precision for each such value, so that what to expect
  of a node is known for the situation it stands in (owner, 2026-12-25).
- A component's rounding bound is its own loss given equal inputs, as its component check
  measures it (owner, 2026-12-10, 2026-12-13). **◇** No rule says how bounds combine: a
  component may enlarge what it is fed (a point light's inverse-square term enlarges the hit
  point's rounding without limit at grazing incidence), so no stated number bounds a whole
  structure's distance from the f64 truth.
- A check is its name: the component, its reference, the API and device it runs on, and its
  setting; what fed it is not recorded. Its inputs are a sequence derived deterministically
  from that name and the node type's declared inputs (or stated by the type), so the
  generators and procedures are the same for a given name, and adding, changing or removing a
  generator renames no check and adds none (owner, 2026-12-23).
- A reference may state, beside the contract a component is held to (its own steps, each
  rounded as the component's arithmetic rounds), the truth it approximates (the same worked
  without that rounding); the component's record also says the largest distance from the
  truth, which never fails a check (owner, 2026-12-10); one grown is said, as any score worse
  than its record is (owner, 2026-12-23).
- Techniques of antialiasing share one aim, so they are measured against one standard:
  supersampling, brought to the pixels by a good resampler. No algorithm of antialiasing is
  itself a standard (owner, 2026-12-26). **◇** A technique's own exact form still shows that its
  code does what it says; the standard is a measurement beside it.
- **◇** A function run once a frame may state that the state it writes only chooses among
  samplings the checks hold equally good (a frame counter choosing a jitter, or the phase of a
  checkerboard): losing an update of it samples a frame otherwise, not worse, so no check
  demands that losing one lower a score. The statement is no free pass: the check runs the
  technique with that state at several values and requires their scores to agree within a
  spread the function states.
- A technique that needs time to settle states so in its metadata. Its score is then also a short
  list: the mean of the scores of the frames in each range between powers of two (frame 1; 2;
  3 to 4; 5 to 8; and so on), each over that range's frames, eight ranges at most and so at most
  128 frames. It is coarse on purpose and shows how long settling takes; it is a measurement,
  never a pass or a fail (owner, 2026-12-26).
  - **◇** This is a run of its own beside the ordinary check, which stays as it is. Frame 1 is fed
    its generators' first values; from frame 2 on the view, the world and every other input stand
    still at what the generators give at their next seed (one may give the same value every
    frame), while the frame's number goes on, so there is something to settle
    from and what changes after is the technique's own doing. An input that is the technique's own
    output of the frame before is given that output by a late edge, and the reference's input the
    reference's own. Which input that is follows from what the ports state: one that says what it
    starts as where no frame came before, and that its node type does not call another input's
    value of before, takes the one output of its type.
  - **◇** Each frame is compared twice: with what the reference gives in the same frame, which
    finds a fault that comes late, and with what it gives in the last frame, the settled result,
    which shows how far there is still to go. Where the reference itself still changes, some frame
    of each of its last two ranges differing from its last, the record says so.
  - **◇** It runs only at the default knobs and at the first place of each API, so the work grows
    by one run per API for a technique stating it, never per setting.
  - **◇** The record holds it on one line per output, by the measure of the ordinary record: of each
    comparison a list for the share of elements differing and one for the largest of each kind of
    difference counted in steps, each of at most eight numbers; beside each list its worst frame,
    which the mean over many frames would hide (against the settled result from frame 2 on).
- **◇** A contract that leaves freedom (any box holding every cell, a set of faces in any order
  with hidden ones allowed) is judged by what it shows, so the freedoms allowed score fully.
  Likewise a component that gives the same result as another is accepted in its place as an
  alias, for consistency (owner, 2026-11-28).
- A technique states, as a fact, the region of inputs it accepts (a column march exact only
  for level cameras); generators sample inside it and the score names the region. A knob may
  declare its distinct modes, and the check tries each (owner, 2026-11-30), or the reference
  follows the technique's mode: it declares a knob of the same name with those modes and
  computes each (owner, 2026-12-08).
  - A node type, or one value of its subtype, may state a relation between its inputs' sizes
    that its techniques accept (a field at an integer multiple n of the view in each axis, n
    up to a bound it states); the check feeds each multiple by providers sized from one shared
    view, and the score names the multiple (owner, 2026-12-10).
  - **◇** A knob may declare its meaningful range, the lowest and highest value worth
    setting; it is not a clamp: a value outside it is still accepted and nothing is clamped.
  - Every setting of a technique is compared with its reference at the same setting, within
    a bounded test time (owner, 2026-12-10). **◇** The settings checked are those the knob's
    own declaration gives: each of its modes, and for a knob of numbers, each end of
    its declared range that is not its default, the reference fed the same value where it
    declares the knob under the same name (one the technique alone has says how it works, so
    its reference stays as it is). Knobs are varied one at a time from the
    defaults, a knob's modes alike (each mode alone, every other knob at its default) and a
    feature left out alone, never as a product: a component gains at most two settings per
    such knob, one per other mode, one per feature. **◇** Each end is judged against the loss the
    component states alone (exact where it states none; no wrong element where it states
    rounding, a difference beyond its bound said and failing nothing; any score where it is
    lossy by design), its reference at that value (owner, 2026-12-22). The records
    are a measured mapping from the accuracy demanded of a component to the error it gives,
    so that choosing an accuracy picks by itself the setting giving that error margin; the
    settings showing how the error depends on a knob are recorded, its range's ends at least
    (owner, 2026-12-23). No value inside a range is special (owner, 2026-12-13): a knob has no on/off
    value of its own, and a setting at which a technique does nothing (`grow` 0) is a value
    like any other, the compiler taking the settings as they are and removing whatever they
    leave without effect. On/off exists only as a truly boolean knob, where it is the knob's
    whole content. **◇** A setting leaving out a feature is judged as a
    knob's end is: an output giving its input back is no failure there, the reference at the
    same setting judging it (derived, 2026-12-12; owner, 2026-12-13).
  - **◇** What was not tried does not count as right: a check in which an output equals the
    input it was compared with everywhere is refused, since the technique did nothing there
    (apart from the settings above, and from a reference checked against itself, whose type's
    ideal may be its input), and so is a declared feature that no input reads, since it
    could never be on.
  - **◇** A part of an output that the component's code tests is withheld alone, together with
    the parts of that output that need it (asking one asks them again), from every way the
    check runs; everything that remains (of the node, its reference and what feeds them) must
    equal bit for bit what the same way gives with every part asked. No score or record is
    kept per part withheld, so the work grows with the parts, never with their subsets. The
    reference's ranked alternative answers past rank 0 are excepted: each is new against
    those before it in every word, so they depend on what is asked (owner, 2026-12-22).
  - A region may take a number from a knob of the node stating it (a tolerance): it names the
    knob, and the test of membership and the generator staying inside receive the knob's
    value, so the region follows the variant; the number written in the node is only the
    knob's default (owner, 2026-12-02).
