//! The library of parts: components (`components/<name>/`), edge types (`edges/<name>/`) and
//! APIs (`apis/<name>/`), each in its own directory and found by `build.rs`. Code outside a
//! part's directory never names it; only the components using an edge type name that type,
//! and components and edge types name the APIs they have code for.

include!(concat!(env!("OUT_DIR"), "/parts.rs"));

/// A way to steer values of one stored type as a viewpoint (an eye and a point looked at), as
/// a fly window does; edge types offer them (`viewpoints()` in their `mod.rs`), found by type.
#[derive(Clone, Copy)]
pub struct Viewpoint {
    pub ty: std::any::TypeId,
    /// A value of the type, in its stored form, at this eye looking at this target.
    pub words: fn(eye: [f64; 3], target: [f64; 3]) -> Vec<u32>,
    /// The eye and target of a value in its stored form.
    pub of: fn(&[u32]) -> Look,
}

/// An eye and the point it looks at.
pub type Look = ([f64; 3], [f64; 3]);

/// A way to give values of one stored type as a width and height, as the command line (`WxH`)
/// and a window (its size) give a frame's size; edge types offer them (`dimensions()` in their
/// `mod.rs`), found by type.
#[derive(Clone, Copy)]
pub struct Dimensions {
    pub ty: std::any::TypeId,
    /// A value of the type, in its stored form, of this width and height.
    pub words: fn(w: u32, h: u32) -> Vec<u32>,
}

/// The input nodes among `inputs` (name, type as [`mr_core::input::type_name`] names it) whose
/// type an edge type offers [`Dimensions`] of, with them.
pub fn dimensioned(inputs: &[(String, String)]) -> Vec<(String, Dimensions)> {
    let lib = library();
    let all = dimensions();
    inputs
        .iter()
        .filter_map(|(name, ty)| {
            let port = mr_core::input::stored_type(&lib, ty).ok()?;
            all.iter().find(|d| d.ty == port.ty).map(|d| (name.clone(), *d))
        })
        .collect()
}

/// Gives every input node of `program` whose type offers [`Dimensions`] the frame's size `[w, h]`
/// (from the next frame).
pub fn set_size(program: &mut mr_core::Program, [w, h]: [u32; 2]) -> Result<(), String> {
    for (name, d) in dimensioned(&program.inputs()) {
        program.set_input(&name, (d.words)(w, h))?;
    }
    Ok(())
}

/// The outputs an observer shows, as images, by name (`extent` as in [`show`]).
pub fn images(outputs: &[mr_core::compile::Output], extent: Option<[u32; 2]>) -> Vec<(String, image::Image)> {
    outputs.iter().filter_map(|o| Some((o.name.clone(), show(o, extent)?))).collect()
}

pub mod image;

/// A way to show values of one stored type as an image, given in their stored form with the
/// extent of the grid they were written over; edge types offer them (`observers()` in their
/// `mod.rs`), found by type. `None`: the words do not fill that grid.
#[derive(Clone, Copy)]
pub struct Observer {
    pub ty: std::any::TypeId,
    pub image: fn(words: &[u32], extent: [u32; 2]) -> Option<image::Image>,
}

/// An output of a frame as an image, if an edge type's observer shows its type and its writer
/// wrote it over a grid (else `extent`, when given, is taken as that grid).
pub fn show(output: &mr_core::compile::Output, extent: Option<[u32; 2]>) -> Option<image::Image> {
    let port = mr_core::input::stored_type(&library(), &output.ty).ok()?;
    let observer = observers().into_iter().find(|o| o.ty == port.ty)?;
    (observer.image)(&output.words, output.extent.or(extent)?)
}

/// Whether an observer shows values of stored type `ty` (named as [`mr_core::input::type_name`]
/// names it).
pub fn shown(ty: &str) -> bool {
    mr_core::input::stored_type(&library(), ty).is_ok_and(|p| observers().iter().any(|o| o.ty == p.ty))
}

#[cfg(feature = "planted")]
#[doc(hidden)]
pub mod planted;
