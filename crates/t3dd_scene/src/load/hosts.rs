//! The modules the host does not take (docs/design/scene.md §3.18, DEC-136): on a server
//! without a window, the components of the modules of the image and of the sound are, for it,
//! those of a module absent — kept in the document, never in the world — and their absence is
//! expected. The list is received when the service of the scene is made, filled by the
//! descriptor of the module from the directory (lot scene-L7): this lot does not name
//! `t3dd_module`. A block of a module of the list is counted, without a warning; a module
//! outside the list that is missing is still said.

/// The names of the modules the host does not take; empty by default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModulesNotHosted {
    names: Vec<String>,
}

impl ModulesNotHosted {
    /// No module: a host that takes every module.
    pub fn new() -> Self {
        Self::default()
    }

    /// The modules `names`.
    pub fn of<'n>(names: impl IntoIterator<Item = &'n str>) -> Self {
        Self {
            names: names.into_iter().map(str::to_owned).collect(),
        }
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Whether the module of the type of stable name `type_name` — its prefix before the
    /// first dot, as the registry of the types names it — is one the host does not take.
    pub fn holds_type(&self, type_name: &str) -> bool {
        let module = type_name
            .split_once('.')
            .map_or(type_name, |(module, _)| module);
        self.names.iter().any(|name| name == module)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_is_found_by_the_module_of_its_name() {
        let list = ModulesNotHosted::of(["render", "audio"]);
        assert!(list.holds_type("render.mesh"));
        assert!(list.holds_type("audio.source"));
        assert!(!list.holds_type("physics.body"));
        assert!(!list.holds_type("renderer.mesh"));
        assert!(!ModulesNotHosted::new().holds_type("render.mesh"));
    }
}
