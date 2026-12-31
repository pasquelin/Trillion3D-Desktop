//! The memory of the control group of the process under Linux and Android: its limit and its
//! stall shares, read only in the group proven its own (`own_groups`). Built for the tests on
//! every system, on trees of files.

use std::path::{Path, PathBuf};

use super::psi::{StallShares, memory_stat_value, parse_stall_shares, working_free_bytes};
use crate::own_groups::OwnGroups;
use crate::system_reads::{
    GroupFolder, GroupHierarchy, LIMIT_UNREAD, MEMORY_CONTROLLER, process_groups, read_limit_file,
};

/// Where the files are usually found.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MemoryRoots<'a> {
    /// The mount of the unified hierarchy.
    pub(crate) unified: &'a str,
    /// The mount of the memory controller of the first hierarchy.
    pub(crate) legacy: &'a str,
    /// The pressure file of the whole system.
    pub(crate) system_stall: &'a str,
}

/// Fixed (format): the files of the memory of a group under one hierarchy.
#[derive(Clone, Copy, Debug)]
struct MemoryFiles {
    limit: &'static str,
    usage: &'static str,
    /// The key of the inactive file cache in `memory.stat`, the group's subtree included.
    inactive_file: &'static str,
}

const UNIFIED_FILES: MemoryFiles = MemoryFiles {
    limit: "memory.max",
    usage: "memory.current",
    inactive_file: "inactive_file",
};
const LEGACY_FILES: MemoryFiles = MemoryFiles {
    limit: "memory.limit_in_bytes",
    usage: "memory.usage_in_bytes",
    inactive_file: "total_inactive_file",
};
/// Fixed (format): the text of a limit of the unified hierarchy that bounds nothing.
const NO_LIMIT: &str = "max";
/// The memory counts of a group, in its folder.
const GROUP_STAT_FILE: &str = "memory.stat";
/// The pressure file of a group of the unified hierarchy, in its folder.
const GROUP_PRESSURE_FILE: &str = "memory.pressure";

/// The limit put on the memory of the process by its group and those above it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MemoryLimit {
    /// The smallest limit.
    pub(crate) bytes: u64,
    /// The least memory left under one of the limits; `None`: what a group uses did not read.
    free_bytes: Option<u64>,
    /// The memory counts of the process's own group, and the key of its inactive file cache.
    stat: (PathBuf, &'static str),
}

impl MemoryLimit {
    /// The memory left for work: the inactive file cache, which the kernel reclaims before
    /// anyone stalls, counts as free. `None`: what the group uses did not read.
    pub(crate) fn working_free(&self) -> Option<u64> {
        let free_bytes = self.free_bytes?;
        let (path, key) = &self.stat;
        let inactive_file = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| memory_stat_value(&text, key))
            .unwrap_or(0);
        Some(working_free_bytes(free_bytes, inactive_file, self.bytes))
    }
}

/// What the control groups of the process say of its memory.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct GroupMemory {
    /// The tightest limit read; `None`: none read.
    pub(crate) limit: Option<MemoryLimit>,
    /// Why a tighter limit than `limit` may hold, not known by this reading; `None`: every limit
    /// was read.
    pub(crate) unknown: Option<&'static str>,
}

impl GroupMemory {
    /// No limit read, and why.
    pub(crate) const fn unknown(reason: &'static str) -> Self {
        Self {
            limit: None,
            unknown: Some(reason),
        }
    }
}

/// The limit of the memory of the process, whose groups are `groups`, the text of
/// `/proc/self/cgroup`, on a machine of `total_bytes`: under the first hierarchy when it holds
/// the memory controller, else under the unified one. Not known when no folder is proven to be
/// the group, or when the file of a limit does not read.
pub(crate) fn memory_limit(
    own: &mut OwnGroups,
    groups: &str,
    roots: MemoryRoots<'_>,
    total_bytes: u64,
) -> GroupMemory {
    let groups = process_groups(groups);
    let (hierarchy, group, root, files) = match (groups.memory, groups.unified) {
        (Some(group), _) => (
            GroupHierarchy::Legacy(MEMORY_CONTROLLER),
            group,
            roots.legacy,
            LEGACY_FILES,
        ),
        (None, Some(group)) => (GroupHierarchy::Unified, group, roots.unified, UNIFIED_FILES),
        (None, None) => return GroupMemory::default(),
    };
    match own.find(hierarchy, group, root) {
        Ok(found) => tightest_limit(&found, files, total_bytes),
        Err(unproven) => GroupMemory::unknown(unproven.reason()),
    }
}

/// The limit the file `path` holds, in bytes; `Ok(None)`: the group puts none. `Err`: the file
/// is there and gives no limit that can be read.
fn limit_bytes(path: &Path) -> Result<Option<u64>, &'static str> {
    let Some(text) = read_limit_file(path)? else {
        return Ok(None);
    };
    match text.trim() {
        NO_LIMIT => Ok(None),
        number => number.parse().map(Some).map_err(|_| LIMIT_UNREAD),
    }
}

/// The tightest limit of the group `own` and of those above it. A group without the file of the
/// limit (the root of the hierarchy), or whose limit is past the memory of the machine, bounds
/// nothing; one whose file does not read may, and the limits of the others still do.
fn tightest_limit(own: &GroupFolder, files: MemoryFiles, total_bytes: u64) -> GroupMemory {
    let mut unknown = None;
    let limit = own
        .up_to_the_mount()
        .filter_map(|at| {
            let limit = limit_bytes(&at.join(files.limit)).unwrap_or_else(|reason| {
                unknown = Some(reason);
                None
            });
            let limit = limit.filter(|limit| *limit <= total_bytes)?;
            let used: Option<u64> = std::fs::read_to_string(at.join(files.usage))
                .ok()
                .and_then(|text| text.trim().parse().ok());
            Some((limit, used.map(|used| limit.saturating_sub(used))))
        })
        .reduce(|(limit, free), (above, free_above)| {
            let free = free.zip(free_above).map(|(free, above)| free.min(above));
            (limit.min(above), free)
        })
        .map(|(bytes, free_bytes)| MemoryLimit {
            bytes,
            free_bytes,
            stat: (own.folder.join(GROUP_STAT_FILE), files.inactive_file),
        });
    GroupMemory { limit, unknown }
}

/// The stall shares of the memory: those of the process's group under the unified hierarchy,
/// else the system's; `None` without pressure stall information.
pub(crate) fn stall_shares(
    own: &mut OwnGroups,
    groups: &str,
    roots: MemoryRoots<'_>,
) -> Option<StallShares> {
    let shares = |path: &Path| parse_stall_shares(&std::fs::read_to_string(path).ok()?);
    process_groups(groups)
        .unified
        .and_then(|group| own.find(GroupHierarchy::Unified, group, roots.unified).ok())
        .and_then(|found| shares(&found.folder.join(GROUP_PRESSURE_FILE)))
        .or_else(|| shares(Path::new(roots.system_stall)))
}

#[cfg(test)]
mod tests {
    use t3dd_base::MIB;
    use t3dd_base::test_support::{TestFolder, write_file};

    use super::*;

    /// The text of a pressure file whose shares over ten seconds are all `percent`.
    fn pressure(percent: u32) -> String {
        format!(
            "some avg10={percent}.00 avg60=0.00 avg300=0.00 total=0\n\
             full avg10={percent}.00 avg60=0.00 avg300=0.00 total=0\n"
        )
    }

    /// A container that reads the names of the host, the process in a group below its root: the
    /// limit, the counts and the stall shares are those of the group that lists the process,
    /// with the limit of the group above; never those of the group that bears the name.
    #[test]
    fn the_memory_is_read_only_in_a_group_proven_its_own() {
        let tree = TestFolder::new("t3dd_alloc_proven_memory");
        let write = |path: &str, text: &str| write_file(&tree.path().join(path), text);
        let unified = tree.path().join("unified");
        let system = tree.path().join("pressure");
        let (Some(unified), Some(system_stall)) = (unified.to_str(), system.to_str()) else {
            panic!("the folder of the test is text");
        };
        let roots = MemoryRoots {
            unified,
            legacy: unified,
            system_stall,
        };
        let total = 4096 * MIB;
        write("pressure", &pressure(1));
        // The group that bears the name: tighter, and under pressure.
        write("unified/docker/abc/cgroup.procs", "1\n");
        write("unified/docker/abc/memory.max", "1048576\n");
        write("unified/docker/abc/memory.pressure", &pressure(90));
        // The process's own, below the root of the container.
        write("unified/memory.max", &format!("{}\n", 1024 * MIB));
        write("unified/memory.current", &format!("{}\n", 900 * MIB));
        write("unified/init.scope/memory.max", "max\n");
        write("unified/init.scope/memory.pressure", &pressure(2));
        write(
            "unified/init.scope/memory.stat",
            &format!("inactive_file {}\n", 100 * MIB),
        );
        let groups = "0::/docker/abc\n";
        // Nothing proves a group: no limit is taken, the reason said; the system's stall shares.
        let mut own = OwnGroups::default();
        let unproven = memory_limit(&mut own, groups, roots, total);
        assert!(unproven.limit.is_none() && unproven.unknown.is_some());
        assert_eq!(
            stall_shares(&mut own, groups, roots),
            parse_stall_shares(&pressure(1))
        );
        // The group that lists the process.
        write(
            "unified/init.scope/cgroup.procs",
            &format!("{}\n", std::process::id()),
        );
        let mut own = OwnGroups::default();
        let GroupMemory {
            limit: Some(limit),
            unknown: None,
        } = memory_limit(&mut own, groups, roots, total)
        else {
            panic!("the limit of the group is read");
        };
        assert_eq!(limit.bytes, 1024 * MIB);
        assert_eq!(limit.working_free(), Some(224 * MIB));
        assert_eq!(
            stall_shares(&mut own, groups, roots),
            parse_stall_shares(&pressure(2))
        );
        // A limit past the memory of the machine bounds nothing; no group named, no limit.
        for (groups, total) in [(groups, 512 * MIB), ("", total)] {
            let none = memory_limit(&mut own, groups, roots, total);
            assert_eq!(none, GroupMemory::default());
        }
    }

    /// The file of a limit that is there and does not read (a folder stands in its place, or its
    /// text is no limit) is a limit not known, never none, under either hierarchy; the limit of
    /// the group above, read, still bounds. A use that does not read leaves no memory known free.
    #[test]
    fn a_limit_file_that_does_not_read_is_not_an_absent_limit() {
        let total = 4096 * MIB;
        for (name, groups, files) in [
            ("unified", "0::/games/game\n", UNIFIED_FILES),
            ("legacy", "4:memory:/games/game\n", LEGACY_FILES),
        ] {
            let tree = TestFolder::new(&format!("t3dd_alloc_unread_limit_{name}"));
            let write = |path: &str, text: &str| write_file(&tree.path().join(path), text);
            let Some(root) = tree.path().to_str() else {
                panic!("the folder of the test is text");
            };
            let roots = MemoryRoots {
                unified: root,
                legacy: root,
                system_stall: root,
            };
            let read = || memory_limit(&mut OwnGroups::default(), groups, roots, total);
            write(
                "games/game/cgroup.procs",
                &format!("{}\n", std::process::id()),
            );
            // No file at any level: no limit.
            assert_eq!(read(), GroupMemory::default(), "{name}");
            let limit = format!("games/game/{}", files.limit);
            write(&format!("{limit}/unreadable"), "");
            assert_eq!(read(), GroupMemory::unknown(LIMIT_UNREAD), "{name}");
            // The group above is read: it bounds, and the limit below stays not known.
            write(
                &format!("games/{}", files.limit),
                &format!("{}\n", 1024 * MIB),
            );
            let above = read();
            assert_eq!(above.unknown, Some(LIMIT_UNREAD), "{name}");
            let Some(bound) = above.limit else {
                panic!("the limit of the group above is read: {name}");
            };
            assert_eq!(bound.bytes, 1024 * MIB, "{name}");
            // What the group above uses is not there: nothing says how much is free.
            assert_eq!(bound.working_free(), None, "{name}");
            let in_place = tree.path().join(&limit);
            if let Err(error) = std::fs::remove_dir_all(&in_place) {
                panic!("the folder of the test is removed: {error}");
            }
            write(&limit, "no limit of any kernel\n");
            assert_eq!(read().unknown, Some(LIMIT_UNREAD), "{name}");
        }
    }
}
