use core::cell::Cell;

use t3dd_base::HasErrorCode;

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
            format_version: PACKAGE_FORMAT_VERSION,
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
    let bytes = PackageBytes::copy_of(&[0x5A; 40]);
    let Err(refused) = read_package(&bytes) else {
        panic!("noise is no package");
    };
    assert_eq!(refused.code(), codes::PACKAGE_MALFORMED);
}

#[test]
fn another_version_is_refused() {
    let mut package = sample();
    package.header.format_version = PACKAGE_FORMAT_VERSION + 1;
    let Err(refused) = read_package(&written(&package)) else {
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

#[test]
fn rank_past_its_list_is_refused() {
    let mut package = sample();
    package.recipes[0].variants[0].stages[1].artifact = 2;
    let Err(refused) = read_package(&written(&package)) else {
        panic!("an artifact past the list");
    };
    assert_eq!(
        refused,
        PackageError::Malformed {
            part: "recipe variant",
            rank: 0
        }
    );
    let mut package = sample();
    package.inventory.entries[0].recipe = 1;
    assert!(matches!(
        read_package(&written(&package)),
        Err(PackageError::Malformed {
            part: "inventory recipe",
            ..
        })
    ));
}

#[test]
fn overlapping_axes_are_refused() {
    let mut package = sample();
    let mut second = package.recipes[0].axes[0].clone();
    second.name = "shadowed".to_owned();
    package.recipes[0].axes.push(second);
    assert!(matches!(
        read_package(&written(&package)),
        Err(PackageError::Malformed {
            part: "recipe axis",
            ..
        })
    ));
}

#[test]
fn package_file_is_read_whole() {
    let bytes = written(&sample());
    let folder = std::env::temp_dir().join(format!("t3dd-package-{}", std::process::id()));
    assert!(
        std::fs::create_dir_all(&folder).is_ok(),
        "a folder of the test"
    );
    let path = folder.join("sample.package");
    assert!(
        std::fs::write(&path, bytes.as_slice()).is_ok(),
        "the package is written"
    );
    let read = PackageBytes::read_file(&path);
    assert!(
        std::fs::remove_dir_all(&folder).is_ok(),
        "the folder of the test is removed"
    );
    let Ok(read) = read else {
        panic!("the file is read");
    };
    assert_eq!(read.as_slice(), bytes.as_slice());
    assert!(read_package(&read).is_ok());
    let Err(missing) = PackageBytes::read_file(&folder.join("missing.package")) else {
        panic!("a missing file");
    };
    assert_eq!(missing.code(), codes::PACKAGE_UNREADABLE);
}
