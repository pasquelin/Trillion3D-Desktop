//! The kept copies of the files a command replaces, removes or gives up
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4.1): in the reserve, under
//! `copies/<root>/<path>/`, each named by its number, why it was kept and the group of the call that
//! kept it. A group holds every copy one call kept, and its order: that of the date, never behind a
//! copy met before, so that it survives a restart. A group of several files says them in
//! `groups/<group>`, so that a copy gone under `persist.backups_kept` is named and the group never
//! put back by halves. A copy of an older version of the engine is named by its number alone: a
//! version replaced, of no group.

use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{NS_PER_MS, UtcClock};

use crate::codes;
use crate::error::CommandError;
use crate::persist::{
    BATCH_NUMBER_DIGITS_MOST, COPIES_FOLDER, FileWrite, PersistOptions, StorageCalls, StorageError,
    StoragePath, StorageReads, StorageRoot, TOKEN_DIGITS, bad_path, copies_folder, io,
    sync_parents,
};
use crate::settings::PersistSync;

/// Fixed (format): the digits of the number of a kept copy, so that copies sort by name.
const COPY_DIGITS: usize = 8;
/// Fixed (format): the hexadecimal digits of the order of a group, a `u64` written whole.
const ORDER_DIGITS: usize = 2 * size_of::<u64>();
/// The folder of the lists of the files of the groups, under the reserve.
const GROUPS_FOLDER: &str = "groups";
/// The first line of the list of the files of a group: its format.
const GROUP_FORMAT: &str = "t3dd.copy-group.v1";
/// What begins the line of a file in the list of a group.
const GROUP_FILE: &str = "file\t";

/// The most bytes of the name of a kept copy (`<number>-<origin>-<order>-b<token>-<number>`).
pub(crate) const COPY_NAME_BYTES_MOST: usize = COPY_DIGITS
    + "-".len()
    + CopyOrigin::Discarded.as_str().len()
    + "-".len()
    + ORDER_DIGITS
    + "-b".len()
    + TOKEN_DIGITS
    + "-".len()
    + BATCH_NUMBER_DIGITS_MOST;

/// Why a copy was kept.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyOrigin {
    /// A write put another version in its place.
    Replaced,
    /// Its file was removed.
    Removed,
    /// What it holds was given up, never written anywhere else.
    Discarded,
}

impl CopyOrigin {
    /// Fixed (structure): every origin, whose words the names of the copies write.
    const ALL: [Self; 3] = [Self::Replaced, Self::Removed, Self::Discarded];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Replaced => "replaced",
            Self::Removed => "removed",
            Self::Discarded => "discarded",
        }
    }
}

/// The copies one call kept together: its batch, and its order among the groups of the reserve. Its
/// text, `<order>-<batch>`, sorts by order.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct CopyGroup {
    order: u64,
    batch: String,
}

impl CopyGroup {
    /// The group of `batch`, now: its order the date in milliseconds, past `after` and past every
    /// group this process drew, whatever the clock of the system does.
    pub(crate) fn drawn(batch: String, after: u64) -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let now = u64::try_from(UtcClock::now().0).unwrap_or(0) / NS_PER_MS;
        let least = now.max(after.saturating_add(1));
        let past = |last: u64| least.max(last.saturating_add(1));
        let last = LAST.update(Ordering::Relaxed, Ordering::Relaxed, past);
        Self {
            order: past(last),
            batch,
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Option<Self> {
        let (order, batch) = text.split_once('-')?;
        let written = order.len() == ORDER_DIGITS
            && batch.starts_with('b')
            && batch
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        written.then_some(())?;
        Some(Self {
            order: u64::from_str_radix(order, 16).ok()?,
            batch: batch.to_owned(),
        })
    }

    /// Its order: a greater one was kept later.
    pub fn order(&self) -> u64 {
        self.order
    }

    /// The file that lists its files.
    fn list_path(&self) -> Option<StoragePath> {
        StoragePath::new(StorageRoot::Backup, &format!("{GROUPS_FOLDER}/{self}"))
    }
}

impl fmt::Display for CopyGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:0ORDER_DIGITS$x}-{}", self.order, self.batch)
    }
}

/// What the name of a kept copy says.
#[derive(Clone, PartialEq, Eq, Debug)]
struct CopyName {
    number: u64,
    kept: Option<(CopyOrigin, CopyGroup)>,
}

impl CopyName {
    /// Reads the name of a file of the reserve: `None` for one that is no copy of ours.
    fn parse(name: &str) -> Option<Self> {
        let (number, rest) = match name.split_once('-') {
            Some((number, rest)) => (number, Some(rest)),
            None => (name, None),
        };
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let kept = match rest {
            None => None,
            Some(rest) => {
                let (word, group) = rest.split_once('-')?;
                let origin = CopyOrigin::ALL
                    .into_iter()
                    .find(|origin| origin.as_str() == word)?;
                Some((origin, CopyGroup::parse(group)?))
            }
        };
        Some(Self {
            number: number.parse().ok()?,
            kept,
        })
    }
}

impl fmt::Display for CopyName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:0COPY_DIGITS$}", self.number)?;
        match &self.kept {
            Some((origin, group)) => write!(f, "-{}-{group}", origin.as_str()),
            None => Ok(()),
        }
    }
}

/// A kept copy of a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptCopy {
    /// The file it is a copy of.
    pub path: StoragePath,
    /// Where the copy is.
    pub copy: StoragePath,
    /// Its rank among the copies of its file, 1 the most recent.
    pub rank: u32,
    /// Why it was kept.
    pub origin: CopyOrigin,
    /// The group it was kept in: none for a copy of an older version of the engine.
    pub group: Option<CopyGroup>,
}

/// The copies a group still holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GroupCopies {
    /// The copy of each of its files, its oldest when a call kept several: what the file held
    /// before the call.
    pub copies: Vec<KeptCopy>,
    /// The files whose copy is gone: the group is incomplete.
    pub missing: Vec<StoragePath>,
}

/// The copies a call kept of what it gives up.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct KeptCopies {
    /// Each copy, in the order of the files given.
    pub copies: Vec<StoragePath>,
    /// Their group: none when no file was given.
    pub group: Option<CopyGroup>,
    /// The old copies that could not be removed: a warning.
    pub copies_left: Vec<StoragePath>,
}

/// The kept copies in `folder`, oldest first, each with what its name says.
fn copies_in(
    storage: &mut StorageReads<'_>,
    folder: &StoragePath,
) -> Result<Vec<(StoragePath, CopyName)>, CommandError> {
    let mut copies: Vec<(StoragePath, CopyName)> = storage
        .list(folder)
        .map_err(io)?
        .iter()
        .filter_map(|name| Some((folder.join(name)?, CopyName::parse(name)?)))
        .collect();
    copies.sort_by(|(one, a), (other, b)| {
        let order = |name: &CopyName| name.kept.as_ref().map(|(_, group)| group.order());
        (a.number, order(a), one.file_name()).cmp(&(b.number, order(b), other.file_name()))
    });
    Ok(copies)
}

/// The kept copies of `path`, oldest first.
pub fn copies_of(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
) -> Result<Vec<StoragePath>, CommandError> {
    let folder = copies_folder(path).ok_or_else(|| bad_path(&path.to_text()))?;
    let copies = copies_in(storage, &folder)?;
    Ok(copies.into_iter().map(|(copy, _)| copy).collect())
}

/// The kept copies of `path`, newest first, with what is known of each.
pub fn kept_copies(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
) -> Result<Vec<KeptCopy>, CommandError> {
    let folder = copies_folder(path).ok_or_else(|| bad_path(&path.to_text()))?;
    let copies = copies_in(storage, &folder)?;
    let ranked = (1_u32..).zip(copies.into_iter().rev());
    Ok(ranked
        .map(|(rank, (copy, name))| {
            let (origin, group) = match name.kept {
                Some((origin, group)) => (origin, Some(group)),
                None => (CopyOrigin::Replaced, None),
            };
            KeptCopy {
                path: path.clone(),
                copy,
                rank,
                origin,
                group,
            }
        })
        .collect())
}

/// Every file the reserve keeps a copy of, in the order of their paths.
pub fn files_with_copies(storage: &mut StorageReads<'_>) -> Result<Vec<StoragePath>, CommandError> {
    let mut found = Vec::new();
    for root in StorageRoot::ALL {
        let top = format!("{COPIES_FOLDER}/{}", root.as_str());
        let Some(top) = StoragePath::new(StorageRoot::Backup, &top) else {
            continue;
        };
        // The folders left to read, each with the path of the file whose copies it may hold.
        let mut left: Vec<(StoragePath, String)> = vec![(top, String::new())];
        while let Some((folder, relative)) = left.pop() {
            if let Some(path) = StoragePath::new(root, &relative)
                && !copies_in(storage, &folder)?.is_empty()
            {
                found.push(path);
            }
            for name in storage.list_folders(&folder).map_err(io)? {
                if let Some(inner) = folder.join(&name) {
                    let within = match relative.as_str() {
                        "" => name,
                        _ => format!("{relative}/{name}"),
                    };
                    left.push((inner, within));
                }
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The files `group` says it holds: `None` when it lists none, a group of one file.
fn listed_files(
    storage: &mut StorageReads<'_>,
    group: &CopyGroup,
) -> Result<Option<Vec<StoragePath>>, CommandError> {
    let list = group
        .list_path()
        .ok_or_else(|| bad_path(&group.to_string()))?;
    let bytes = match storage.read(&list) {
        Ok(bytes) => bytes,
        Err(error) if error.not_found => return Ok(None),
        Err(error) => return Err(io(error)),
    };
    let files = core::str::from_utf8(&bytes).ok().and_then(|text| {
        let mut lines = text.lines();
        (lines.next()? == GROUP_FORMAT).then_some(())?;
        lines
            .map(|line| StoragePath::parse(line.strip_prefix(GROUP_FILE)?))
            .collect::<Option<Vec<_>>>()
    });
    match files {
        Some(files) => Ok(Some(files)),
        None => Err(io(StorageError::failed(
            &list,
            "the list of the files of this group cannot be read".to_owned(),
        ))),
    }
}

/// The copies `group` holds: the files its list names, or `file`, the one a group of one file is
/// said to hold, or, unsaid, the one found in the whole reserve.
pub fn copies_of_group(
    storage: &mut StorageReads<'_>,
    group: &CopyGroup,
    file: Option<&StoragePath>,
) -> Result<GroupCopies, CommandError> {
    let listed = listed_files(storage, group)?;
    let named = listed.is_some() || file.is_some();
    let files = match (listed, file) {
        (Some(files), _) => files,
        (None, Some(file)) => vec![file.clone()],
        (None, None) => files_with_copies(storage)?,
    };
    let mut found = GroupCopies::default();
    for path in files {
        let held = kept_copies(storage, &path)?
            .into_iter()
            .rfind(|copy| copy.group.as_ref() == Some(group));
        match held {
            Some(copy) => found.copies.push(copy),
            None if named => found.missing.push(path),
            None => {}
        }
    }
    Ok(found)
}

/// The `count` copies of a file to drop, out of `held`, oldest first, once `group` keeps one more: the
/// oldest, but what a call wrote on its way before what it found. So the copies of a group that stay
/// always hold what the file was before its call, or none does and the group says it is incomplete. The
/// first copy of `group` itself stays whatever `count` asks.
fn dropped_of(
    mut held: Vec<(StoragePath, CopyName)>,
    group: &CopyGroup,
    count: usize,
) -> Vec<StoragePath> {
    let group_at = |copy: &(StoragePath, CopyName)| copy.1.kept.as_ref().map(|(_, of)| of.clone());
    let mut dropped = Vec::new();
    while dropped.len() < count {
        let Some(oldest) = held.first().map(group_at) else {
            break;
        };
        let on_its_way = held
            .iter()
            .skip(1)
            .position(|copy| oldest.is_some() && group_at(copy) == oldest);
        let at = match on_its_way {
            Some(after_the_oldest) => after_the_oldest + 1,
            None if oldest.as_ref() == Some(group) => break,
            None => 0,
        };
        dropped.push(held.remove(at).0);
    }
    dropped
}

/// Where the next kept copy of `path` goes in the group of the call, and the copies to drop to keep
/// `kept` in all.
fn next_copy(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    origin: CopyOrigin,
    kept: u32,
) -> Result<(StoragePath, Vec<StoragePath>), CommandError> {
    let folder = copies_folder(path).ok_or_else(|| bad_path(&path.to_text()))?;
    let existing = copies_in(storage, &folder)?;
    let last = existing.last().map_or(0, |(_, name)| name.number);
    let seen = existing
        .iter()
        .filter_map(|(_, name)| Some(name.kept.as_ref()?.1.order()))
        .max();
    let group = storage.copy_group(seen.unwrap_or(0));
    let name = CopyName {
        number: last.saturating_add(1),
        kept: Some((origin, group.clone())),
    };
    let next = folder
        .join(&name.to_string())
        .ok_or_else(|| bad_path(&path.to_text()))?;
    let keep = usize::try_from(kept).unwrap_or(usize::MAX);
    let drop_count = (existing.len() + 1).saturating_sub(keep);
    Ok((next, dropped_of(existing, &group, drop_count)))
}

/// Keeps a copy of the file `path` in the group of the call, by a link when it can: where it is,
/// and the copies to drop once the call holds (`drop_copies`).
pub(crate) fn keep_copy(
    storage: &mut StorageCalls<'_>,
    path: &StoragePath,
    origin: CopyOrigin,
    kept: u32,
    sync: bool,
) -> Result<(StoragePath, Vec<StoragePath>), CommandError> {
    let (copy, dropped) = next_copy(storage, path, origin, kept)?;
    storage.link_or_copy(path, &copy, sync).map_err(io)?;
    storage.grouped(path);
    Ok((copy, dropped))
}

/// Writes down the files of the group of the call, once a run of copies is kept and before anything
/// is replaced or removed: a group of one file needs no list.
pub(crate) fn list_group(storage: &mut StorageCalls<'_>, sync: bool) -> Result<(), CommandError> {
    let Some((group, files)) = storage.group_to_list() else {
        return Ok(());
    };
    let list = group
        .list_path()
        .ok_or_else(|| bad_path(&group.to_string()))?;
    let mut text = format!("{GROUP_FORMAT}\n");
    for file in &files {
        text.push_str(GROUP_FILE);
        text.push_str(&file.to_text());
        text.push('\n');
    }
    storage.write(&list, text.as_bytes(), sync).map_err(io)?;
    sync_parents(storage, core::iter::once(&list), sync).map_err(io)
}

/// Keeps what `files` hold, given up and written nowhere else, as copies of their paths
/// ([`CopyOrigin::Discarded`]): `backup.restore` writes them there. A file of the reserve alone is
/// written, never one at those paths.
pub fn keep_copies(
    storage: &mut StorageCalls<'_>,
    files: &[FileWrite<'_>],
    options: &PersistOptions,
) -> Result<KeptCopies, CommandError> {
    let sync = options.sync == PersistSync::Full;
    let mut kept = KeptCopies::default();
    let mut dropped_copies = Vec::new();
    for file in files {
        let (copy, dropped) = next_copy(
            storage,
            file.path,
            CopyOrigin::Discarded,
            options.backups_kept,
        )?;
        storage.write(&copy, file.bytes, sync).map_err(io)?;
        storage.grouped(file.path);
        kept.copies.push(copy);
        dropped_copies.extend(dropped);
    }
    list_group(storage, sync)?;
    sync_parents(storage, kept.copies.iter(), sync).map_err(io)?;
    kept.group = group_of_copies(kept.copies.iter().map(Some));
    kept.copies_left = drop_copies(storage, dropped_copies);
    Ok(kept)
}

/// Removes the oldest copies, and the list of a group none of whose copies is left; the copies that
/// stay, which is no failure of the call.
pub(crate) fn drop_copies(
    storage: &mut StorageCalls<'_>,
    dropped: Vec<StoragePath>,
) -> Vec<StoragePath> {
    let mut left = Vec::new();
    // Each group once, whatever the copies it loses: its files are read one by one.
    let mut groups = Vec::new();
    for old in dropped {
        if let Err(error) = storage.remove(&old) {
            left.push(old);
            if error.waiting {
                // Run again from its start once the answer is there.
                return left;
            }
        } else {
            groups.extend(group_of(&old));
        }
    }
    groups.sort_unstable();
    groups.dedup();
    for group in groups {
        if forget_group(storage, &group).is_err_and(|error| error.code() == codes::STORAGE_WAITING)
        {
            return left;
        }
    }
    left
}

/// Removes the list of `group` when no copy of it is left.
fn forget_group(storage: &mut StorageCalls<'_>, group: &CopyGroup) -> Result<(), CommandError> {
    let Some(files) = listed_files(storage, group)? else {
        return Ok(());
    };
    for file in files {
        let held = kept_copies(storage, &file)?;
        if held.iter().any(|copy| copy.group.as_ref() == Some(group)) {
            return Ok(());
        }
    }
    match group.list_path() {
        Some(list) => storage.remove(&list).map_err(io),
        None => Ok(()),
    }
}

/// The group of the kept copy `copy`, as its name says it.
fn group_of(copy: &StoragePath) -> Option<CopyGroup> {
    Some(CopyName::parse(copy.file_name())?.kept?.1)
}

/// The group of the first of `copies` that is there: a call keeps all its copies in one.
pub(crate) fn group_of_copies<'c>(
    copies: impl Iterator<Item = Option<&'c StoragePath>>,
) -> Option<CopyGroup> {
    copies.flatten().find_map(group_of)
}

/// The number of the kept copy `copy`, as its name writes it.
pub(crate) fn number_of_copy(copy: &StoragePath) -> &str {
    let name = copy.file_name();
    name.split_once('-').map_or(name, |(number, _)| number)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name of a copy reads back as it was written, the longest within the room a path keeps for
    /// it, and the number alone of an older version too. Fault this test is made to see: the order of
    /// a group written without its leading zeros, so that a greater one sorts before.
    #[test]
    fn the_name_of_a_copy_reads_back() {
        let group = |order| CopyGroup {
            order,
            batch: format!("b{:x}-{}", u128::MAX, u64::MAX),
        };
        for origin in CopyOrigin::ALL {
            let name = CopyName {
                number: 99_999_999,
                kept: Some((origin, group(u64::MAX))),
            };
            let text = name.to_string();
            assert!(text.len() <= COPY_NAME_BYTES_MOST, "{text}");
            assert_eq!(CopyName::parse(&text), Some(name));
        }
        let old = CopyName {
            number: 7,
            kept: None,
        };
        assert_eq!(CopyName::parse("00000007"), Some(old));
        for no_copy in ["", "a", "7-", "00000007-replaced", "00000007-lost-1-b0-0"] {
            assert_eq!(CopyName::parse(no_copy), None, "{no_copy}");
        }
        // In hexadecimal: one digit, then two.
        assert!(group(0xf).to_string() < group(0x10).to_string());
    }

    /// What a file was before a call outlives what the call wrote on its way, and the first copy of the
    /// call under way is never dropped. Fault this test is made to see: the oldest copies dropped
    /// whatever their group.
    #[test]
    fn what_a_call_found_is_dropped_last() {
        let group = |order| CopyGroup {
            order,
            batch: "b0-0".to_owned(),
        };
        let held = |orders: &[u64]| -> Vec<(StoragePath, CopyName)> {
            (1..)
                .zip(orders)
                .filter_map(|(number, order)| {
                    let name = CopyName {
                        number,
                        kept: Some((CopyOrigin::Replaced, group(*order))),
                    };
                    let path = StoragePath::new(StorageRoot::Backup, &name.to_string())?;
                    Some((path, name))
                })
                .collect()
        };
        for (orders, call, count, expected) in [
            (&[1, 2][..], 3, 1, &["1"][..]),
            (&[1, 1, 1], 2, 1, &["2"]),
            (&[1, 1, 1], 2, 3, &["2", "3", "1"]),
            (&[1, 1], 1, 2, &["2"]),
            (&[1], 1, 1, &[]),
            (&[1, 2, 2], 2, 2, &["1", "3"]),
        ] {
            let dropped = dropped_of(held(orders), &group(call), count);
            let numbers: Vec<_> = dropped
                .iter()
                .map(|copy| number_of_copy(copy).trim_start_matches('0'))
                .collect();
            assert_eq!(numbers, expected, "{orders:?}, {call}, {count}");
        }
    }
}
