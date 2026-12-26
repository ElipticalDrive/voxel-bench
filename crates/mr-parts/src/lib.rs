//! The library of parts: components (`components/<name>/`), edge types (`edges/<name>/`) and
//! APIs (`apis/<name>/`), each in its own directory and found by `build.rs`. Code outside a
//! part's directory never names it; only the components using an edge type name that type,
//! and components and edge types name the APIs they have code for.

// A program's text names the library as `mr_parts`, built in as through a host.
extern crate self as mr_parts;

include!(concat!(env!("OUT_DIR"), "/parts.rs"));
include!(concat!(env!("OUT_DIR"), "/code.rs"));

// What the build derives of the parts' code, tested as the crate's own, and derived of a
// renderer's source as its host's build does ([`host::derived`]).
#[allow(dead_code)]
#[path = "../build/code.rs"]
mod build_code;

/// The far value ("infinity"): farther than any distance a ray reaches and greater than any
/// value compared with it, yet finite, so arithmetic on it stays defined. Every WGSL shader
/// holds it as `FAR` (the wgsl API's prelude), made from the same literal ([`far!`]).
pub(crate) const FAR: f32 = crate::far!();

/// [`FAR`]'s literal, for text assembled at compile time (`concat!`), as the WGSL prelude is.
#[macro_export]
macro_rules! far {
    () => {
        3.0e38
    };
}

/// A renderer written as a Rust program (`programs/<name>.rs`), built into the library.
#[derive(Clone, Copy)]
pub struct Written {
    /// Its file's name, without the extension.
    pub name: &'static str,
    /// Its file's text, as built in.
    pub text: &'static str,
    /// Builds its structure in the one given.
    pub program: fn(&mr_core::Structure),
}

impl Written {
    /// The structure it builds.
    pub fn built(&self) -> Result<mr_core::BuiltStructure, String> {
        self.assembled().map(|a| a.structure)
    }

    /// What it builds, ready to compile ([`assembled`]); the components it defines running its
    /// file's code, as the build derived it ([`mr_core::far::Code`]).
    pub fn assembled(&self) -> Result<mr_core::structure::Assembled, String> {
        let mut a = assembled(self.program)?;
        let runs = PROGRAMS_RUN.iter().find(|(n, _)| *n == self.name).map_or(&[][..], |(_, r)| *r);
        // A program defining no component leaves the library's code as it is, shared.
        if !a.own.is_empty() {
            let code = a.library.code_mut();
            let runs: Vec<String> = runs.iter().map(|r| r.to_string()).collect();
            a.own.iter().for_each(|own| code.runs.push((own.clone(), runs.clone())));
        }
        Ok(a)
    }

    /// What it builds with `settings` applied ([`set`]), ready to compile.
    pub fn assembled_with(&self, settings: &mr_core::structure::Settings) -> Result<mr_core::structure::Assembled, String> {
        let mut made = self.assembled().map_err(|e| format!("{}: {e}", self.name))?;
        set(&mut made, settings).map_err(|e| format!("{}: {e}", self.name))?;
        Ok(made)
    }

    /// The structure it builds with `settings` applied ([`set`]).
    pub fn built_with(&self, settings: &mr_core::structure::Settings) -> Result<mr_core::BuiltStructure, String> {
        self.assembled_with(settings).map(|a| a.structure)
    }

    /// What its head comment says it is.
    pub fn description(&self) -> String {
        head_comment(self.text)
    }

    /// Its text as written anew from the structure it builds ([`mr_core::structure::written`]),
    /// under its head comment.
    pub fn rewritten(&self) -> Result<String, String> {
        let library = library();
        mr_core::structure::written(&self.built()?, &self.description(), |component| typed(&library, component))
    }
}

/// What the head comment of the program's source `text` (its `//!` lines) says, without its marks.
pub fn head_comment(text: &str) -> String {
    let lines = text.lines().map_while(|l| l.strip_prefix("//!"));
    lines.map(|l| l.strip_prefix(' ').unwrap_or(l)).collect::<Vec<_>>().join("\n")
}

/// The component `component` of `library` as the Rust value a program places ([`parts`]), where it
/// is one.
pub fn typed(library: &mr_core::Library, component: &str) -> Option<mr_core::structure::Typed> {
    let (_, value) = PLACED.iter().find(|(n, _)| *n == component)?;
    let (_, ty) = mr_core::meta::type_of(library, &library.component(component)?)?;
    Some(mr_core::structure::Typed {
        path: format!("mr_parts::parts::{value}"),
        inputs: ty.inputs.iter().map(|i| i.name).collect(),
        outputs: ty.outputs.iter().map(|o| o.name).collect(),
    })
}

/// What `program` builds, ready to compile ([`mr_core::Structure::assembled`]): its structure, and
/// the library with the components it defines added, as a program built in this process and one
/// built through its host ([`host`]) are compiled.
pub fn assembled(program: impl FnOnce(&mr_core::Structure)) -> Result<mr_core::structure::Assembled, String> {
    let s = mr_core::Structure::default();
    program(&s);
    s.assembled(library())
}

/// `settings` applied to the structure `made` ([`mr_core::structure::Settings::apply`]), the
/// settings of an input node a world feeds left to the world ([`feed::fed_inputs`]): the one
/// place a program's named settings are applied, for a shipped program and a host's alike,
/// before anything is compiled or derived from it.
pub fn set(made: &mut mr_core::structure::Assembled, settings: &mr_core::structure::Settings) -> Result<(), String> {
    if settings.is_empty() {
        return Ok(());
    }
    let fed = feed::fed_inputs(&inputs_of(&made.structure));
    let fed: Vec<&str> = fed.iter().map(String::as_str).collect();
    settings.apply(&mut made.structure, &made.library, &fed)
}

/// The renderer of [`programs`] named `name`.
pub fn program(name: &str) -> Option<Written> {
    programs().into_iter().find(|p| p.name == name)
}

/// The shipped program whose own file `at` is (this crate's `programs/NAME.rs`), by its path
/// alone: nothing is read.
pub fn program_file(at: impl AsRef<std::path::Path>) -> Option<Written> {
    let full = |p: &std::path::Path| p.canonicalize().ok();
    let at = full(at.as_ref())?;
    let own = |p: &Written| full(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("programs").join(format!("{}.rs", p.name)));
    programs().into_iter().find(|p| own(p) == Some(at.clone()))
}

/// The renderer at `at`: the name of one of [`programs`], or the path of its own file
/// (`programs/<name>.rs`) holding the text built in; `None` where that is a file of anything
/// else, a renderer's source not built in among them (built through its host: [`host`]), a copy
/// of a shipped one elsewhere too: that is its own.
pub fn program_at(at: impl AsRef<std::path::Path>) -> Result<Option<Written>, String> {
    let at = at.as_ref();
    if let Some(p) = at.to_str().and_then(program) {
        return Ok(Some(p));
    }
    if at.extension().is_none_or(|x| x != "rs") {
        return Ok(None);
    }
    let text = std::fs::read_to_string(at).map_err(|e| e.to_string())?;
    let full = |p: &std::path::Path| p.canonicalize().ok();
    let own = |p: &Written| full(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("programs").join(format!("{}.rs", p.name)));
    let built = programs().into_iter().find(|p| p.text == text && own(p).is_some_and(|o| full(at) == Some(o)));
    Ok(built)
}

/// A way to steer values of one stored type as a viewpoint (an eye and a point looked at), as
/// a fly window does; edge types offer them (`viewpoints()` in their `mod.rs`), found by type.
#[derive(Clone, Copy)]
pub struct Viewpoint {
    pub ty: std::any::TypeId,
    /// The type's fields (`mr_core::Field`) holding the eye's x y z, then the target's.
    pub fields: [&'static str; 6],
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
    /// The type's fields (`mr_core::Field`) holding the width and the height.
    pub fields: [&'static str; 2],
}

/// A way a stored type holds the frame's number (which frame this one is, counted from the
/// first, 1) as a part given on demand: set from outside with its value once a frame, where the
/// value holds the part ([`frames`]); edge types offer them (`frame_numbers()` in their
/// `mod.rs`), found by type.
#[derive(Clone, Copy)]
pub struct FrameNumber {
    pub ty: std::any::TypeId,
    /// The part of the type holding it.
    pub part: &'static str,
    /// The field (`mr_core::Field`) holding it where the value holds the part.
    pub field: &'static str,
}

/// A world the program feeds input nodes with, value by value, as the program around a structure
/// does (a structure makes no world of its own): one value of one type (its changes, how it ideally
/// looks), all from one set of settings, given as its members' values. Each is a part under
/// `worlds/` (`pub fn world()` in its `mod.rs`), found by the members it feeds.
#[derive(Clone)]
pub struct World {
    pub doc: &'static str,
    /// Its settings, declared as any knob is.
    pub settings: &'static [mr_core::KnobDecl],
    /// The type its value is of: its members' names and types, to any depth.
    pub port: fn(&'static str) -> mr_core::Port,
    /// Its value as its members' values: the feed of the member at path `PART.PART` (as
    /// [`mr_core::members`] names a member of a member), `None` where it holds none.
    pub feed: feed::Member,
    /// The paths of its members that only repeat another by a rule (pictures made from the
    /// materials' colours): given where they are asked for, they use no feature.
    pub repeats: &'static [&'static str],
    /// Its settings for a test running it whole at a small size (name, value; the others at
    /// their defaults): stated by the world, empty where its defaults are small already.
    pub small: &'static [(&'static str, f64)],
}

impl World {
    /// Its settings' values where nothing is said.
    pub fn defaults(&self) -> Vec<f64> {
        self.settings.iter().map(|s| s.default_value()).collect()
    }

    /// The members of its value it feeds, to any depth: path, the member's port, its feed.
    pub fn members(&self) -> Vec<(String, mr_core::Port, NewFeed)> {
        let (mut out, mut todo) = (vec![], vec![(String::new(), (self.port)(""))]);
        while let Some((path, port)) = todo.pop() {
            match port.parts.as_ref().filter(|p| p.members).map(|p| p.parts) {
                Some(parts) => {
                    for (k, part) in parts.iter().enumerate().rev() {
                        let at = if path.is_empty() { part.name.to_string() } else { format!("{path}.{}", part.name) };
                        todo.push((at, port.member(k)));
                    }
                }
                None => out.extend((self.feed)(&path).map(|new| (path, port, new))),
            }
        }
        out
    }

    /// The features its value uses at the settings `set` (name, value; the others at their
    /// defaults, a name it has not ignored), derived from what its first value holds: each
    /// member's, by the type's own say ([`uses`]), but for one only repeating another
    /// ([`World::repeats`](field@World::repeats)). The view's request defaults to them
    /// ([`Feeder::asked`]).
    pub fn features(&self, set: &[(&str, f64)]) -> std::collections::BTreeSet<&'static str> {
        let mut values = self.defaults();
        for (name, value) in set {
            self.settings.iter().position(|s| s.name == *name).into_iter().for_each(|i| values[i] = self.settings[i].rounded(*value));
        }
        self.features_at(&values)
    }

    /// [`World::features`] at the values `values` of its settings, in their order.
    pub(crate) fn features_at(&self, values: &[f64]) -> std::collections::BTreeSet<&'static str> {
        let all = uses();
        let mut out = std::collections::BTreeSet::new();
        for (_, port, new) in self.members().into_iter().filter(|m| !self.repeats.contains(&m.0.as_str())) {
            let says: Vec<&Uses> = all.iter().filter(|u| u.ty == port.ty).collect();
            if says.is_empty() {
                continue;
            }
            let words = new(values)();
            says.iter().for_each(|u| out.extend((u.features)(&words)));
        }
        out
    }

    /// The feed of its member of type `ty` (the first, by [`World::members`]' order).
    pub fn member_of(&self, ty: std::any::TypeId) -> Option<NewFeed> {
        self.members().into_iter().find(|m| m.1.ty == ty).map(|m| m.2)
    }
}

/// What of the worlds `all` (name, world) is refused, each in plain words: one declaring two
/// settings of one name ([`mr_core::model::declared_twice`]).
pub fn refused_worlds(all: &[(&'static str, World)]) -> Vec<String> {
    all.iter().filter_map(|(name, w)| mr_core::model::declared_twice(&format!("world `{name}`"), w.settings)).collect()
}

/// What is warned of the library `lib` and the worlds `all` (name, world), none of it refused:
/// what the core warns of a library ([`mr_core::meta::warned`]), and of the worlds' settings the
/// same. Said where a library is read: by the command line as it starts, by the editor in its log.
pub fn warned(lib: &mr_core::Library, all: &[(&'static str, World)]) -> Vec<String> {
    let worlds = all.iter().flat_map(|(name, w)| mr_core::model::unstated(&format!("world `{name}`"), w.settings));
    mr_core::meta::warned(lib).into_iter().chain(worlds).collect()
}

/// A world's feed of one member, made from its settings' values.
pub type NewFeed = fn(&[f64]) -> Feed;

/// A world's values one by one, each in its stored form.
pub type Feed = Box<dyn FnMut() -> Vec<u32> + Send>;

/// The input nodes of `structure` as a program of it has them: name and type, an input of a type of
/// members standing as its members held (`NAME.PART`, [`mr_core::members`]). A structure the parts
/// are not traced in (it does not compile) has them as written.
pub fn inputs_of(structure: &mr_core::BuiltStructure) -> Vec<(String, String)> {
    let traced = mr_core::members::as_compiled(structure, &library()).ok();
    traced.as_ref().map_or(structure, |t| &t.structure).inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect()
}

/// [`inputs_of`] with every feature an output supports and its views say nothing of asked for: the
/// inputs a world feeds before it is known what to ask for ([`Feeder::asked`]), one read only for
/// a feature among them. Where the parts are not traced so, those of `structure` itself.
pub fn inputs_asking(structure: &mr_core::BuiltStructure) -> Vec<(String, String)> {
    let Ok((_, outputs)) = mr_core::features::apply(structure, &library()) else { return inputs_of(structure) };
    let supported = |f: &str| outputs.iter().any(|o| o.supported.contains(&f));
    inputs_with(structure, |i, f| supported(f) && !i.fields.iter().any(|g| g.0 == f))
}

/// [`inputs_of`] with every feature its views state switchable ([`mr_core::compile::SWITCHABLE`])
/// asked for: the inputs any program it is switched to has. One only another combination has takes
/// its values all the same, held for when a switch brings it ([`mr_core::Program::set_input`]).
pub fn inputs_switched(structure: &mr_core::BuiltStructure) -> Vec<(String, String)> {
    let said = |f: &(String, f64), feature: &str| f.1 == 1.0 && f.0.strip_prefix(mr_core::compile::SWITCHABLE) == Some(feature);
    inputs_with(structure, |i, f| i.fields.iter().any(|g| said(g, f)))
}

/// [`inputs_of`] with every feature `asked` names of an input node asked for; those of `structure`
/// itself where the parts are not traced so.
fn inputs_with(structure: &mr_core::BuiltStructure, asked: impl Fn(&mr_core::structure::InputSpec, &str) -> bool) -> Vec<(String, String)> {
    let (lib, mut all) = (library(), structure.clone());
    for i in &mut all.inputs {
        let parts = mr_core::input::stored_type(&lib, &i.ty).ok().and_then(|p| p.parts);
        for &f in parts.map_or(&[][..], |p| p.stated) {
            if asked(i, f) {
                i.fields.retain(|g| g.0 != f);
                i.fields.push((f.into(), 1.0));
            }
        }
    }
    let traced = mr_core::members::as_compiled(&all, &lib).is_ok();
    inputs_of(if traced { &all } else { structure })
}

/// What input node `name` of `structure`, as written, holds (its type and the parts of it its
/// readers read, as a program compiled of the structure holds), and the port of that element: a
/// value set at it whole is of that. A structure the parts are not traced in (it does not compile)
/// holds none. A structure as compiled says it of itself ([`mr_core::members::AsCompiled::input_held`]);
/// an input of a type of members stands there as its members, so asked by its written name it is
/// refused, naming them (each is asked by its name, as [`inputs_of`] gives it).
pub fn input_held(structure: &mr_core::BuiltStructure, lib: &mr_core::Library, name: &str) -> Result<(mr_core::InputElement, mr_core::Port), String> {
    if let Ok(traced) = mr_core::members::as_compiled(structure, lib) {
        return traced.input_held(name);
    }
    let spec = structure.inputs.iter().find(|i| i.name == name).ok_or(format!("no input node `{name}`"))?;
    let port = mr_core::input::stored_type(lib, &spec.ty)?;
    Ok((mr_core::InputElement::given(&spec.ty, &port, 0), port.holding(0)))
}

/// The input nodes among `inputs` (name, type as [`mr_core::Port::category_name`] names it) whose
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
/// in those fields, the rest of its value kept (from the next frame).
pub fn set_size(program: &mut mr_core::Program, [w, h]: [u32; 2]) -> Result<(), String> {
    for (name, d) in dimensioned(&program.inputs()) {
        program.set_input_field(&name, d.fields[0], w as f64)?;
        program.set_input_field(&name, d.fields[1], h as f64)?;
    }
    Ok(())
}

/// The words of every input node of `structure` whose type offers [`Dimensions`]: its value in the
/// structure with the frame's size `[w, h]` set, as a renderer takes inputs whole.
pub fn sized(structure: &mr_core::BuiltStructure, size: [u32; 2]) -> Result<Vec<mr_core::InputValue>, String> {
    let lib = library();
    let mut out = vec![];
    for (name, d) in dimensioned(&inputs_of(structure)) {
        let spec = structure.inputs.iter().find(|i| i.name == name).expect("an input of the structure");
        let (element, port) = input_held(structure, &lib, &name)?;
        let words = mr_core::input::with_fields(&port, None, &spec.fields)?;
        out.push((name, element, mr_core::input::with_fields(&port, words, &d.set(size))?.expect("fields given")));
    }
    Ok(out)
}

impl Dimensions {
    /// The fields to set for a width and height.
    pub fn set(&self, [w, h]: [u32; 2]) -> Vec<(String, f64)> {
        vec![(self.fields[0].into(), w as f64), (self.fields[1].into(), h as f64)]
    }
}

impl Viewpoint {
    /// The fields to set for an eye looking at a target.
    pub fn set(&self, eye: [f64; 3], target: [f64; 3]) -> Vec<(String, f64)> {
        self.fields.iter().zip(eye.iter().chain(&target)).map(|(f, v)| (f.to_string(), *v)).collect()
    }
}

/// The outputs an observer shows, as images, by name (`extent` as in [`show`]).
pub fn images(outputs: &[mr_core::compile::Output], extent: Option<[u32; 2]>) -> Vec<(String, image::Image)> {
    outputs.iter().filter_map(|o| Some((o.name.clone(), show(o, extent)?))).collect()
}

pub(crate) mod bands;
pub mod box_tree;
pub(crate) mod called;
pub mod kd_tree;
pub mod chain;
pub mod cone;
pub mod spot;
pub(crate) mod directions;
pub mod display;
pub mod divide;
pub mod mean;
pub mod narrowing;
pub mod edits;
pub mod feed;
pub(crate) mod featured;
pub mod flown;
pub mod folding;
pub mod grid;
pub mod list;
pub mod host;
pub mod frames;
pub mod image;
pub(crate) mod indirect;
pub mod blend;
pub mod double;
pub mod paced;
pub mod paint;
pub(crate) mod picked;
pub(crate) mod real;
pub mod probe;
pub mod tree_mesh;
pub mod random;
#[cfg(test)]
pub(crate) mod same_bits;
mod setting;
pub mod side;
pub(crate) mod sides;
pub mod sink;
pub(crate) mod sphere;
pub mod through;

pub use feed::{Asked, Fed, Feeder, Supplier};

/// A way a stored type says which features a value of it uses, given in its stored form (a
/// list of media holding one: media); edge types offer them (`uses()` in their `mod.rs`),
/// found by type. What a world uses follows from its members' values ([`World::features`]).
#[derive(Clone, Copy)]
pub struct Uses {
    pub ty: std::any::TypeId,
    pub features: fn(words: &[u32]) -> Vec<&'static str>,
}

/// A way a stored type whose values are changes ([`mr_core::Port::changes`]) says what lies
/// between two of its values, in their stored form: the changes making what `to` makes of
/// nothing out of what `from` makes of nothing. An element alike in both is left out, and one
/// `to` has not is taken away. Edge types offer them (`between()` in their `mod.rs`), found by type. Every
/// such type a world feeds has one: the feeder says by it what is held now ([`Feeder`]).
#[derive(Clone, Copy)]
pub struct Between {
    pub ty: std::any::TypeId,
    pub changes: fn(from: &[u32], to: &[u32]) -> Vec<u32>,
}

/// A way to show values of one stored type: what is seen of one, given in its stored form with
/// the extent of the grid it was written over; edge types offer them (`observers()` in their
/// `mod.rs`), found by type. `None`: the words do not fill that grid.
#[derive(Clone, Copy)]
pub struct Observer {
    pub ty: std::any::TypeId,
    pub seen: for<'a> fn(words: &'a [u32], extent: [u32; 2]) -> Option<image::Seen<'a>>,
    /// The colour of one element in the languages of APIs, each by the API's name, for pictures made
    /// on a device ([`paint`]): the function `shown` of where its first word stands among the value's
    /// `words`, giving red, green and blue in linear light as `seen` does.
    pub code: &'static [(&'static str, &'static str)],
}

impl Observer {
    /// Its code for the API `api`, if it has one.
    pub fn code_for(&self, api: &str) -> Option<&'static str> {
        self.code.iter().find(|c| c.0 == api).map(|c| c.1)
    }
}

/// How many words an element of stored type `ty` holding the parts `parts` has, and the observer
/// showing it, if an edge type offers one.
pub(crate) fn observed(ty: &str, parts: &[String]) -> Option<(usize, Observer)> {
    let port = mr_core::input::stored_type(&library(), ty).ok()?.holding_parts(parts)?;
    let observer = observers().into_iter().find(|o| o.ty == port.ty)?;
    Some((port.stored?.words, observer))
}

/// What is seen of an output of a frame, for any display ([`image::Seen::on`]), if an edge type's
/// observer shows its type and its writer wrote it over a grid (else `extent`, when given, is
/// taken as that grid).
pub fn seen(output: &mr_core::compile::Output, extent: Option<[u32; 2]>) -> Option<image::Seen<'_>> {
    let (_, observer) = observed(&output.ty, &output.parts)?;
    (observer.seen)(&output.words, output.extent.or(extent)?)
}

/// What is [`seen`] of an output, as an image for the program's SDR display and for files.
pub fn show(output: &mr_core::compile::Output, extent: Option<[u32; 2]>) -> Option<image::Image> {
    seen(output, extent).map(image::Seen::image)
}

/// Whether an observer shows values of stored type `ty` (named as [`mr_core::Port::category_name`]
/// names it).
pub fn shown(ty: &str) -> bool {
    mr_core::input::stored_type(&library(), ty).is_ok_and(|p| observers().iter().any(|o| o.ty == p.ty))
}

#[cfg(feature = "planted")]
#[doc(hidden)]
pub mod planted;
