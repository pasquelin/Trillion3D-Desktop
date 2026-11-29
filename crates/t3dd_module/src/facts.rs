//! The facts a module gives (`docs/design/core.md` §3.6, §3.7, §4): each module has, on the
//! board of the host, a box of the facts it published and that wait — a set of facts under a
//! short lock, and a flag; one flag of the board says that a box waits. The module publishes
//! through `FactOutbox`, anywhere out of a step; the facade takes the boxes when it gathers
//! the entries of a service lot (`ModuleBoard::take_facts`), and hands them to the registry
//! of the settings as an entry of facts.
//!
//! A fact is a state: the last value published of a name wins, so a box never fills and asks
//! no capacity. The lock is never taken on a step, and the gathering never waits for it: a
//! box its module writes at that instant stays, with its flag, for the next lot.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, TryLockError};

use t3dd_base::{EngineError, ModuleName};
use t3dd_frame::conductor::WakeHandle;
use t3dd_settings::{FactSet, FactValue};

use crate::codes;
use crate::host::ModuleBoard;

/// The box of the facts one module published and that wait.
#[derive(Debug, Default)]
pub(crate) struct FactBox {
    /// The facts and families (`prefix.*`) the module declared it gives.
    declared: Vec<&'static str>,
    /// Whether the box holds facts not taken yet.
    pending: AtomicBool,
    /// The facts published and not taken yet: the last value of each name.
    facts: Mutex<FactSet>,
}

impl FactBox {
    /// The box of a module that gives `declared`.
    pub(crate) fn new(declared: Vec<&'static str>) -> Self {
        Self {
            declared,
            pending: AtomicBool::new(false),
            facts: Mutex::new(FactSet::new()),
        }
    }

    /// Whether `name` is a fact the module declared it gives, or of a family it declared.
    fn declares(&self, name: &str) -> bool {
        self.declared
            .iter()
            .any(|declared| fact_matches(declared, name))
    }
}

/// Whether `name` is the fact `declared`, or one of the family `declared` (`prefix.*`).
pub(crate) fn fact_matches(declared: &str, name: &str) -> bool {
    match declared.strip_suffix('*') {
        Some(prefix) => name.len() > prefix.len() && name.starts_with(prefix),
        None => declared == name,
    }
}

/// What the board keeps for the facts of every module: whether a box waits, and how to wake
/// the conductor when one starts to.
#[derive(Debug, Default)]
pub(crate) struct FactBoard {
    /// Whether a box of a module waits.
    pending: AtomicBool,
    /// The wake of the conductor, given once by the facade.
    wake: OnceLock<WakeHandle>,
}

impl ModuleBoard {
    /// The wake of the conductor, which a module that publishes a fact calls: given once by
    /// the facade; a second call keeps the first.
    pub fn set_wake(&self, wake: WakeHandle) {
        let _ = self.facts.wake.set(wake);
    }

    /// Whether a module published facts not taken yet: one atomic load.
    pub fn facts_pending(&self) -> bool {
        self.facts.pending.load(Ordering::Acquire)
    }

    /// Moves into `into` the facts every module published and that wait, without waiting for
    /// a box its module writes at this instant: that box stays, with its flag, for the next
    /// call. Off a step: it allocates the names new to `into`.
    pub fn take_facts(&self, into: &mut FactSet) {
        if !self.facts.pending.swap(false, Ordering::AcqRel) {
            return;
        }
        let mut left = false;
        for entry in &self.entries {
            let fact_box = &entry.facts;
            if !fact_box.pending.load(Ordering::Acquire) {
                continue;
            }
            let mut held = match fact_box.facts.try_lock() {
                Ok(held) => held,
                Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    left = true;
                    continue;
                }
            };
            fact_box.pending.store(false, Ordering::Release);
            let taken = core::mem::take(&mut *held);
            drop(held);
            for (name, value) in taken.iter() {
                into.set(name, value.clone());
            }
        }
        if left {
            self.facts.pending.store(true, Ordering::Release);
        }
    }

    /// The outbox of the module at `place`.
    pub(crate) fn outbox(self: &Arc<Self>, place: usize, module: ModuleName) -> FactOutbox {
        FactOutbox {
            board: Arc::clone(self),
            place,
            module,
        }
    }
}

/// What a module publishes its facts through: clonable, `Send` and `Sync`, kept by the module
/// wherever it needs it. Anywhere out of a step.
#[derive(Clone)]
pub struct FactOutbox {
    board: Arc<ModuleBoard>,
    place: usize,
    module: ModuleName,
}

impl FactOutbox {
    /// Publishes the fact `name`: the last value published of a name wins; an absent value
    /// says the fact went away. The registry of the settings takes it at the next service lot,
    /// and the conductor is woken for it. Off a step: it takes the short lock of the box of the
    /// module, and allocates the name when it is new there.
    ///
    /// # Errors
    ///
    /// `module.fact_not_declared`: the module did not declare it gives `name`.
    pub fn publish(&self, name: &'static str, value: FactValue) -> Result<(), EngineError> {
        let Some(entry) = self.board.entries.get(self.place) else {
            return Err(self.not_declared(name));
        };
        let fact_box = &entry.facts;
        if !fact_box.declares(name) {
            return Err(self.not_declared(name));
        }
        fact_box
            .facts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set(name, value);
        fact_box.pending.store(true, Ordering::Release);
        self.board.facts.pending.store(true, Ordering::Release);
        if let Some(wake) = self.board.facts.wake.get() {
            wake.wake();
        }
        Ok(())
    }

    fn not_declared(&self, name: &str) -> EngineError {
        EngineError::new(
            codes::FACT_NOT_DECLARED,
            t3dd_base::message!(
                "the module {module} publishes the fact {name}, which it did not declare",
                module = self.module.0,
                name = name;
                hint = "declare the fact with ModuleDeclarations::fact in the module's declare"
            ),
        )
    }
}

impl core::fmt::Debug for FactOutbox {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FactOutbox")
            .field("module", &self.module)
            .finish_non_exhaustive()
    }
}
