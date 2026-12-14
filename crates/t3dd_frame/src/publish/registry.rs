//! The registry of the channels (`docs/design/frame.md` amendment 55 points 6 and 13): the one way
//! to declare a channel of publication. Shared by every module through the board of the outputs
//! (`OutputBoard::channels`), its table of `frame.channels.max` cases reserved when it is made.
//!
//! **One rank per name.** A declaration takes the lock of the registry, looks for the name among
//! the cases written, and, when it is missing, writes the next case and publishes the count of the
//! cases written (`Release`): the search and the writing are one step under the lock, so a name
//! never has two ranks, and a module that starts again finds its ranks again. Declarations happen
//! off the image, at the preparation or the service of a module.
//!
//! **Read without a lock.** A case of a rank under the count published (read in `Acquire`) is
//! written once for all and read as it is; the count never goes down. The table is append-only:
//! each case a `OnceLock`, the count its publication.

use core::any::TypeId;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::{EngineError, HasErrorCode, ModuleName, NameKey, message};
use t3dd_ecs::WorldId;

use super::channel::PublishChannel;
use super::channel_out::ChannelValue;
use crate::track::FrameError;

/// One channel declared: its name, the module that declared it, the type of its values and its
/// name, and the account its lanes are counted under.
#[derive(Debug)]
struct Declared {
    name: NameKey,
    module: ModuleName,
    values: TypeId,
    type_name: &'static str,
    account: MemoryAccount,
}

/// A channel of the registry as the commands read it (`frame.channel.list`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChannelView {
    /// Its rank.
    pub(crate) rank: u16,
    /// Its name.
    pub(crate) name: NameKey,
    /// The type of its values.
    pub(crate) type_name: &'static str,
    /// The module that declared it.
    pub(crate) module: ModuleName,
}

/// The registry of the channels of publication (`OutputBoard::channels`): shared, `Send + Sync`,
/// its table reserved when it is made.
#[derive(Debug)]
pub struct ChannelRegistry {
    /// One case per rank, written once.
    cases: Box<[OnceLock<Declared>]>,
    /// The cases written, published after each is: what a reader reads first.
    written: AtomicU32,
    /// Held by a declaration only, off the image: the search and the writing in one step.
    declaring: Mutex<()>,
    /// What the writers of each channel did, by rank (`frame.md` amendment 57 point 11): reserved
    /// with the table, read without a lock.
    counts: Box<[ChannelCounts]>,
    /// Raised by node 10 when a writer lost a value: the conductor reads this one word per cycle,
    /// and walks the counts only when it is raised (`say_losses`).
    losses_raised: AtomicBool,
    /// For each world, the signature of the writers of the graph of steps that last handed a
    /// round over (0 for none yet): what a graph that takes the place of another compares its own
    /// with, to know whether it goes on from the resume or opens its channels complete. Locked at
    /// the assembly of a graph only; each cell then read and written without a lock.
    running_writers: Mutex<Vec<(WorldId, Arc<AtomicU64>)>>,
}

/// What the writers of one channel did (`frame.channel.list`, `frame.md` amendment 57 point 11):
/// one atomic word each, written on cold paths only, read without a lock.
#[derive(Debug, Default)]
struct ChannelCounts {
    /// The values the channel received at the last step handed over that wrote it.
    values_last_step: AtomicU64,
    /// The values its writers lost, each repaired by a complete publication.
    values_lost: AtomicU64,
    /// The reserves of the cases of its writers.
    cases_grown: AtomicU64,
    /// The times its writers had to run again: a resume that goes back, a round never handed
    /// over, a loss.
    rounds_redone: AtomicU64,
    /// The values lost since the journal last said a loss of the channel: 0 when none is to be
    /// said. Raised by node 10, lowered by the conductor as it says it.
    unsaid: AtomicU64,
}

/// The four counts of a channel, as `frame.channel.list` reads them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ChannelTally {
    /// The values the channel received at the last step handed over that wrote it.
    pub(crate) values_last_step: u64,
    /// The values its writers lost.
    pub(crate) values_lost: u64,
    /// The reserves of the cases of its writers.
    pub(crate) cases_grown: u64,
    /// The times its writers had to run again.
    pub(crate) rounds_redone: u64,
}

impl ChannelRegistry {
    /// A registry of `ranks` ranks (`frame.channels.max`), all reserved now, with their counts.
    /// Off the frame.
    pub(crate) fn new(ranks: u32) -> Self {
        let ranks = usize::try_from(ranks).unwrap_or(usize::MAX);
        Self {
            cases: (0..ranks).map(|_| OnceLock::new()).collect(),
            written: AtomicU32::new(0),
            declaring: Mutex::new(()),
            counts: (0..ranks).map(|_| ChannelCounts::default()).collect(),
            losses_raised: AtomicBool::new(false),
            running_writers: Mutex::new(Vec::new()),
        }
    }

    /// Declares the channel named by the type `C` for `module` (`frame.md` amendment 57 point 2
    /// (a)): its account declared by its name (`ChannelValue::ACCOUNT`), then the channel by
    /// `declare`, so that the point of service of a module and the parameter that writes the
    /// channel find the same rank, whichever declares first. Off the image.
    ///
    /// # Errors
    ///
    /// `memory.accounts_full` when the account cannot be declared; those of `declare`.
    pub fn declare_value<C: ChannelValue>(
        &self,
        module: ModuleName,
    ) -> Result<PublishChannel<C::Value>, FrameError> {
        let account = declare_account(C::ACCOUNT).map_err(|refused| {
            EngineError::new(
                refused.code(),
                message!("the account {account} of the channel {name} could not be declared", account = C::ACCOUNT, name = C::NAME.as_str();
                         hint = "read the accounts of the memory"; hint_command = "memory.status"),
            )
        })?;
        self.declare::<C::Value>(C::NAME, module, account)
    }

    /// The cell of the signature of the writers that last handed a round over in `world`, made
    /// the first time a graph of that world is sealed. A cell no graph holds any more (its world
    /// gone, or its graph dropped) is dropped first: the table holds the worlds whose graphs live,
    /// plus the one asked. At the assembly of a graph, off the frame: it takes the lock of the
    /// cells and may allocate.
    pub(crate) fn running_writers(&self, world: WorldId) -> Arc<AtomicU64> {
        let mut cells = self
            .running_writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // A graph that takes the place of another is sealed while the one before lives: the cell
        // of a world that still runs is always held by a graph when it is asked.
        cells.retain(|(_, cell)| Arc::strong_count(cell) > 1);
        if let Some((_, cell)) = cells.iter().find(|(held, _)| *held == world) {
            return Arc::clone(cell);
        }
        let cell = Arc::new(AtomicU64::new(0));
        cells.push((world, Arc::clone(&cell)));
        cell
    }

    /// The worlds the table of the running writers holds: what the tests bound.
    #[cfg(test)]
    pub(crate) fn running_worlds(&self) -> usize {
        self.running_writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// The counts of the channel of `rank`; none past the table.
    pub(crate) fn tally(&self, rank: u16) -> ChannelTally {
        self.counts
            .get(usize::from(rank))
            .map_or_else(ChannelTally::default, |counts| ChannelTally {
                values_last_step: counts.values_last_step.load(Ordering::Relaxed),
                values_lost: counts.values_lost.load(Ordering::Relaxed),
                cases_grown: counts.cases_grown.load(Ordering::Relaxed),
                rounds_redone: counts.rounds_redone.load(Ordering::Relaxed),
            })
    }

    /// The values the channel of `rank` received at the last step handed over that wrote it: by
    /// node 10, only when it differs from what the same graph wrote before.
    pub(crate) fn note_values_last_step(&self, rank: u16, values: u64) {
        if let Some(counts) = self.counts.get(usize::from(rank)) {
            counts.values_last_step.store(values, Ordering::Relaxed);
        }
    }

    /// `values` values lost by a writer of the channel of `rank`: counted, and the loss raised for
    /// the conductor to say. By node 10, on the path of a loss only.
    #[cold]
    #[inline(never)]
    pub(crate) fn note_lost(&self, rank: u16, values: u64) {
        if let Some(counts) = self.counts.get(usize::from(rank)) {
            counts.values_lost.fetch_add(values, Ordering::Relaxed);
            counts.unsaid.fetch_add(values, Ordering::Relaxed);
            self.losses_raised.store(true, Ordering::Release);
        }
    }

    /// `cases` reserves of cases grown by a writer of the channel of `rank`. By its plan, on a
    /// cold path.
    #[cold]
    #[inline(never)]
    pub(crate) fn note_grown(&self, rank: u16, cases: u64) {
        if let Some(counts) = self.counts.get(usize::from(rank)) {
            counts.cases_grown.fetch_add(cases, Ordering::Relaxed);
        }
    }

    /// A writer of the channel of `rank` runs again. By its plan, on a cold path.
    #[cold]
    #[inline(never)]
    pub(crate) fn note_redone(&self, rank: u16) {
        if let Some(counts) = self.counts.get(usize::from(rank)) {
            counts.rounds_redone.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Calls `say` with each channel whose writers lost values since it was last said, and their
    /// count, each said once per run of losses: by the conductor between two cycles. One word
    /// read when nothing was lost; the table walked only when a loss raised it.
    pub(crate) fn say_losses(&self, say: &mut dyn FnMut(ChannelView, u64)) {
        if !self.losses_raised.load(Ordering::Acquire)
            || !self.losses_raised.swap(false, Ordering::AcqRel)
        {
            return;
        }
        for rank in 0..self.written.load(Ordering::Acquire) {
            let Ok(rank) = u16::try_from(rank) else {
                break;
            };
            let Some(counts) = self.counts.get(usize::from(rank)) else {
                break;
            };
            let lost = counts.unsaid.swap(0, Ordering::Relaxed);
            if lost > 0
                && let Some(view) = self.view(rank)
            {
                say(view, lost);
            }
        }
    }

    /// Declares the channel `name` of values `T` for `module`, its lanes counted under `account`:
    /// the same rank for the same name and the same type, so that a module that starts again
    /// finds its channel; a new rank otherwise. The module that declared it first is the one
    /// `frame.channel.list` names. Off the image: it takes the lock of the registry.
    ///
    /// # Errors
    ///
    /// `frame.channel_type_mismatch` when `name` is declared with another type;
    /// `frame.channels_full` past the `frame.channels.max` ranks.
    pub fn declare<T: Copy + Send + 'static>(
        &self,
        name: NameKey,
        module: ModuleName,
        account: MemoryAccount,
    ) -> Result<PublishChannel<T>, FrameError> {
        // A declaration that panicked left nothing half written: every case is written whole by
        // `OnceLock::set`, and the count only after it.
        let _held = self
            .declaring
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let written = self.written.load(Ordering::Acquire);
        for rank in 0..written {
            let Some(declared) = self.declared(rank) else {
                continue;
            };
            if declared.name != name {
                continue;
            }
            if declared.values != TypeId::of::<T>() {
                return Err(type_mismatch(name, declared.type_name));
            }
            return Ok(PublishChannel::of_rank(
                u16::try_from(rank).unwrap_or(u16::MAX),
                declared.account,
            ));
        }
        let Some(case) = self
            .cases
            .get(usize::try_from(written).unwrap_or(usize::MAX))
        else {
            return Err(channels_full(self.cases.len()));
        };
        let Ok(rank) = u16::try_from(written) else {
            return Err(channels_full(self.cases.len()));
        };
        let _ = case.set(Declared {
            name,
            module,
            values: TypeId::of::<T>(),
            type_name: core::any::type_name::<T>(),
            account,
        });
        self.written.store(written + 1, Ordering::Release);
        Ok(PublishChannel::of_rank(rank, account))
    }

    /// The channels declared.
    pub fn len(&self) -> usize {
        usize::try_from(self.written.load(Ordering::Acquire)).unwrap_or(usize::MAX)
    }

    /// Whether none is declared.
    pub fn is_empty(&self) -> bool {
        self.written.load(Ordering::Acquire) == 0
    }

    /// Whether the channel of `rank` is declared with values of the type `values`: what the
    /// lanes of a consumer that wants it are checked against at its inscription. Without a lock.
    pub(crate) fn declares(&self, rank: u16, values: TypeId) -> bool {
        self.declared(u32::from(rank))
            .is_some_and(|declared| declared.values == values)
    }

    /// The channel of `rank`, as the commands read it; none past the ranks written. Without a
    /// lock.
    pub(crate) fn view(&self, rank: u16) -> Option<ChannelView> {
        let declared = self.declared(u32::from(rank))?;
        Some(ChannelView {
            rank,
            name: declared.name,
            type_name: declared.type_name,
            module: declared.module,
        })
    }

    /// The case of `rank`, when it is under the count published.
    #[inline]
    fn declared(&self, rank: u32) -> Option<&Declared> {
        if rank >= self.written.load(Ordering::Acquire) {
            return None;
        }
        self.cases.get(usize::try_from(rank).ok()?)?.get()
    }
}

/// `name` declared again with another type than its own.
fn type_mismatch(name: NameKey, held: &'static str) -> FrameError {
    EngineError::new(
        super::codes::CHANNEL_TYPE_MISMATCH,
        message!("the channel {name} is declared with the type {held}: it is not declared again with another", name = name.as_str(), held = held;
                 hint = "read the channels"; hint_command = "frame.channel.list"),
    )
}

/// The lanes of the channel of `rank` given with another type than the one it is declared with,
/// or a channel not declared.
pub(crate) fn type_mismatch_of_rank(rank: u16) -> FrameError {
    EngineError::new(
        super::codes::CHANNEL_TYPE_MISMATCH,
        message!("the lanes of the channel of rank {rank} are not of the type it is declared with, or it is not declared", rank = rank;
                 hint = "read the channels"; hint_command = "frame.channel.list"),
    )
}

/// Every rank of the registry taken.
fn channels_full(ranks: usize) -> FrameError {
    EngineError::new(
        super::codes::CHANNELS_FULL,
        message!("the {ranks} ranks of the registry of the channels are taken: the channel is refused", ranks = ranks;
                 hint = "raise frame.channels.max"; hint_command = "frame.channel.list"),
    )
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::declare_account;
    use t3dd_base::test_support::name_key;

    use super::*;

    #[test]
    fn channel_declared_again_with_another_type_is_refused() {
        let Ok(account) = declare_account("test.frame.registry") else {
            panic!("an account");
        };
        let registry = ChannelRegistry::new(2);
        let (Ok(lights), Ok(again)) = (
            registry.declare::<[f32; 4]>(
                name_key("lights"),
                t3dd_base::ModuleName("frame_test"),
                account,
            ),
            registry.declare::<[f32; 4]>(
                name_key("lights"),
                t3dd_base::ModuleName("frame_test"),
                account,
            ),
        ) else {
            panic!("the same name twice");
        };
        assert_eq!(
            lights.rank(),
            again.rank(),
            "the same rank for the same name"
        );
        let refused = registry.declare::<u32>(
            name_key("lights"),
            t3dd_base::ModuleName("frame_test"),
            account,
        );
        assert!(
            refused.is_err_and(|error| error.code == super::super::codes::CHANNEL_TYPE_MISMATCH)
        );
        assert!(
            registry
                .declare::<u32>(
                    name_key("bones"),
                    t3dd_base::ModuleName("frame_test"),
                    account
                )
                .is_ok()
        );
        let full = registry.declare::<u32>(
            name_key("sounds"),
            t3dd_base::ModuleName("frame_test"),
            account,
        );
        assert!(full.is_err_and(|error| error.code == super::super::codes::CHANNELS_FULL));
        assert_eq!(registry.len(), 2);
        assert!(registry.declares(1, TypeId::of::<u32>()));
        assert!(!registry.declares(0, TypeId::of::<u32>()), "another type");
        assert!(!registry.declares(2, TypeId::of::<u32>()), "not declared");
    }

    /// Two threads that declare the same names together give each name one rank.
    #[test]
    fn a_name_has_one_rank_whatever_the_threads() {
        let Ok(account) = declare_account("test.frame.registry_threads") else {
            panic!("an account");
        };
        let names = ["alpha", "beta", "gamma", "delta"];
        for _ in 0..64 {
            let registry = ChannelRegistry::new(8);
            let ranks: Vec<Vec<u16>> = std::thread::scope(|scope| {
                let workers: Vec<_> = (0..4)
                    .map(|_| {
                        scope.spawn(|| {
                            names
                                .iter()
                                .map(|name| {
                                    registry
                                        .declare::<u32>(
                                            name_key(name),
                                            t3dd_base::ModuleName("frame_test"),
                                            account,
                                        )
                                        .map_or(u16::MAX, |channel| channel.rank().raw())
                                })
                                .collect()
                        })
                    })
                    .collect();
                workers
                    .into_iter()
                    .map(|worker| worker.join().unwrap_or_default())
                    .collect()
            });
            assert!(ranks.windows(2).all(|pair| pair[0] == pair[1]), "{ranks:?}");
            assert_eq!(registry.len(), names.len());
        }
    }
}
