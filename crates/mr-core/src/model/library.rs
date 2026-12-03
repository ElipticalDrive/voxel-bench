//! The library: the parts the system may use, and the makers of their declarations.
use super::*;

/// Gives a component's declaration.
pub type MakeComponent = std::sync::Arc<dyn Fn() -> Component + Send + Sync>;

/// `f` held as a [`MakeComponent`].
pub fn component_maker(f: impl Fn() -> Component + Send + Sync + 'static) -> MakeComponent {
    std::sync::Arc::new(f)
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

/// The parts the system may use: components, node types and APIs by name.
pub struct Library {
    /// The components by name; each makes its declaration.
    pub components: Vec<(&'static str, MakeComponent)>,
    /// The node types by name ([`NodeType`]).
    pub types: Vec<(&'static str, MakeNodeType)>,
    /// The APIs by name, as their parts declare them.
    pub apis: Vec<(&'static str, crate::ApiDecl)>,
    /// Every declaration made once, kept while the lists above are what they were made from
    /// ([`Library::made`]).
    pub(crate) made: std::sync::Mutex<Option<std::sync::Arc<crate::meta::Made>>>,
    /// Each component's declaration as made, with the function it was made by: handed out
    /// while the library lists that function under that name ([`Library::component`]).
    pub(crate) declared: std::sync::Mutex<Vec<(&'static str, MakeComponent, Component)>>,
    /// How many declarations this library has made so far ([`Library::components_made`]).
    pub(crate) made_count: std::sync::atomic::AtomicUsize,
}

/// A copy makes its declarations anew when asked: what a component's function gives may have
/// changed since (a test planting one).
impl Clone for Library {
    fn clone(&self) -> Library {
        Library::new(self.components.clone(), self.types.clone(), self.apis.clone())
    }
}

impl Library {
    /// The library of these parts.
    pub fn new(components: Vec<(&'static str, MakeComponent)>, types: Vec<(&'static str, MakeNodeType)>, apis: Vec<(&'static str, crate::ApiDecl)>) -> Library {
        Library { components, types, apis, made: Default::default(), declared: Default::default(), made_count: Default::default() }
    }

    /// How many component declarations this library has made so far (a copy starts at zero).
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
            return c;
        }
        // Made outside the lock: a maker may ask the library itself.
        self.made_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let c = f();
        let mut declared = lock();
        declared.retain(|(n, _, _)| *n != name);
        declared.push((name, f.clone(), c.clone()));
        c
    }

    /// Whether `decl` has code in API `api` for every function it runs itself.
    pub fn has_code(&self, decl: &Component, api: &str) -> bool {
        let Some((name, api)) = self.apis.iter().find(|(n, _)| *n == api) else { return false };
        let mut called = decl.functions.iter().filter(|f| f.domain != Domain::Open);
        called.all(|f| f.apis.contains(name)) && (api.facts.native || decl.code(name).is_some())
    }
}
