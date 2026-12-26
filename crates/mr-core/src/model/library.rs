//! The library: the parts the system may use, and the makers of their declarations.
use super::*;

/// Gives a component's declaration.
pub type MakeComponent = std::sync::Arc<dyn Fn() -> Component + Send + Sync>;

/// `f` held as a [`MakeComponent`].
pub fn component_maker(f: impl Fn() -> Component + Send + Sync + 'static) -> MakeComponent {
    std::sync::Arc::new(f)
}

/// `f` held as a [`MakeComponent`], its component of the node type whose placed node is `T`
/// ([`NodeType::is`](field@NodeType::is)).
pub fn component_of<T: Any>(f: impl Fn() -> Component + Send + Sync + 'static) -> MakeComponent {
    component_maker(move || Component { is: Some(TypeId::of::<T>()), ..f() })
}

/// Gives a component's hand-checked cases ([`Component::known`]).
pub type MakeKnown = std::sync::Arc<dyn Fn() -> Vec<crate::known::Known> + Send + Sync>;

/// `f` held as a [`MakeKnown`].
pub fn known_maker(f: impl Fn() -> Vec<crate::known::Known> + Send + Sync + 'static) -> MakeKnown {
    std::sync::Arc::new(f)
}

/// Makes a node in the dynamic form from its knobs ([`Component::new`]).
pub type MakeNode = std::sync::Arc<dyn Fn(&Knobs) -> Box<dyn DynNode> + Send + Sync>;

/// `f` held as a [`MakeNode`].
pub fn node_maker(f: impl Fn(&Knobs) -> Box<dyn DynNode> + Send + Sync + 'static) -> MakeNode {
    std::sync::Arc::new(f)
}

/// The parts the system may use: components, node types and APIs by name. The lists change
/// only through [`Library::components_mut`], [`Library::types_mut`] and [`Library::apis_mut`],
/// each drawing a new [`Library::identity`].
pub struct Library {
    /// The components by name; each makes its declaration.
    components: Vec<(&'static str, MakeComponent)>,
    /// The node types by name ([`NodeType`]).
    types: Vec<(&'static str, MakeNodeType)>,
    /// The APIs by name, as their parts declare them.
    apis: Vec<(&'static str, crate::ApiDecl)>,
    /// The number drawn when the lists above were made or last changed ([`Library::identity`]).
    identity: u64,
    /// Every declaration made once, kept while the library keeps the identity it was made at
    /// ([`Library::made`]).
    pub(crate) made: std::sync::Mutex<Option<std::sync::Arc<crate::meta::Made>>>,
    /// Each component's declaration as made, with the function it was made by: handed out
    /// while the library lists that function under that name ([`Library::component`]).
    pub(crate) declared:
        std::sync::Mutex<Vec<(&'static str, MakeComponent, std::sync::Arc<Component>)>>,
    /// How many declarations this library has made so far ([`Library::components_made`]).
    pub(crate) made_count: std::sync::atomic::AtomicUsize,
    /// What the code of its parts is, as the build derived it ([`Library::code`]): shared with
    /// its copies until one changes it.
    code: std::sync::Arc<crate::far::Code>,
}

/// A copy keeps the identity (its lists are the same) and with it every declaration made so
/// far, each shared, not made again: a program compiled anew from a running one compiles with a
/// copy of its library, and makes no declaration the first compile made (a function gives the
/// same declaration each time while it is listed under the same name).
impl Clone for Library {
    fn clone(&self) -> Library {
        let mut copy = Library::new(self.components.clone(), self.types.clone(), self.apis.clone());
        copy.identity = self.identity;
        copy.code = self.code.clone();
        copy.made = self.made.lock().unwrap_or_else(|e| e.into_inner()).clone().into();
        copy.declared = self.declared.lock().unwrap_or_else(|e| e.into_inner()).clone().into();
        copy
    }
}

/// A number no library has had yet in this process.
fn new_identity() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Library {
    /// The library of these parts.
    pub fn new(components: Vec<(&'static str, MakeComponent)>, types: Vec<(&'static str, MakeNodeType)>, apis: Vec<(&'static str, crate::ApiDecl)>) -> Library {
        let identity = new_identity();
        let (made, declared, made_count) = Default::default();
        Library { components, types, apis, identity, made, declared, made_count, code: Default::default() }
    }

    /// It, its parts' code being `code` ([`Library::code`]).
    pub fn with_code(mut self, code: impl Into<std::sync::Arc<crate::far::Code>>) -> Library {
        self.code = code.into();
        self
    }

    /// What the code of its parts is, as the build derived it: what a far machine running them
    /// is held to ([`crate::far::identity`]). None known of a library made by hand.
    pub fn code(&self) -> &crate::far::Code {
        &self.code
    }

    /// Its parts' code to change in place (a program's own components added): which lists it
    /// has is not changed by it.
    pub fn code_mut(&mut self) -> &mut crate::far::Code {
        std::sync::Arc::make_mut(&mut self.code)
    }

    /// Which lists this library has: a number drawn process-wide when it was made and anew at
    /// each change of its lists; a copy keeps it. Two libraries of one identity list the same
    /// components, node types and APIs.
    pub fn identity(&self) -> u64 {
        self.identity
    }

    /// The components by name; each makes its declaration.
    pub fn components(&self) -> &[(&'static str, MakeComponent)] {
        &self.components
    }

    /// The node types by name ([`NodeType`]).
    pub fn types(&self) -> &[(&'static str, MakeNodeType)] {
        &self.types
    }

    /// The APIs by name, as their parts declare them.
    pub fn apis(&self) -> &[(&'static str, crate::ApiDecl)] {
        &self.apis
    }

    /// The components to change in place; the library draws a new identity.
    pub fn components_mut(&mut self) -> &mut Vec<(&'static str, MakeComponent)> {
        self.identity = new_identity();
        &mut self.components
    }

    /// The node types to change in place; the library draws a new identity.
    pub fn types_mut(&mut self) -> &mut Vec<(&'static str, MakeNodeType)> {
        self.identity = new_identity();
        &mut self.types
    }

    /// The APIs to change in place; the library draws a new identity.
    pub fn apis_mut(&mut self) -> &mut Vec<(&'static str, crate::ApiDecl)> {
        self.identity = new_identity();
        &mut self.apis
    }

    /// How many component declarations this library has made so far (a copy starts at zero:
    /// what it was copied with is not counted).
    pub fn components_made(&self) -> usize {
        self.made_count.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The declaration of component `name`, if the library has it: made once, kept while the
    /// library lists the same function under that name, made anew when it lists another.
    pub fn component(&self, name: &str) -> Option<Component> {
        self.components
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(n, f)| self.declaration(n, f))
    }

    /// The declaration `f` makes, listed as `name`: made once while it is listed so. The kept
    /// entry holds `f` itself, so no other function can come to share its address.
    pub(crate) fn declaration(&self, name: &'static str, f: &MakeComponent) -> Component {
        let lock = || self.declared.lock().unwrap_or_else(|e| e.into_inner());
        let kept = lock().iter().find(|(n, g, _)| *n == name && std::sync::Arc::ptr_eq(g, f)).map(|e| e.2.clone());
        if let Some(c) = kept {
            return (*c).clone();
        }
        // Made outside the lock: a maker may ask the library itself.
        self.made_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let c = f();
        let mut declared = lock();
        declared.retain(|(n, _, _)| *n != name);
        declared.push((name, f.clone(), std::sync::Arc::new(c.clone())));
        c
    }

    /// Whether a node of `decl` can be put in API `api`: every function it runs itself (all but
    /// its open functions) runs there ([`Component::runs_in`], the compiler's own decision), and
    /// unless native it gives code text there even when it runs none itself. Its open functions
    /// run where their callers do, so they are asked of the callers' place ([`Library::open_in`]).
    pub fn has_code(&self, decl: &Component, api: &str) -> bool {
        let Some((_, a)) = self.apis.iter().find(|(n, _)| *n == api) else { return false };
        (a.facts.native || decl.code(api).is_some()) && self.runs(decl, api, |f| f.domain != Domain::Open)
    }

    /// The knobs a node of `decl` has: its component's own, then those the system gives a node
    /// ([`NODE_KNOBS`]) it can have a use for: a component that runs a function itself in an API
    /// that is not native, whose calls the host submits.
    pub fn node_knobs(&self, decl: &Component) -> Vec<KnobDecl> {
        let submitted = decl.functions.iter().any(|f| f.domain != Domain::Open)
            && self.apis.iter().any(|(name, a)| !a.facts.native && self.has_code(decl, name));
        decl.knobs.iter().chain(if submitted { NODE_KNOBS } else { &[] }).copied().collect()
    }

    /// Whether every open function of `decl` runs in API `api` ([`Component::runs_in`]): then
    /// callers there may call them.
    pub(crate) fn open_in(&self, decl: &Component, api: &str) -> bool {
        self.runs(decl, api, |f| f.domain == Domain::Open)
    }

    /// Whether the library has API `api` and every function of `decl` that `which` holds runs
    /// in it.
    fn runs(&self, decl: &Component, api: &str, which: impl Fn(&FnDecl) -> bool) -> bool {
        let Some((name, api)) = self.apis.iter().find(|(n, _)| *n == api) else { return false };
        let native = api.facts.native;
        let mut asked = (0..decl.functions.len()).filter(|&f| which(&decl.functions[f]));
        asked.all(|f| decl.runs_in(f, name, native))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maker() -> MakeComponent {
        component_maker(|| unreachable!("no declaration is asked"))
    }

    #[test]
    fn every_change_draws_a_new_identity_and_a_read_or_a_copy_does_not() {
        let mut lib = Library::new(vec![("a", maker())], vec![], vec![]);
        let other = Library::new(vec![("a", maker())], vec![], vec![]);
        assert_ne!(lib.identity(), other.identity(), "each library its own number");
        let was = lib.identity();
        let _ = (lib.components().len(), lib.types().len(), lib.apis().len());
        let _ = lib.listed("a");
        assert_eq!(lib.identity(), was, "a read keeps it");
        assert_eq!(lib.clone().identity(), was, "a copy keeps it");
        let mut seen = vec![was];
        let mut changed = |lib: &Library, how: &str| {
            assert!(!seen.contains(&lib.identity()), "{how} draws a new identity");
            seen.push(lib.identity());
        };
        lib.components_mut().push(("b", maker()));
        changed(&lib, "components_mut");
        lib.types_mut().clear();
        changed(&lib, "types_mut");
        lib.apis_mut().clear();
        changed(&lib, "apis_mut");
    }
}
