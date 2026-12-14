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
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{EngineError, ModuleName, NameKey, message};

use super::channel::PublishChannel;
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
}

impl ChannelRegistry {
    /// A registry of `ranks` ranks (`frame.channels.max`), all reserved now. Off the frame.
    pub(crate) fn new(ranks: u32) -> Self {
        let ranks = usize::try_from(ranks).unwrap_or(usize::MAX);
        Self {
            cases: (0..ranks).map(|_| OnceLock::new()).collect(),
            written: AtomicU32::new(0),
            declaring: Mutex::new(()),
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
