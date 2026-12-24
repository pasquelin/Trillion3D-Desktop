//! The readings of the system the foundation shares: the kernel keys of the systems of Apple,
//! and the control groups of the process under Linux and Android, read once here for the
//! memory it may use (this crate) and for the processors it may use (`t3dd_topology`), so
//! that both read the same group. The texts of the control groups are parsed on every system
//! but the web, for their tests, which run on sample texts.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Fixed (format): the fields of a line of `/proc/self/cgroup`, `<id>:<controllers>:<path>`.
const GROUP_LINE_FIELDS: usize = 3;

/// Fixed (format): the number of the unified hierarchy in `/proc/self/cgroup` (`0::<path>`);
/// the hierarchies of the first version are numbered from 1.
const UNIFIED_ID: &str = "0";

/// Fixed (format): the fields of a line of `mountinfo` before the root of the mount: the
/// mount's identifier, its parent's and the device.
const MOUNT_FIELDS_BEFORE_ROOT: usize = 3;

/// Fixed (format): the bytes of an escape in a path of `mountinfo`, a backslash and three
/// octal digits.
const OCTAL_ESCAPE_BYTES: usize = 4;

/// Fixed (math): the base of an octal digit.
const OCTAL_BASE: u8 = 8;

/// Fixed (format): the controller of the memory in the first hierarchy.
pub const MEMORY_CONTROLLER: &str = "memory";

/// Fixed (format): the controller of the processor time in the first hierarchy.
pub const PROCESSOR_CONTROLLER: &str = "cpu";

/// Fixed (format): the controller of the processors allowed in the first hierarchy.
pub const CPUSET_CONTROLLER: &str = "cpuset";

/// Why a limit is not known when a file that holds it does not read.
pub const LIMIT_UNREAD: &str =
    "a limit file of the process's control groups cannot be read: a limit may not be known";

/// The text of the kernel file `path`; `Ok(None)`: its folder is there without it, so that the
/// kernel says it has none. A folder that is not there says nothing: `Err`, as for a file that is
/// there and does not read.
fn read_if_given(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error)
            if error.kind() == ErrorKind::NotFound && path.parent().is_some_and(Path::is_dir) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// The text of `path`, the file of a limit in the folder of a control group: `Ok(None)` without
/// that file, where the group puts no such limit (the root of a hierarchy, a controller the
/// group does not use).
///
/// # Errors
///
/// `LIMIT_UNREAD` when the file is there and does not read, or when the folder of the group is
/// not there (a group removed since it was found, a folder not seen): the group may put a limit.
pub fn read_limit_file(path: &Path) -> Result<Option<String>, &'static str> {
    read_if_given(path).map_err(|_| LIMIT_UNREAD)
}

/// The text of `path`, the file that names the control groups of the process
/// (`/proc/self/cgroup`): empty on a kernel without control groups, where none bounds the
/// process. `None` when it does not read, or when the folder of the process is not there
/// (`/proc` not mounted): a limit may hold.
pub fn read_groups_file(path: &Path) -> Option<String> {
    read_if_given(path).ok().map(Option::unwrap_or_default)
}

/// The groups of the process, from the text of `/proc/self/cgroup` they are taken from,
/// without a copy: the path of each, absent when no line names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessGroups<'a> {
    /// The unified hierarchy (version 2, the line `0::<path>`).
    pub unified: Option<&'a str>,
    /// The memory controller of the first hierarchy.
    pub memory: Option<&'a str>,
    /// The processor controller of the first hierarchy.
    pub processor: Option<&'a str>,
    /// The cpuset controller of the first hierarchy.
    pub cpuset: Option<&'a str>,
}

/// The groups of the process in `text`, the text of `/proc/self/cgroup`, in one pass: each
/// path the first line names, a path that does not start at the root left out.
pub fn process_groups(text: &str) -> ProcessGroups<'_> {
    let mut groups = ProcessGroups::default();
    for line in text.lines() {
        let mut fields = line.splitn(GROUP_LINE_FIELDS, ':');
        let (Some(id), Some(controllers), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let path = path.trim();
        if !path.starts_with('/') {
            continue;
        }
        if id == UNIFIED_ID && controllers.is_empty() {
            groups.unified = groups.unified.or(Some(path));
            continue;
        }
        for controller in controllers.split(',') {
            let slot = match controller {
                MEMORY_CONTROLLER => &mut groups.memory,
                PROCESSOR_CONTROLLER => &mut groups.processor,
                CPUSET_CONTROLLER => &mut groups.cpuset,
                _ => continue,
            };
            *slot = slot.or(Some(path));
        }
    }
    groups
}

/// The hierarchy of control groups a folder of the process's group is looked for in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupHierarchy {
    /// The unified hierarchy (version 2), a `cgroup2` mount.
    Unified,
    /// The controller named of the first hierarchy, a `cgroup` mount with it among its
    /// options.
    Legacy(&'static str),
}

/// A folder where the files of the process's group may be, and the mount it lies under: a
/// walk up from the folder stops there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GroupFolder {
    /// The mount point of the hierarchy.
    pub mount: PathBuf,
    /// The folder of the group.
    pub folder: PathBuf,
    /// Whether a mount the kernel lists names this folder: the group and the root of the mount
    /// are written from the same root, so the folder is the process's group. Else a guess under
    /// the usual mount point, where a group of another may bear the name.
    pub named_by_mount: bool,
}

impl GroupFolder {
    /// The folder of the group, then each above it up to the mount, the mount included.
    pub fn up_to_the_mount(&self) -> impl Iterator<Item = &Path> {
        self.folder
            .ancestors()
            .take_while(|at| at.starts_with(&self.mount))
    }
}

/// A mount of a hierarchy of control groups, one line of `/proc/self/mountinfo`, decoded once.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GroupMount {
    /// Whether it is the unified hierarchy (`cgroup2`); else a mount of the first (`cgroup`).
    unified: bool,
    /// Its options, the controllers of the first hierarchy among them.
    options: String,
    /// The group of the hierarchy at its mount point.
    root: PathBuf,
    /// Its mount point.
    mount: PathBuf,
}

impl GroupMount {
    /// Whether it mounts `hierarchy`.
    fn mounts(&self, hierarchy: GroupHierarchy) -> bool {
        match hierarchy {
            GroupHierarchy::Unified => self.unified,
            GroupHierarchy::Legacy(controller) => {
                !self.unified && self.options.split(',').any(|option| option == controller)
            }
        }
    }
}

/// The mounts of control groups in `mountinfo`, the text of `/proc/self/mountinfo`, read in
/// one pass: every search of a group's folder (`group_folders`) takes this list, never the
/// text again.
pub fn group_mounts(mountinfo: &str) -> Vec<GroupMount> {
    mountinfo
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            // The mount's identifier, its parent's and the device come first.
            let root = fields.nth(MOUNT_FIELDS_BEFORE_ROOT)?;
            let mount_point = fields.next()?;
            // The optional fields end with a lone dash.
            if !fields.by_ref().any(|field| field == "-") {
                return None;
            }
            let unified = match fields.next()? {
                "cgroup2" => true,
                "cgroup" => false,
                _ => return None,
            };
            let _source = fields.next()?;
            let options = fields.next()?;
            Some(GroupMount {
                unified,
                options: options.to_owned(),
                root: PathBuf::from(decode_mount_path(root)),
                mount: PathBuf::from(decode_mount_path(mount_point)),
            })
        })
        .collect()
}

/// The folders where the files of the process's group `group` (a path from
/// `/proc/self/cgroup`) may be, most likely first: through each of `mounts` (`group_mounts`)
/// of `hierarchy` whose root holds the group; then the group pasted under `usual_root`, the
/// usual mount point; then `usual_root` itself, where a container that sees its own group as
/// the root of the mount finds it (Docker under the first hierarchy, or a container sharing
/// the host's group names). The two last lie under `usual_root`. A folder is given once.
pub fn group_folders(
    mounts: &[GroupMount],
    hierarchy: GroupHierarchy,
    group: &str,
    usual_root: &str,
) -> Vec<GroupFolder> {
    let mounted = mounts
        .iter()
        .filter(|mount| mount.mounts(hierarchy))
        .filter_map(|mount| {
            let inside = Path::new(group).strip_prefix(&mount.root).ok()?;
            Some(GroupFolder {
                mount: mount.mount.clone(),
                folder: mount.mount.join(inside),
                named_by_mount: true,
            })
        });
    let mut folders: Vec<GroupFolder> = mounted.collect();
    let usual = PathBuf::from(usual_root);
    for folder in [usual.join(group.trim_start_matches('/')), usual.clone()] {
        if !folders.iter().any(|found| found.folder == folder) {
            folders.push(GroupFolder {
                mount: usual.clone(),
                folder,
                named_by_mount: false,
            });
        }
    }
    folders
}

/// A path of `mountinfo`, whose space, tab, line feed and backslash the kernel writes as
/// three octal digits after a backslash.
fn decode_mount_path(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = if byte == b'\\' {
            bytes
                .get(at + 1..at + OCTAL_ESCAPE_BYTES)
                .and_then(octal_byte)
        } else {
            None
        };
        match escaped {
            Some(value) => {
                decoded.push(value);
                at += OCTAL_ESCAPE_BYTES;
            }
            None => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| field.to_owned())
}

/// The byte three octal digits write.
fn octal_byte(digits: &[u8]) -> Option<u8> {
    digits.iter().try_fold(0_u8, |value, digit| {
        let digit = digit
            .checked_sub(b'0')
            .filter(|digit| *digit < OCTAL_BASE)?;
        value.checked_mul(OCTAL_BASE)?.checked_add(digit)
    })
}

/// The kernel keys of the systems of Apple `sysctl` builds for (not watchOS).
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod kernel {
    use sysctl::{Ctl, CtlValue, Sysctl};

    /// The value of an integer kernel key, whatever width the kernel gives it; `None` for a
    /// negative number or a value that is not an integer. For a key found once and read again
    /// (the pressure of the memory).
    pub(crate) fn integer_of(value: &CtlValue) -> Option<u64> {
        match *value {
            CtlValue::Int(v) | CtlValue::S32(v) => u64::try_from(v).ok(),
            CtlValue::Uint(v) | CtlValue::U32(v) => Some(u64::from(v)),
            CtlValue::Long(v) | CtlValue::S64(v) => u64::try_from(v).ok(),
            CtlValue::Ulong(v) | CtlValue::U64(v) => Some(v),
            CtlValue::U16(v) => Some(u64::from(v)),
            CtlValue::U8(v) => Some(u64::from(v)),
            CtlValue::S16(v) => u64::try_from(v).ok(),
            CtlValue::S8(v) => u64::try_from(v).ok(),
            _ => None,
        }
    }

    /// The integer kernel key `name`, whatever width the kernel gives it; the reason when it
    /// is missing, unreadable, negative or not an integer.
    pub fn kernel_integer(name: &str) -> Result<u64, &'static str> {
        let ctl = Ctl::new(name).map_err(|_| "the kernel key is missing")?;
        let value = ctl.value().map_err(|_| "the kernel key cannot be read")?;
        integer_of(&value).ok_or("the kernel key is not a positive integer")
    }

    /// The text kernel key `name`, when present.
    pub fn kernel_text(name: &str) -> Option<String> {
        match Ctl::new(name).ok()?.value().ok()? {
            CtlValue::String(text) => Some(text),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_kernel_integer_of_every_width() {
            assert!(kernel_integer("hw.pagesize").is_ok_and(|page| page > 0));
            assert_eq!(
                kernel_integer("hw.no_such_key"),
                Err("the kernel key is missing")
            );
            assert_eq!(integer_of(&CtlValue::S8(-1)), None);
            assert_eq!(integer_of(&CtlValue::U16(7)), Some(7));
            assert_eq!(
                integer_of(&CtlValue::S64(i64::MAX)),
                u64::try_from(i64::MAX).ok()
            );
            assert_eq!(integer_of(&CtlValue::String("1".to_owned())), None);
            assert!(kernel_text("kern.ostype").is_some_and(|text| !text.is_empty()));
        }
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub(crate) use kernel::integer_of;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use kernel::{kernel_integer, kernel_text};

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{TestFolder, write_file};

    use super::*;

    /// A kernel file that is not in its folder is one the kernel does not give: no limit, no
    /// group. One that does not read, or whose folder is not there, says nothing.
    #[test]
    fn a_file_the_kernel_does_not_give_is_not_one_that_does_not_read() {
        let tree = TestFolder::new("t3dd_alloc_kernel_files");
        let at = |path: &str| tree.path().join(path);
        write_file(&at("there/other"), "");
        write_file(&at("unreadable/file/inside"), "");
        for (folder, limit, groups) in [
            ("there", Ok(None), Some(String::new())),
            ("unreadable", Err(LIMIT_UNREAD), None),
            ("removed", Err(LIMIT_UNREAD), None),
        ] {
            let file = at(folder).join("file");
            assert_eq!(read_limit_file(&file), limit, "{folder}");
            assert_eq!(read_groups_file(&file), groups, "{folder}");
        }
        write_file(&at("there/file"), "0::/\n");
        assert_eq!(
            read_groups_file(&at("there/file")).as_deref(),
            Some("0::/\n")
        );
    }

    #[test]
    fn process_groups_read_every_controller_in_one_pass() {
        // The first hierarchy, a controller joined to another, and the unified line.
        let legacy =
            "12:cpu,cpuacct:/docker/abc\n11:memory:/docker/abc\n5:cpuset:/games/game\n0::/\n";
        assert_eq!(
            process_groups(legacy),
            ProcessGroups {
                unified: Some("/"),
                memory: Some("/docker/abc"),
                processor: Some("/docker/abc"),
                cpuset: Some("/games/game"),
            }
        );
        let unified = "0::/user.slice/user-1000.slice/session-2.scope\n";
        assert_eq!(
            process_groups(unified),
            ProcessGroups {
                unified: Some("/user.slice/user-1000.slice/session-2.scope"),
                ..ProcessGroups::default()
            }
        );
        // A controller named among others; a name that only starts as one is not it.
        let joined = "4:memory,hugetlb:/kubepods/pod1\n7:memoryx:/a\n3:cpuacct:/b\n";
        let groups = process_groups(joined);
        assert_eq!(groups.memory, Some("/kubepods/pod1"));
        assert_eq!(groups.processor, None);
        assert_eq!(process_groups("").unified, None);
        assert_eq!(process_groups("0::relative\n").unified, None);
    }

    /// The folders of `folders`, without their mounts.
    fn paths(folders: Vec<GroupFolder>) -> Vec<PathBuf> {
        folders.into_iter().map(|found| found.folder).collect()
    }

    #[test]
    fn the_group_folder_is_found_through_the_mounts() {
        let legacy_root = "/sys/fs/cgroup/memory";
        // Docker under the first hierarchy: its own group is the root of the mount.
        let docker = "\
            1046 1039 0:93 / /sys/fs/cgroup ro,nosuid shared:1 - tmpfs tmpfs rw\n\
            1052 1046 0:31 /docker/abc /sys/fs/cgroup/memory ro,nosuid master:15 - cgroup cgroup rw,memory\n\
            1053 1046 0:32 /docker/abc /sys/fs/cgroup/cpu ro,nosuid - cgroup cgroup rw,cpu,cpuacct\n";
        let folders = group_folders(
            &group_mounts(docker),
            GroupHierarchy::Legacy(MEMORY_CONTROLLER),
            "/docker/abc",
            legacy_root,
        );
        // The mount's folder and the root of the usual mount are one folder, kept once.
        assert_eq!(
            folders,
            [
                GroupFolder {
                    mount: PathBuf::from("/sys/fs/cgroup/memory"),
                    folder: PathBuf::from("/sys/fs/cgroup/memory"),
                    named_by_mount: true,
                },
                GroupFolder {
                    mount: PathBuf::from(legacy_root),
                    folder: PathBuf::from("/sys/fs/cgroup/memory/docker/abc"),
                    named_by_mount: false,
                },
            ]
        );
        // The processor controller of the same container, through its own mount.
        let processor = group_folders(
            &group_mounts(docker),
            GroupHierarchy::Legacy(PROCESSOR_CONTROLLER),
            "/docker/abc",
            "/sys/fs/cgroup/cpu",
        );
        assert_eq!(
            processor.first().map(|found| &found.folder),
            Some(&PathBuf::from("/sys/fs/cgroup/cpu"))
        );
        // The unified hierarchy at an unusual place, the group under the mount's root.
        let moved = "\
            30 23 0:26 / /run/groups rw,nosuid shared:4 - cgroup2 cgroup2 rw,nsdelegate\n\
            31 23 0:27 / /sys/fs/cgroup/memory rw - cgroup cgroup rw,memory\n";
        let unified = group_folders(
            &group_mounts(moved),
            GroupHierarchy::Unified,
            "/user.slice/app",
            "/sys/fs/cgroup",
        );
        assert_eq!(
            unified.first(),
            Some(&GroupFolder {
                mount: PathBuf::from("/run/groups"),
                folder: PathBuf::from("/run/groups/user.slice/app"),
                named_by_mount: true,
            })
        );
        assert_eq!(
            unified.get(1).map(|found| &found.folder),
            Some(&PathBuf::from("/sys/fs/cgroup/user.slice/app"))
        );
        // A mount whose root does not hold the group gives no folder; the fallbacks stay.
        let elsewhere = "40 23 0:26 /other /mnt/groups rw - cgroup2 cgroup2 rw\n";
        let fallbacks = group_folders(
            &group_mounts(elsewhere),
            GroupHierarchy::Unified,
            "/user.slice",
            "/sys/fs/cgroup",
        );
        assert_eq!(
            paths(fallbacks),
            [
                PathBuf::from("/sys/fs/cgroup/user.slice"),
                PathBuf::from("/sys/fs/cgroup")
            ]
        );
        // With the host's group names in a container and no readable mounts, the pasted
        // path comes first, then the root of the mount.
        let blind = group_folders(
            &group_mounts(""),
            GroupHierarchy::Legacy(MEMORY_CONTROLLER),
            "/docker/abc",
            legacy_root,
        );
        assert_eq!(blind.len(), 2);
        // An escaped space in a mount point.
        let spaced = "50 23 0:26 / /mnt/my\\040groups rw - cgroup2 cgroup2 rw\n";
        let decoded = group_folders(
            &group_mounts(spaced),
            GroupHierarchy::Unified,
            "/a",
            "/sys/fs/cgroup",
        );
        assert_eq!(
            decoded.first().map(|found| &found.folder),
            Some(&PathBuf::from("/mnt/my groups/a"))
        );
        // The pressure file is looked for the same way: under an unusual mount of the
        // unified hierarchy, the group's folder there comes before the usual place.
        let pressure = paths(group_folders(
            &group_mounts(moved),
            GroupHierarchy::Unified,
            "/app",
            "/sys/fs/cgroup",
        ))
        .into_iter()
        .map(|folder| folder.join("memory.pressure"))
        .collect::<Vec<_>>();
        assert_eq!(
            pressure,
            [
                PathBuf::from("/run/groups/app/memory.pressure"),
                PathBuf::from("/sys/fs/cgroup/app/memory.pressure"),
                PathBuf::from("/sys/fs/cgroup/memory.pressure"),
            ]
        );
        assert_eq!(decode_mount_path("a\\134b\\9"), "a\\b\\9");
    }
}
