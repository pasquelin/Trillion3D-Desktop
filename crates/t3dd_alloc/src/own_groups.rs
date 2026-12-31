//! The control group of the process under Linux and Android, proven to be its own: the one rule
//! the memory (this crate) and the processors (`t3dd_topology`) read their limits by. A folder
//! that only bears the name of the group may be another's, in a container that reads the names
//! of the host: nothing is read there. Built on every system but the web, for its tests, which
//! run on trees of files.

use std::path::{Component, Path, PathBuf};

use crate::system_reads::{GroupFolder, GroupHierarchy, GroupMount, group_folders, group_mounts};

/// Fixed (format): the file of a group of either hierarchy that lists its processes, one
/// number a line.
const GROUP_PROCESSES: &str = "cgroup.procs";

/// Fixed (format): the file of a group of the unified hierarchy that lists its threads, one
/// number a line.
const GROUP_THREADS: &str = "cgroup.threads";

/// Why no folder is proven to be the group of the process: its limits are not known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupUnproven {
    /// No mount of the hierarchy can be seen.
    NoMount,
    /// The hierarchy is mounted, and no folder of it is proven to be the group.
    NotFound,
}

impl GroupUnproven {
    /// The reason, for a person.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NoMount => {
                "no mount of the control groups of the process can be seen: a limit put on it is not known"
            }
            Self::NotFound => {
                "no folder of the control groups is proven to be that of the process: its limits are not known"
            }
        }
    }
}

/// The groups of the process found by one reader, kept from one reading to the next: the folders
/// are walked once for a group, and again only when its proof falls, the process moved or the
/// mounts changed.
#[derive(Debug, Default)]
pub struct OwnGroups {
    mounts: Vec<GroupMount>,
    kept: Vec<KeptGroup>,
}

/// What was found for the group of one hierarchy.
#[derive(Debug)]
struct KeptGroup {
    hierarchy: GroupHierarchy,
    usual_root: String,
    /// Its path, from `/proc/self/cgroup`.
    group: String,
    /// `None`: every folder was walked, none is proven.
    found: Option<GroupFolder>,
}

impl OwnGroups {
    /// Takes `mountinfo`, the text of `/proc/self/mountinfo` now: mounts that changed make every
    /// group looked for again. `None`, the file did not read: the mounts known are kept.
    pub fn take_mounts(&mut self, mountinfo: Option<&str>) {
        let Some(mounts) = mountinfo.map(group_mounts) else {
            return;
        };
        if mounts != self.mounts {
            self.mounts = mounts;
            self.kept.clear();
        }
    }

    /// The folder of the process's group `group` (its path from `/proc/self/cgroup`) in
    /// `hierarchy`, proven its own, and the mount it lies under, so that each folder between the
    /// two is a group above it (`GroupFolder::up_to_the_mount`). Looked for among
    /// `group_folders`, by the first proof that holds:
    ///
    /// 1. the folder lists the process (`lists_this_process`);
    /// 2. a mount the kernel lists names the folder, and nothing there says otherwise: its own
    ///    folder may be missing (a group just made, a view of the folders that lags), the limit
    ///    of a group above it still holds;
    /// 3. a folder below one of the mounts lists the process: a process moved into a group of
    ///    its container, which reads the names of the host.
    ///
    /// The one found is kept while its proof holds. None found, the two first proofs are tried at
    /// each call; the folders are not walked again for the same group.
    pub fn find(
        &mut self,
        hierarchy: GroupHierarchy,
        group: &str,
        usual_root: &str,
    ) -> Result<GroupFolder, GroupUnproven> {
        let place = self
            .kept
            .iter()
            .position(|kept| kept.hierarchy == hierarchy && kept.usual_root == usual_root);
        let kept = place
            .map(|at| self.kept.swap_remove(at))
            .filter(|kept| kept.group == group);
        let walked_for_nothing = kept.as_ref().is_some_and(|kept| kept.found.is_none());
        let still_proven = kept.and_then(|kept| kept.found).filter(proof_still_holds);
        let folders = group_folders(&self.mounts, hierarchy, group, usual_root);
        let found = still_proven
            .or_else(|| proven_by_its_name(&folders))
            .or_else(|| {
                if walked_for_nothing {
                    None
                } else {
                    proven_by_a_walk(&folders)
                }
            });
        self.kept.push(KeptGroup {
            hierarchy,
            usual_root: usual_root.to_owned(),
            group: group.to_owned(),
            found: found.clone(),
        });
        found.ok_or_else(|| {
            if folders.iter().any(|folder| folder.mount.exists()) {
                GroupUnproven::NotFound
            } else {
                GroupUnproven::NoMount
            }
        })
    }
}

/// Whether the proof `found` was found by still holds: it lists the process, or its lists do not
/// read now and what told it is still there, the mount that names it or the folder that listed
/// the process: a reading that fails once loses no group.
fn proof_still_holds(found: &GroupFolder) -> bool {
    lists_this_process(&found.folder).unwrap_or_else(|| {
        if found.named_by_mount {
            found.mount.exists()
        } else {
            found.folder.is_dir()
        }
    })
}

/// The first of `folders` that lists the process, else the first a mount names that says nothing
/// otherwise.
fn proven_by_its_name(folders: &[GroupFolder]) -> Option<GroupFolder> {
    let listed = folders
        .iter()
        .find(|found| lists_this_process(&found.folder) == Some(true));
    listed
        .or_else(|| {
            folders.iter().find(|found| {
                found.named_by_mount
                    && found.mount.exists()
                    && !leaves_its_mount(&found.folder)
                    && lists_this_process(&found.folder).is_none()
            })
        })
        .cloned()
}

/// The first folder under the mounts of `folders` that lists the process.
fn proven_by_a_walk(folders: &[GroupFolder]) -> Option<GroupFolder> {
    folders.iter().find_map(|under| {
        Some(GroupFolder {
            mount: under.mount.clone(),
            folder: folder_listing_this_process(&under.mount)?,
            named_by_mount: false,
        })
    })
}

/// Whether the path of a group goes up (`..`): the group lies out of the root the process sees,
/// and no folder of the mount is above it.
fn leaves_its_mount(folder: &Path) -> bool {
    folder.components().any(|part| part == Component::ParentDir)
}

/// The first folder, `group` or one below it, that lists this process. Links are not followed:
/// the groups are folders.
fn folder_listing_this_process(group: &Path) -> Option<PathBuf> {
    if lists_this_process(group) == Some(true) {
        return Some(group.to_owned());
    }
    std::fs::read_dir(group)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .find_map(|entry| folder_listing_this_process(&entry.path()))
}

/// Whether the group of the folder `group` lists this process among its own; `None` when neither
/// list reads. A threaded group refuses the reading of its processes (`EOPNOTSUPP`: they belong
/// to the group its threads come from) and lists its threads: the main thread, whose number is
/// the process's, is the one `/proc/self/cgroup` names the group of.
fn lists_this_process(group: &Path) -> Option<bool> {
    let this = std::process::id();
    let listed = std::fs::read_to_string(group.join(GROUP_PROCESSES))
        .or_else(|_| std::fs::read_to_string(group.join(GROUP_THREADS)))
        .ok()?;
    Some(
        listed
            .lines()
            .any(|line| line.trim().parse::<u32>() == Ok(this)),
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{TestFolder, write_file};

    use super::*;

    /// A group of a container that reads the names of the host, found by a walk, is kept: the
    /// folders are not walked again while it lists the process; walked again once it does not.
    /// None found, the folders are walked again only for another group.
    #[test]
    fn a_group_found_is_kept_until_its_proof_falls() {
        let tree = TestFolder::new("t3dd_alloc_kept_group");
        let root = tree.path().join("unified");
        let here = format!("{}\n", std::process::id());
        let list = |group: &str, text: &str| {
            write_file(&root.join(group).join(GROUP_PROCESSES), text);
        };
        let Some(usual) = root.to_str() else {
            panic!("the folder of the test is text");
        };
        let mut own = OwnGroups::default();
        let mut find = |group: &str| {
            own.find(GroupHierarchy::Unified, group, usual)
                .map(|found| found.folder)
        };
        assert_eq!(find("/docker/abc"), Err(GroupUnproven::NoMount));
        // Mounted, and listed nowhere.
        list("first", "1\n");
        assert_eq!(find("/docker/one"), Err(GroupUnproven::NotFound));
        // Listed below since, the same group named: the folders are not walked again.
        list("first", &here);
        assert_eq!(find("/docker/one"), Err(GroupUnproven::NotFound));
        // Another group named: walked, and found.
        assert_eq!(find("/docker/abc"), Ok(root.join("first")));
        // A second folder lists the process, at the root, where a search would look first: the
        // one found is kept.
        list("", &here);
        assert_eq!(find("/docker/abc"), Ok(root.join("first")));
        // Its lists do not read for once: kept, though the folder at the root lists the process.
        let first = root.join("first").join(GROUP_PROCESSES);
        assert!(std::fs::remove_file(&first).is_ok());
        assert_eq!(find("/docker/abc"), Ok(root.join("first")));
        // Its proof falls: looked for again.
        list("first", "1\n");
        assert_eq!(find("/docker/abc"), Ok(root.clone()));
    }

    /// The mounts that do not read for once keep the group they named; read without it, they name
    /// it no more.
    #[test]
    fn mounts_that_do_not_read_keep_the_group_found() {
        let tree = TestFolder::new("t3dd_alloc_kept_mounts");
        let mount = tree.path().join("moved");
        write_file(&mount.join("game").join("memory.max"), "max\n");
        let usual = tree.path().join("usual");
        let (Some(at), Some(usual)) = (mount.to_str(), usual.to_str()) else {
            panic!("the folder of the test is text");
        };
        let mountinfo = format!("30 24 0:26 / {at} rw - cgroup2 cgroup2 rw\n");
        let mut own = OwnGroups::default();
        let mut find = |mountinfo: Option<&str>| {
            own.take_mounts(mountinfo);
            own.find(GroupHierarchy::Unified, "/game", usual)
                .map(|found| found.folder)
        };
        assert_eq!(find(Some(&mountinfo)), Ok(mount.join("game")));
        assert_eq!(find(None), Ok(mount.join("game")));
        assert_eq!(find(Some("")), Err(GroupUnproven::NoMount));
    }
}
