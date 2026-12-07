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
//!
//! The outbox is `Send` but not `Sync`: no step can hold it, as the handle that opens
//! (`crate::opener`). The compiler refuses it placed straight in the world
//! (`outbox_cannot_be_held_by_the_world`):
//!
//! ```compile_fail,E0277
//! // A resource that holds the outbox.
//! #[derive(t3dd_reflect::Reflect, t3dd_ecs::Resource)]
//! #[reflect(name = "test.kept_outbox")]
//! struct Kept {
//!     #[reflect(skip)]
//!     outbox: Option<t3dd_module::FactOutbox>,
//! }
//! ```
//!
//! ```compile_fail,E0277
//! // A component that holds the outbox.
//! #[derive(t3dd_reflect::Reflect, t3dd_ecs::Component)]
//! #[reflect(name = "test.kept_outbox")]
//! #[component(no_same_bits)]
//! struct Kept {
//!     #[reflect(skip)]
//!     outbox: Option<t3dd_module::FactOutbox>,
//! }
//! ```
//!
//! ```compile_fail,E0277
//! // An event that holds the outbox.
//! #[derive(t3dd_reflect::Reflect, t3dd_ecs::Event)]
//! #[reflect(name = "test.kept_outbox")]
//! struct Kept {
//!     #[reflect(skip)]
//!     outbox: Option<t3dd_module::FactOutbox>,
//! }
//! ```

use core::cell::Cell;
use core::marker::PhantomData;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, TryLockError};

use t3dd_base::{EngineError, ModuleName};
use t3dd_frame::conductor::WakeHandle;
use t3dd_settings::{FactSet, FactValue};

use crate::codes;
use crate::host::{ModuleBoard, ModuleDemand};

/// The box of the facts one module published and that wait.
#[derive(Debug, Default)]
pub(crate) struct FactBox {
    /// The facts and families (`prefix.*`) the module declared it gives.
    declared: Vec<&'static str>,
    /// Whether the box holds facts not taken yet.
    pending: AtomicBool,
    /// What the box holds, under its short lock.
    facts: Mutex<Boxed>,
}

/// What a box of facts holds.
#[derive(Debug, Default)]
struct Boxed {
    /// The facts published and not taken yet: the last value of each name.
    waiting: FactSet,
    /// Every name the living life published, sorted, kept until its end, so that each goes
    /// absent then — the members of a family among them — whether the registry holds it or not.
    given: Vec<&'static str>,
}

impl FactBox {
    /// The box of a module that gives `declared`.
    pub(crate) fn new(declared: Vec<&'static str>) -> Self {
        let facts = Mutex::new(Boxed::default());
        // Locked once here, at the declaration of the host: where the system makes a lock at
        // its first use, it is made now, so that the first end of a life — at node S3, which
        // empties this box — allocates nothing.
        drop(facts.lock().unwrap_or_else(PoisonError::into_inner));
        Self {
            declared,
            pending: AtomicBool::new(false),
            facts,
        }
    }

    /// Empties the box under its lock: the facts published by a life that ended and not taken
    /// are dropped; the names it published are kept, for their absence.
    pub(crate) fn empty(&self) {
        let mut held = self.facts.lock().unwrap_or_else(PoisonError::into_inner);
        held.waiting.clear();
        self.pending.store(false, Ordering::Release);
    }

    /// Whether `name` is a fact the module declared it gives, or of a family it declared.
    fn declares(&self, name: &str) -> bool {
        self.declared
            .iter()
            .any(|declared| t3dd_settings::name_matches(declared, name))
    }
}

/// What the board keeps to wake the conductor: whether a box of facts waits is a bit of the
/// word of demand (`ModuleDemand::FACTS`).
#[derive(Debug, Default)]
pub(crate) struct FactBoard {
    /// The wake of the conductor, given once by the facade.
    wake: OnceLock<WakeHandle>,
    /// Tests only: the calls to `wake_conductor`, the one path every wake of the board takes,
    /// counted whether a wake was given or not.
    #[cfg(test)]
    pub(crate) wakes_called: core::sync::atomic::AtomicU64,
}

impl ModuleBoard {
    /// The wake of the conductor, which a module that publishes a fact calls: given once by
    /// the facade; a second call keeps the first.
    pub fn set_wake(&self, wake: WakeHandle) {
        let _ = self.facts.wake.set(wake);
    }

    /// Wakes the conductor, by the wake the facade gave; nothing before it gave one.
    pub(crate) fn wake_conductor(&self) {
        #[cfg(test)]
        self.facts.wakes_called.fetch_add(1, Ordering::SeqCst);
        if let Some(wake) = self.facts.wake.get() {
            wake.wake();
        }
    }

    /// Whether a module published facts not taken yet: one atomic load of the word of demand.
    pub fn facts_pending(&self) -> bool {
        self.demand().contains(ModuleDemand::FACTS)
    }

    /// Moves into `into` the facts every module published and that wait, without waiting for
    /// a box its module writes at this instant: that box stays, with its flag, for the next
    /// call. Off a step: a box taken while `into` is empty moves whole, by a swap; another
    /// copies its facts, allocating the names new to `into`, and gets its set back emptied,
    /// its room kept.
    pub fn take_facts(&self, into: &mut FactSet) {
        if !self.take(ModuleDemand::FACTS) {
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
            if into.is_empty() {
                core::mem::swap(&mut held.waiting, into);
                continue;
            }
            let mut taken = core::mem::take(&mut held.waiting);
            drop(held);
            for (name, value) in taken.iter() {
                into.set(name, value.clone());
            }
            // Its room goes back to the box, emptied, unless its module published meanwhile:
            // a box that publishes again does not grow its set again.
            taken.clear();
            if let Ok(mut held) = fact_box.facts.try_lock()
                && held.waiting.is_empty()
            {
                held.waiting = taken;
            }
        }
        if left {
            self.raise(ModuleDemand::FACTS);
        }
    }

    /// Writes absent into the box of the module at `place`, after a life of it ended, each fact
    /// it gives: the facts it declared, every name the life published — the members of a family
    /// among them —, and the members of its families `facts` holds, when the registry is lent.
    /// What the host does without the outbox of that life, which refuses; the facade takes them
    /// with the others (`take_facts`). Off a step, at the end of a life that gives facts only:
    /// the box allocates the names new to it.
    pub(crate) fn publish_absent(&self, place: usize, facts: Option<&FactSet>) {
        let Some(entry) = self.entries.get(place) else {
            return;
        };
        let fact_box = &entry.facts;
        if fact_box.declared.is_empty() {
            return;
        }
        {
            let mut held = fact_box
                .facts
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let Boxed { waiting, given } = &mut *held;
            for name in given.drain(..) {
                waiting.set(name, FactValue::Absent);
            }
            for &declared in &fact_box.declared {
                if !declared.ends_with(".*") {
                    waiting.set(declared, FactValue::Absent);
                } else if let Some(facts) = facts {
                    for (member, _) in facts.members(declared) {
                        waiting.set(member, FactValue::Absent);
                    }
                }
            }
            fact_box.pending.store(true, Ordering::Release);
        }
        self.raise(ModuleDemand::FACTS);
    }

    /// The outbox of the life `instance` of the module at `place`.
    pub(crate) fn outbox(
        self: &Arc<Self>,
        place: usize,
        module: ModuleName,
        instance: u32,
    ) -> FactOutbox {
        FactOutbox {
            board: Arc::clone(self),
            place,
            module,
            instance,
            not_shared: PhantomData,
        }
    }
}

/// What a module publishes its facts through: clonable and `Send`, never `Sync`, kept by the
/// module in its prepared value, its running state or one of its threads. Anywhere out of a
/// step.
#[derive(Clone)]
pub struct FactOutbox {
    board: Arc<ModuleBoard>,
    place: usize,
    module: ModuleName,
    /// The life it was given to: once it ended, the outbox refuses.
    instance: u32,
    /// Takes `Sync` away, and nothing else: no step can hold the outbox.
    not_shared: PhantomData<Cell<()>>,
}

impl FactOutbox {
    /// Publishes the fact `name`: the last value published of a name wins; an absent value
    /// says the fact went away. The registry of the settings takes it at the next service lot,
    /// and the conductor is woken for it. Off a step: it takes the short lock of the box of the
    /// module, and allocates the name when it is new there. The life of the module is read
    /// under that lock — one atomic load —, so that nothing a life that ended publishes
    /// outlives the emptying of its box.
    ///
    /// # Errors
    ///
    /// `module.fact_not_declared`: the module did not declare it gives `name`;
    /// `module.handle_revoked`: the life the outbox was given to ended.
    pub fn publish(&self, name: &'static str, value: FactValue) -> Result<(), EngineError> {
        let Some(entry) = self.board.entries.get(self.place) else {
            return Err(self.not_declared(name));
        };
        let fact_box = &entry.facts;
        if !fact_box.declares(name) {
            return Err(self.not_declared(name));
        }
        {
            let mut held = fact_box
                .facts
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !entry.lives(self.instance) {
                return Err(revoked(self.module, "publishes the fact", name));
            }
            // Kept sorted: a name already given is found by a search of the halves.
            if let Err(at) = held.given.binary_search(&name) {
                held.given.insert(at, name);
            }
            held.waiting.set(name, value);
            fact_box.pending.store(true, Ordering::Release);
        }
        self.board.raise(ModuleDemand::FACTS);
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

/// The error of a handle of a life of `module` that ended, used to `what` `name`.
pub(crate) fn revoked(module: ModuleName, what: &str, name: &str) -> EngineError {
    EngineError::new(
        codes::HANDLE_REVOKED,
        t3dd_base::message!(
            "a stopped life of the module {module} {what} {name}",
            module = module.0,
            what = what,
            name = name;
            hint = "a module uses only the handles of its living life: those of a life before refuse"
        ),
    )
}

impl core::fmt::Debug for FactOutbox {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FactOutbox")
            .field("module", &self.module)
            .finish_non_exhaustive()
    }
}
