//! The memory of the control group of the process under Linux and Android: its limit and its
//! stall shares, read only in the group proven its own (`own_groups`). Built for the tests on
//! every system, on trees of files.

use std::path::{Path, PathBuf};

use super::psi::{StallShares, memory_stat_value, parse_stall_shares, working_free_bytes};
use crate::own_groups::OwnGroups;
use crate::system_reads::{GroupFolder, GroupHierarchy, MEMORY_CONTROLLER, process_groups};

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
/// The memory counts of a group, in its folder.
const GROUP_STAT_FILE: &str = "memory.stat";
/// The pressure file of a group of the unified hierarchy, in its folder.
const GROUP_PRESSURE_FILE: &str = "memory.pressure";

/// The limit put on the memory of the process by its group and those above it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MemoryLimit {
    /// The smallest limit.
    pub(crate) bytes: u64,
    /// The least memory left under one of the limits.
    free_bytes: u64,
    /// The memory counts of the process's own group, and the key of its inactive file cache.
    stat: (PathBuf, &'static str),
}

impl MemoryLimit {
    /// The memory left for work: the inactive file cache, which the kernel reclaims before
    /// anyone stalls, counts as free.
    pub(crate) fn working_free(&self) -> u64 {
        let (path, key) = &self.stat;
        let inactive_file = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| memory_stat_value(&text, key))
            .unwrap_or(0);
        working_free_bytes(self.free_bytes, inactive_file, self.bytes)
    }
}

/// The limit of the memory of the process, whose groups are `groups`, the text of
/// `/proc/self/cgroup`, on a machine of `total_bytes`: under the first hierarchy when it holds
/// the memory controller, else under the unified one. `Ok(None)`: no limit. `Err`: no folder is
/// proven to be the group, with the reason.
pub(crate) fn memory_limit(
    own: &mut OwnGroups,
    groups: &str,
    roots: MemoryRoots<'_>,
    total_bytes: u64,
) -> Result<Option<MemoryLimit>, &'static str> {
    let groups = process_groups(groups);
    let (hierarchy, group, root, files) = match (groups.memory, groups.unified) {
        (Some(group), _) => (
            GroupHierarchy::Legacy(MEMORY_CONTROLLER),
            group,
            roots.legacy,
            LEGACY_FILES,
        ),
        (None, Some(group)) => (GroupHierarchy::Unified, group, roots.unified, UNIFIED_FILES),
        (None, None) => return Ok(None),
    };
    own.find(hierarchy, group, root)
        .map(|found| tightest_limit(&found, files, total_bytes))
        .map_err(|unproven| unproven.reason())
}

/// The tightest limit of the group `own` and of those above it. A group without the file of the
/// limit (the root of the hierarchy), or whose limit is past the memory of the machine, bounds
/// nothing.
fn tightest_limit(own: &GroupFolder, files: MemoryFiles, total_bytes: u64) -> Option<MemoryLimit> {
    let number =
        |path: PathBuf| -> Option<u64> { std::fs::read_to_string(path).ok()?.trim().parse().ok() };
    own.up_to_the_mount()
        .filter_map(|at| {
            // `max`, no limit, is no number.
            let limit = number(at.join(files.limit)).filter(|limit| *limit <= total_bytes)?;
            let used = number(at.join(files.usage)).unwrap_or(0);
            Some((limit, limit.saturating_sub(used)))
        })
        .reduce(|(limit, free), (above, free_above)| (limit.min(above), free.min(free_above)))
        .map(|(bytes, free_bytes)| MemoryLimit {
            bytes,
            free_bytes,
            stat: (own.folder.join(GROUP_STAT_FILE), files.inactive_file),
        })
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
        assert!(memory_limit(&mut own, groups, roots, total).is_err());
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
        let Ok(Some(limit)) = memory_limit(&mut own, groups, roots, total) else {
            panic!("the limit of the group is read");
        };
        assert_eq!(limit.bytes, 1024 * MIB);
        assert_eq!(limit.working_free(), 224 * MIB);
        assert_eq!(
            stall_shares(&mut own, groups, roots),
            parse_stall_shares(&pressure(2))
        );
        // A limit past the memory of the machine bounds nothing; no group named, no limit.
        assert_eq!(memory_limit(&mut own, groups, roots, 512 * MIB), Ok(None));
        assert_eq!(memory_limit(&mut own, "", roots, total), Ok(None));
    }
}
