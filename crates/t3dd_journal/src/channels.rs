//! The channels of the journal and their levels.
//!
//! Each module declares its channels, with their default level, at its `declare` step; the
//! facade hands the whole list over once, at the freeze of the registries, and the table of
//! levels is made then, at the exact size of that list: no greatest number of channels.
//! Until then, and for a channel never declared, the level of unknown channels holds.
//!
//! A site never reads this table on its way: it keeps, beside its own level, the decision
//! the table gave it, stamped with the version of the levels it was taken under. Changing a
//! level bumps the version; each site takes its decision again at its next record.

use core::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::OnceLock;

use t3dd_alloc::CacheAligned;
use t3dd_base::ModuleName;
use t3dd_collections::{FastHash, FastMap};

use crate::error::JournalError;
use crate::level::JournalLevel;
use crate::settings::DEFAULT_DEVELOPMENT_LEVEL;

/// The channel of the journal's own records: a ring cut down, a file that cannot be written.
pub const JOURNAL_CHANNEL: &str = "journal";

/// What a module declares of one of its channels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChannelDeclaration {
    /// The name of the channel, as `journal!` writes it.
    pub name: &'static str,
    /// The module that declares it.
    pub module: ModuleName,
    /// Its level: the default of its module, or `journal.level.<channel>` once resolved.
    pub level: JournalLevel,
    /// The path of the constant its module names its level by, for a channel a module declares;
    /// none for a channel of the foundation, whose level is the default of the host.
    pub origin: Option<&'static str>,
}

/// A channel of the table, with its level in force.
#[derive(Debug)]
pub struct JournalChannel {
    name: &'static str,
    module: ModuleName,
    level: AtomicU8,
    /// The level it was declared at, and the constant that names it, kept from the freeze.
    declared: JournalLevel,
    origin: Option<&'static str>,
}

impl JournalChannel {
    /// The channel as it was declared at the freeze: its level then, not the one in force. What
    /// a second host of the process gives the keys of its levels from.
    pub fn declaration(&self) -> ChannelDeclaration {
        ChannelDeclaration {
            name: self.name,
            module: self.module,
            level: self.declared,
            origin: self.origin,
        }
    }

    /// The name of the channel.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The module that declared it.
    pub fn module(&self) -> ModuleName {
        self.module
    }

    /// Its level in force: it keeps the records of this level and above.
    pub fn level(&self) -> JournalLevel {
        level_in(&self.level)
    }
}

/// The level `cell` holds by its number.
fn level_in(cell: &AtomicU8) -> JournalLevel {
    JournalLevel::from_number(u32::from(cell.load(Ordering::Relaxed)))
        .unwrap_or(DEFAULT_DEVELOPMENT_LEVEL)
}

/// The table of channels, made once at the freeze.
struct ChannelTable {
    channels: Box<[JournalChannel]>,
    by_name: FastMap<&'static str, usize>,
}

static TABLE: OnceLock<ChannelTable> = OnceLock::new();

/// The level of a channel the table does not hold.
static UNLISTED_LEVEL: AtomicU8 = AtomicU8::new(DEFAULT_DEVELOPMENT_LEVEL.number());

/// Fixed (structure): the first version of the levels, one past zero. A site's gate starts at
/// zero, which matches no version: its first record takes its decision.
const FIRST_LEVELS_VERSION: u64 = 1;

/// The version of the levels, bumped at each change: every site reads it with its gate. It
/// is written only when a level changes, so it lives alone on its line, read by every core
/// and never invalidated by a neighbour.
static LEVELS_VERSION: CacheAligned<AtomicU64> = CacheAligned(AtomicU64::new(FIRST_LEVELS_VERSION));

/// Freezes the channels: the list every module declared, with their levels. Once per
/// process, by the facade at the freeze of the registries; every site takes its decision
/// again at its next record.
pub fn freeze_channels(declarations: &[ChannelDeclaration]) -> Result<(), JournalError> {
    if TABLE.get().is_some() {
        return Err(JournalError::ChannelsAlreadyFrozen);
    }
    let mut by_name = FastMap::with_capacity_and_hasher(declarations.len(), FastHash::default());
    for (at, declaration) in declarations.iter().enumerate() {
        if by_name.insert(declaration.name, at).is_some() {
            return Err(JournalError::ChannelDeclaredTwice {
                name: declaration.name,
            });
        }
    }
    let channels = declarations
        .iter()
        .map(|declaration| JournalChannel {
            name: declaration.name,
            module: declaration.module,
            level: AtomicU8::new(declaration.level.number()),
            declared: declaration.level,
            origin: declaration.origin,
        })
        .collect();
    TABLE
        .set(ChannelTable { channels, by_name })
        .map_err(|_| JournalError::ChannelsAlreadyFrozen)?;
    bump_levels_version();
    Ok(())
}

/// Sets the level of one channel (`journal.level.<channel>`, immediate). Off the frame: the
/// facade calls it when the setting changes.
pub fn set_channel_level(name: &str, level: JournalLevel) -> Result<(), JournalError> {
    let channel = TABLE
        .get()
        .and_then(|table| table.by_name.get(name).map(|&at| &table.channels[at]))
        .ok_or(JournalError::ChannelUnknown)?;
    // The sites take their decision again only when the level changed.
    if channel.level.swap(level.number(), Ordering::Relaxed) != level.number() {
        bump_levels_version();
    }
    Ok(())
}

/// The channels and their levels in force (`journal.channel.list`); none before the freeze.
pub fn channels() -> &'static [JournalChannel] {
    TABLE.get().map_or(&[], |table| &table.channels)
}

/// Sets the level of the channels the table does not hold.
pub(crate) fn set_unlisted_level(level: JournalLevel) {
    if UNLISTED_LEVEL.swap(level.number(), Ordering::Relaxed) != level.number() {
        bump_levels_version();
    }
}

/// The version of the levels, as a site's gate compares it.
#[inline]
pub(crate) fn levels_version() -> u64 {
    LEVELS_VERSION.load(Ordering::Relaxed)
}

/// The version of the levels, read before the levels it stamps: a level written before a
/// version is seen with it.
pub(crate) fn levels_version_for_reading() -> u64 {
    LEVELS_VERSION.load(Ordering::Acquire)
}

/// The level in force of the channel `name`. Never allocates.
pub(crate) fn level_of(name: &str) -> JournalLevel {
    let listed = TABLE.get().and_then(|table| {
        table
            .by_name
            .get(name)
            .map(|&at| table.channels[at].level())
    });
    listed.unwrap_or_else(|| level_in(&UNLISTED_LEVEL))
}

/// Bumps the version after a level changed, so that every site takes its decision again.
fn bump_levels_version() {
    LEVELS_VERSION.fetch_add(1, Ordering::Release);
}
