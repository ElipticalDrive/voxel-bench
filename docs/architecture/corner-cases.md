### Corner cases

- A casting algorithm determines its own corner-case policy (a ray starting on a face shared
  by two cells, a ray starting exactly on a surface, at t = 0, a graze, a tie), and that policy
  dictates how it handles such situations. The reference emulates the policy of the technique it
  checks, so future techniques with other policies are each verified against their own. This is no
  change of architecture (owner, 2026-11-30).
  - The definition of a node type describes each corner case that can arise in it, with the
    list of its possible answers and whether it may be left free. It is not fixed for ever:
    a case is added when a technique brings it up. That only known cases are listed is a
    known limit (owner, 2026-12-25).
  - A technique states which answer it gives to each case, as a property of itself (per API
    where its implementations differ); it may offer a knob to give another. That sets the
    reference, so that both do the same work, and only then is a score fair (owner,
    2026-12-25). The reference says which cases of its type it covers and by which knob, whose
    modes are the answers; the check sets those knobs to what the technique states and
    compares. A case a technique does not state is checked under the reference's default
    and scores as measured (proposal accepted by the owner, 2026-12-01).
  - **◇** Each case is described in one place: adding one touches the node type, the
    references covering it and the techniques stating it. A case or an answer a component
    names that its type does not describe is refused.
  - A case no reference covers refuses no node: the node is marked as not fully tested, the
    case named, wherever its score or its description is shown. A score counts as official
    only where a reference exists that does the same work (owner, 2026-12-25). **◇** One a
    technique says nothing of marks it alike.
  - A policy may leave a case free ("any of the tied"): the reference then gives every
    answer the case allows, and a result that is one of them scores equal. The score names
    the cases left free; a technique that wants the case decided pays for it and states
    the decided mode (proposal accepted by the owner, 2026-12-01). The reference gives them
    by a rank, a knob it declares: with the case free it answers, of each element, the one
    of that rank among the distinct answers allowed. The check runs ranks 0, 1, 2, ... until
    one gives no answer that is new for any element; the union is the answers allowed. A
    reference with a case that can be left free declares its rank and the most answers it
    gives of an element, else it is refused naming its node type; one still giving new
    answers past that many is refused, saying so. It stays a node of the same type, its
    outputs no sets (owner, 2026-12-02).
  - The score stays a measurement here as everywhere, never pass or fail (owner, 2026-12-25): a
    technique giving another answer to a case than the one it states fails nothing. It is said
    beside its score, naming the case, as a score worse than its record is.
  - How a scatter's combine decides a tie is a fact of the API that implements the
    combine (the first value, or any), stated by the API; a component scattering through
    it inherits that for the case, and the check reads it from the API the component is
    placed on (proposal accepted by the owner, 2026-12-01).

