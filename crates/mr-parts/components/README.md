One directory per component, named by the component (lower snake case), holding a `mod.rs`
and the component's other files. Nothing outside the directory names the component.

`mod.rs` has `pub fn component() -> mr_core::Component`: the component's ports, knobs and, per
function, the facts it states; and its dynamic form (`mr_core::DynNode`).

`scripts/check.py one NAME` checks the component alone as the whole run checks each (known
answers, the check against its reference, its scores printed and guarded): seconds, warm.
