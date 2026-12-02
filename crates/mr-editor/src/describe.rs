//! What the library declares, as the editor needs it.
use mr_core::Library;

/// The declared default of knob `knob` of `component`; `None`: it declares none of that name.
pub fn knob_default(lib: &Library, component: &str, knob: &str) -> Option<f64> {
    lib.component(component)?.knobs.iter().find(|k| k.name == knob).map(|k| k.default)
}
