//! The steps of the contract a module writes when it has nothing to do there, each written once
//! (`001-socle-du-moteur-et-reglages/amendements/078-les-etapes-d-un-module-qui-n-a-rien-a-y-faire-ecrites.md`).
//!
//! The contract keeps `declare`, `install`, `trim` and `stop` without a body: each module says
//! what it does at each of them, a forgotten step is refused by the compiler. A module with
//! nothing to declare, to place, to give back or to stop says it by one of these macros, inside
//! its block `impl … for …`, in place of the method:
//!
//! - `t3dd_module::declares_nothing!();` in `impl ModuleDefinition`: it declares nothing;
//! - `t3dd_module::installs_as_is!();` in `impl PreparedModule`: the prepared value runs as it
//!   is, nothing placed in the world (the type implements `RunningModule` too);
//! - `t3dd_module::trims_nothing!();` in `impl RunningModule`: it keeps nothing in reserve;
//! - `t3dd_module::stops_nothing!();` in `impl RunningModule`: it took nothing to give back.
//!
//! What they expand to names its types through this module, so that a crate which writes them
//! needs neither `t3dd_alloc`, `t3dd_base` nor `t3dd_ecs` for it; these names are hidden from the
//! documentation, the types keep their one public path in their own crate.

#[doc(hidden)]
pub use t3dd_alloc::{TrimReport, TrimScope};
#[doc(hidden)]
pub use t3dd_base::EngineError;
#[doc(hidden)]
pub use t3dd_ecs::RoomToFree;

/// The step `declare` of a module that declares nothing: an empty `ModuleDeclarations`. Written
/// inside `impl ModuleDefinition for …`, in place of `fn declare`.
#[macro_export]
macro_rules! declares_nothing {
    () => {
        fn declare(
            &self,
        ) -> ::core::result::Result<$crate::ModuleDeclarations, $crate::skeleton::EngineError> {
            ::core::result::Result::Ok($crate::ModuleDeclarations::new())
        }
    };
}

/// The step `install` of a module whose prepared value runs as it is: nothing placed in the
/// world, nothing written in its `StartOutput`, the value itself given back as the running
/// module. Written inside `impl PreparedModule for …`, in place of `fn install`; the type
/// implements `RunningModule` too.
#[macro_export]
macro_rules! installs_as_is {
    () => {
        fn install(
            self: ::std::boxed::Box<Self>,
            _ctx: &mut $crate::ServiceContext<'_>,
            _output: &mut $crate::StartOutput,
        ) -> ::core::result::Result<
            ::std::boxed::Box<dyn $crate::RunningModule>,
            $crate::skeleton::EngineError,
        > {
            ::core::result::Result::Ok(self)
        }
    };
}

/// The step `trim` of a module that keeps nothing in reserve: nothing given back, nothing
/// written in the report. Written inside `impl RunningModule for …`, in place of `fn trim`.
#[macro_export]
macro_rules! trims_nothing {
    () => {
        fn trim(
            &mut self,
            _scope: $crate::skeleton::TrimScope,
            _report: &mut $crate::skeleton::TrimReport,
            _gone: &mut $crate::skeleton::RoomToFree,
        ) {
        }
    };
}

/// The step `stop` of a module that took nothing to give back: no resource placed, no thread
/// opened, no timer armed. Written inside `impl RunningModule for …`, in place of `fn stop`.
#[macro_export]
macro_rules! stops_nothing {
    () => {
        fn stop(self: ::std::boxed::Box<Self>, _context: &mut $crate::StopContext<'_>) {}
    };
}
