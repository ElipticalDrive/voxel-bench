//! The frame's number, fed from outside with the values it belongs to: every input node whose
//! type holds it as a part ([`crate::FrameNumber`]) and whose readers read it is set the
//! number, once a frame. An input none of whose readers reads it holds no such part and is
//! left as it was, so its readers stay still as the frames go by. Inputs are found by type
//! and by what their value holds; none is named. Whoever feeds a program feeds the number
//! from here: a program by [`number`], values given whole by [`fields`]
//! ([`crate::flown::Given::numbered`]).
use mr_core::{InputElement, Port, Program};

/// The fields to set for the frame's number `n` (the first frame 1) in a value of `port`'s type
/// made of `element`: none where it holds no number.
pub fn fields(port: &Port, element: &InputElement, n: u32) -> Vec<(String, f64)> {
    let all = crate::frame_numbers();
    let held = all.iter().filter(|f| f.ty == port.ty && element.parts.iter().any(|p| p == f.part));
    held.map(|f| (f.field.to_string(), n as f64)).collect()
}

/// Sets the frame's number `n` (the first frame 1) at every input node of `program` whose
/// value holds it; those holding none are left as they were.
pub fn number(program: &mut Program, n: u32) -> Result<(), String> {
    let lib = crate::library();
    for (name, ty) in program.inputs() {
        let Ok(port) = mr_core::input::stored_type(&lib, &ty) else { continue };
        let Ok(element) = program.input_element(&name) else { continue };
        for (field, v) in fields(&port, element, n) {
            program.set_input_field(&name, &field, v)?;
        }
    }
    Ok(())
}
