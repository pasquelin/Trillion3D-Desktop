//! The run of a host with tracks: the conductor, its attachment, its service hooks, the
//! modules and the first image.

mod modules;

pub(crate) use modules::{DeclaredModules, born_before_freeze, born_on_resolved, inscribe_modules};
