use core::cell::Cell;
use std::path::PathBuf;

use t3dd_base::HasErrorCode;
use t3dd_base::test_support::TestFolder;
use t3dd_collections::CONTENT_HASH_BYTES;

use super::*;
use crate::format::*;
use crate::write_package;

std::thread_local! {
    /// The byte checks this thread made, for `package_read_is_one_pass`.
    static CHECKS: Cell<u32> = const { Cell::new(0) };
}

/// Counts one byte check, on the thread that reads.
pub(super) fn count_check() {
    CHECKS.with(|checks| checks.set(checks.get() + 1));
}

fn checks() -> u32 {
    CHECKS.with(Cell::get)
}

fn fixed_state() -> FixedStateRecord {
    FixedStateRecord {
        cull: CullRecord::Back,
        front_clockwise: false,
        fill: FillRecord::Solid,
        bias_constant: 0,
        bias_slope: 0.0,
        bias_clamp: 0.0,
        depth_clamp: false,
        depth: Some((CompareRecord::Greater, true)),
        stencil: None,
        blend: vec![TargetBlendRecord {
            blend: None,
            write_mask: 0b1111,
        }],
        topology: TopologyRecord::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    }
}

/// A vertex stage in the first artifact, a fragment stage in the second.
fn two_stages() -> Vec<StageRecord> {
    vec![
        StageRecord {
            artifact: 0,
            stage: Stage::Vertex,
            entry: "vertex_main".to_owned(),
        },
        StageRecord {
            artifact: 1,
            stage: Stage::Fragment,
            entry: "fragment_main".to_owned(),
        },
    ]
}

/// A package of two artifacts and one recipe of one axis of two values.
pub(crate) fn sample() -> Package {
    Package {
        header: Header {
            api: PackageApi::Metal,
            compiler: "slangc 2026.24".to_owned(),
        },
        seal: Seal {
            table: vec![1, 0, 0, 0, 2, 0, 0, 0],
            signature: [7; SIGNATURE_BYTES],
        },
        artifacts: vec![
            Artifact {
                bytes: vec![0xAB; 96],
                interface: 0,
            },
            Artifact {
                bytes: vec![0xCD; 64],
                interface: 0,
            },
        ],
        interfaces: vec![Interface {
            structures: vec![SharedStructure {
                name: "DrawPush".to_owned(),
                layout_hash: [3; t3dd_collections::CONTENT_HASH_BYTES],
            }],
            push_bytes: 16,
            fields: Vec::new(),
        }],
        recipes: vec![Recipe {
            name: "triangle".to_owned(),
            sort: PipelineSortRecord::Render,
            group: [0; 3],
            axes: vec![Axis {
                name: "tinted".to_owned(),
                values: 2,
                kind: AxisKindRecord::Program,
                first_bit: 0,
                bits: 1,
                changes_interface: false,
            }],
            fixed: fixed_state(),
            targets: TargetShapeRecord {
                flexible: false,
                colors: vec!["bgra8_unorm".to_owned()],
                depth: Some("depth32_float".to_owned()),
            },
            variants: vec![
                Variant {
                    values: 0,
                    stages: two_stages(),
                    constants: Vec::new(),
                },
                Variant {
                    values: 1,
                    stages: two_stages(),
                    constants: Vec::new(),
                },
            ],
            branching: 1,
            slot: None,
            neutral: false,
            engine: true,
        }],
        inventory: Inventory {
            entries: vec![InventoryEntry {
                recipe: 0,
                values: 0,
                reach: Reach::Shipped,
                stats: VariantStats::default(),
            }],
        },
        archives: Vec::new(),
    }
}

fn written(package: &Package) -> PackageBytes {
    let Ok(bytes) = write_package(package) else {
        panic!("the sample package is written");
    };
    bytes
}

/// The refusal of `package`, which must be refused.
fn refusal_of(package: &Package) -> PackageError {
    let Err(refused) = read_package(&written(package)) else {
        panic!("the package is refused");
    };
    refused
}

#[test]
fn package_read_is_one_pass() {
    let bytes = written(&sample());
    let before = checks();
    let Ok(view) = read_package(&bytes) else {
        panic!("the sample package is read");
    };
    // Walk everything a loading reads: each artifact, recipe and entry of the inventory.
    let held = bytes.as_slice().as_ptr_range();
    for artifact in view.artifacts() {
        // Read in place: the bytes of an artifact lie inside the buffer read from the file.
        assert!(held.contains(&artifact.bytes.as_slice().as_ptr()));
    }
    assert_eq!(view.recipes()[0].name.as_str(), "triangle");
    assert_eq!(view.archived().inventory.entries.len(), 1);
    assert_eq!(view.artifact_bytes(), 160);
    assert_eq!(view.signed_table(), &[1, 0, 0, 0, 2, 0, 0, 0]);
    assert_eq!(view.api(), PackageApi::Metal);
    // One byte check for the whole reading.
    assert_eq!(checks() - before, 1);
}

#[test]
fn same_package_same_bytes() {
    assert_eq!(written(&sample()).as_slice(), written(&sample()).as_slice());
}

#[test]
fn bytes_that_are_no_package_are_refused() {
    let Err(refused) = read_package(&PackageBytes::copy_of(&[0x5A; 40])) else {
        panic!("noise is no package");
    };
    assert_eq!(refused, malformed("fixed header", 0, None));
    assert_eq!(refused.code(), codes::PACKAGE_MALFORMED);
    let Err(short) = read_package(&PackageBytes::copy_of(&PACKAGE_MARK)) else {
        panic!("a mark alone is no package");
    };
    assert_eq!(short, malformed("fixed header", 0, None));
}

/// A package of another version is said so by its fixed header, whatever its archived form: here
/// one this engine cannot read at all. Fault seen failing: the version read inside the archived
/// form, after its byte check, which refused it as malformed.
#[test]
fn another_version_is_refused() {
    let mut bytes = PACKAGE_MARK.to_vec();
    bytes.extend_from_slice(&(PACKAGE_FORMAT_VERSION + 1).to_le_bytes());
    bytes.extend_from_slice(&[0x5A; CONTENT_HASH_BYTES + 64]);
    let Err(refused) = read_package(&PackageBytes::copy_of(&bytes)) else {
        panic!("another version");
    };
    assert_eq!(
        refused,
        PackageError::Version {
            found: PACKAGE_FORMAT_VERSION + 1,
            expected: PACKAGE_FORMAT_VERSION
        }
    );
    assert_eq!(refused.code(), codes::PACKAGE_VERSION);
}

/// A package changed after its writing is refused by the hash of its fixed header, before its
/// archived form is read. Fault seen failing: no hash, the change read as a valid package.
#[test]
fn a_changed_package_is_refused_by_its_hash() {
    let bytes = written(&sample());
    let Some(at) = bytes.as_slice().windows(4).position(|run| run == [0xAB; 4]) else {
        panic!("the bytes of the first artifact");
    };
    let mut changed = bytes.as_slice().to_vec();
    changed[at] = 0xAC;
    let Err(refused) = read_package(&PackageBytes::copy_of(&changed)) else {
        panic!("a changed package");
    };
    assert_eq!(refused, malformed("content hash", 0, None));
}

/// One recipe name twice in a package is refused, naming the later one. Fault seen failing: the
/// package read, and both recipes loaded under one name.
#[test]
fn a_recipe_name_twice_is_refused() {
    let mut package = sample();
    let twin = package.recipes[0].clone();
    package.recipes.push(twin);
    assert_eq!(refusal_of(&package), malformed("recipe name", 1, None));
}

/// Each rank past its list is refused, naming the faulty item and the item that holds it. Fault
/// seen failing: the rank of the recipe given for a faulty variant.
#[test]
fn rank_past_its_list_is_refused() {
    let mut package = sample();
    package.recipes[0].variants[1].stages[1].artifact = 2;
    assert_eq!(
        refusal_of(&package),
        malformed("variant", 1, Some(("recipe", 0)))
    );
    let mut package = sample();
    package.inventory.entries[0].recipe = 1;
    assert_eq!(refusal_of(&package), malformed("inventory entry", 0, None));
}

/// A variant with branches past the list names its rank and its recipe. Fault seen failing: the
/// rank of the recipe given as the rank of the faulty item, and no recipe named.
#[test]
fn a_branching_variant_past_its_list_names_its_recipe() {
    let mut package = sample();
    package.recipes[0].branching = 5;
    let refused = refusal_of(&package);
    assert_eq!(
        refused,
        malformed("branching variant", 5, Some(("recipe", 0)))
    );
    assert_eq!(
        refused.to_string(),
        "the package is malformed: branching variant at rank 5 of the recipe at rank 0"
    );
}

#[test]
fn overlapping_axes_are_refused() {
    let mut package = sample();
    let mut second = package.recipes[0].axes[0].clone();
    second.name = "shadowed".to_owned();
    package.recipes[0].axes.push(second);
    assert_eq!(
        refusal_of(&package),
        malformed("axis", 1, Some(("recipe", 0)))
    );
}

/// A field of an interface names a structure of its list (0 in the pushed block) and stages that
/// exist, read exactly when a stage reads it. Fault seen failing: no check of the fields.
#[test]
fn index_fields_are_checked() {
    let field = IndexField {
        in_push_block: false,
        structure: 0,
        field: 2,
        read: true,
        stages: 0b11,
    };
    let mut package = sample();
    package.interfaces[0].fields = vec![field];
    assert!(read_package(&written(&package)).is_ok());
    let faults = [
        IndexField {
            structure: 1,
            ..field
        },
        IndexField {
            in_push_block: true,
            structure: 1,
            ..field
        },
        IndexField {
            stages: 0b100_0000,
            ..field
        },
        IndexField {
            read: false,
            ..field
        },
    ];
    for fault in faults {
        let mut package = sample();
        package.interfaces[0].fields = vec![field, fault];
        assert_eq!(
            refusal_of(&package),
            malformed("index field", 1, Some(("interface", 0)))
        );
    }
}

/// The value of an axis is below its values; the variants of a recipe are in strictly ascending
/// order of their values, each once; an entry of the inventory names a variant of its recipe.
/// Fault seen failing: a value past its axis, a variant twice, an entry of no variant, read whole.
#[test]
fn values_and_variants_are_checked() {
    let mut package = sample();
    package.recipes[0].axes[0].values = 3;
    package.recipes[0].axes[0].bits = 2;
    package.recipes[0].variants[1].values = 3;
    assert_eq!(
        refusal_of(&package),
        malformed("variant", 1, Some(("recipe", 0)))
    );
    let mut package = sample();
    package.recipes[0].variants[1].values = 0;
    assert_eq!(
        refusal_of(&package),
        malformed("variant", 1, Some(("recipe", 0)))
    );
    let mut package = sample();
    package.recipes[0].variants.swap(0, 1);
    assert_eq!(
        refusal_of(&package),
        malformed("variant", 1, Some(("recipe", 0)))
    );
    let mut package = sample();
    package.recipes[0].axes[0].values = 3;
    package.recipes[0].axes[0].bits = 2;
    package.inventory.entries[0].values = 2;
    assert_eq!(refusal_of(&package), malformed("inventory entry", 0, None));
}

/// An archive of Metal is an artifact of a package for Metal; a database of states is a name in a
/// package for Direct3D 12. Fault seen failing: an archive of any sort taken in any package.
#[test]
fn archives_are_of_their_sort() {
    let metal = ArchiveRef {
        kind: ArchiveKind::MetalArchive,
        artifact: Some(1),
        name: String::new(),
    };
    let database = ArchiveRef {
        kind: ArchiveKind::StateDatabase,
        artifact: None,
        name: "states".to_owned(),
    };
    let mut package = sample();
    package.archives = vec![metal.clone()];
    assert!(read_package(&written(&package)).is_ok());
    package.header.api = PackageApi::Direct3d12;
    package.archives = vec![database.clone()];
    assert!(read_package(&written(&package)).is_ok());
    let faults = [
        (PackageApi::Metal, database.clone()),
        (PackageApi::Direct3d12, metal.clone()),
        (
            PackageApi::Metal,
            ArchiveRef {
                artifact: None,
                ..metal.clone()
            },
        ),
        (
            PackageApi::Metal,
            ArchiveRef {
                name: "states".to_owned(),
                ..metal
            },
        ),
        (
            PackageApi::Direct3d12,
            ArchiveRef {
                artifact: Some(0),
                ..database
            },
        ),
    ];
    for (api, fault) in faults {
        let mut package = sample();
        package.header.api = api;
        package.archives = vec![fault];
        assert_eq!(refusal_of(&package), malformed("archive", 0, None));
    }
}

/// The path of the package file `stem` in `folder`.
fn package_file(folder: &TestFolder, stem: &str) -> PathBuf {
    folder.path().join(format!("{stem}.{PACKAGE_EXTENSION}"))
}

/// The sample package written to a file of a test folder `name`: the folder, kept while the
/// file is read, the path of the file and the bytes written.
#[track_caller]
fn package_on_disk(name: &str) -> (TestFolder, PathBuf, PackageBytes) {
    let bytes = written(&sample());
    let folder = TestFolder::new(name);
    let path = package_file(&folder, "sample");
    assert!(
        std::fs::write(&path, bytes.as_slice()).is_ok(),
        "the package is written"
    );
    (folder, path, bytes)
}

#[test]
fn package_file_is_read_whole() {
    let (folder, path, bytes) = package_on_disk("whole");
    let Ok(read) = PackageBytes::read_file(&path, u64::MAX) else {
        panic!("the file is read");
    };
    assert_eq!(read.as_slice(), bytes.as_slice());
    assert!(read_package(&read).is_ok());
    let Err(missing) = PackageBytes::read_file(&package_file(&folder, "missing"), u64::MAX) else {
        panic!("a missing file");
    };
    assert_eq!(missing.code(), codes::PACKAGE_UNREADABLE);
}

/// A path that is not a file, and a file longer than `shader.package.max_bytes`, are refused
/// before a byte is read. Fault seen failing: a folder opened and read, a file of any length read.
#[test]
fn only_a_file_within_the_most_is_read() {
    let (folder, path, bytes) = package_on_disk("most");
    let length = u64::try_from(bytes.as_slice().len()).unwrap_or(u64::MAX);
    assert!(PackageBytes::read_file(&path, length).is_ok());
    let Err(long) = PackageBytes::read_file(&path, length - 1) else {
        panic!("a file past the most");
    };
    assert_eq!(
        long,
        PackageError::TooLarge {
            bytes: length,
            max_bytes: length - 1
        }
    );
    assert_eq!(long.code(), codes::PACKAGE_UNREADABLE);
    let Err(not_file) = PackageBytes::read_file(folder.path(), u64::MAX) else {
        panic!("a folder is no file");
    };
    assert_eq!(not_file, PackageError::NotAFile);
}

/// A named pipe is refused before it is opened. Fault seen failing: the pipe opened first, which
/// waits for a writer forever (and a folder opened first, which some systems deny).
#[cfg(unix)]
#[test]
fn a_named_pipe_is_refused_unopened() {
    let folder = TestFolder::new("pipe");
    let pipe = package_file(&folder, "pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.is_ok_and(|status| status.success()), "a named pipe");
    assert_eq!(
        PackageBytes::read_file(&pipe, u64::MAX).map(|_| ()),
        Err(PackageError::NotAFile)
    );
}

/// A package hashed in parts then joined is read as the one hashed in one pass, and a part changed
/// is refused by its hash; a listed file that is a link is refused. Fault seen failing: a joined
/// hash that differs from the one of one pass, or a link followed out of its folder.
#[test]
fn a_package_hashed_in_parts_reads_as_one_pass() {
    let mut package = sample();
    package.artifacts[0].bytes = (0..40_000_u32).map(|at| (at % 249) as u8).collect();
    let mut bytes = written(&package);
    let parts = bytes.hash_parts(4_096, usize::MAX);
    assert!(parts.len() > 2);
    // Bounded in count: larger parts for as long a package.
    assert_eq!(bytes.hash_parts(4_096, 3).len(), 3);
    let values: Vec<_> = parts
        .iter()
        .filter_map(|part| bytes.hash_part(part))
        .collect();
    assert_eq!(values.len(), parts.len());
    assert!(bytes.join_hash(&values));
    assert!(read_package(&bytes).is_ok());
    // Values out of order, missing, or of other bytes of the same content join nothing: the
    // bytes are hashed in one pass at their reading. Fault seen failing: any values joined, and
    // the hash they made kept, unchecked.
    let mut changed = values.clone();
    changed.swap(0, 1);
    assert!(!bytes.join_hash(&changed));
    assert!(!bytes.join_hash(&values[1..]));
    let other = written(&package);
    assert_eq!(other.hash_part(&parts[0]), None);
    let theirs: Vec<_> = other
        .hash_parts(4_096, usize::MAX)
        .iter()
        .filter_map(|part| other.hash_part(part))
        .collect();
    assert!(!bytes.join_hash(&theirs));
    assert!(read_package(&bytes).is_ok());
}

/// A file listed in a folder that is a link is refused, never followed. Fault seen failing: the
/// link followed to a file out of its folder.
#[cfg(unix)]
#[test]
fn a_listed_link_is_refused() {
    let folder = TestFolder::new("link");
    let file = package_file(&folder, "file");
    let link = package_file(&folder, "link");
    assert!(std::fs::write(&file, written(&sample()).as_slice()).is_ok());
    assert!(std::os::unix::fs::symlink(&file, &link).is_ok());
    assert!(PackageBytes::read_file(&link, u64::MAX).is_ok());
    assert_eq!(
        PackageBytes::read_listed_file(&link, u64::MAX).map(|_| ()),
        Err(PackageError::NotAFile)
    );
    assert!(PackageBytes::read_listed_file(&file, u64::MAX).is_ok());
}
