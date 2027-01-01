//! The work of the merge driver of git, three files on the disk: the merge field by field
//! written in our file, and the text merge of `git` for what no reader of scenes takes.

use std::path::PathBuf;

use t3dd_base::test_support::Outcome;
use t3dd_scene::merge::{DriverOutcome, MergeError, MergeOptions, merge_files};

/// Three versions in a folder of their own, removed at the end.
struct Versions {
    folder: PathBuf,
}

impl Versions {
    fn new(name: &str, texts: [&[u8]; 3]) -> Outcome<Self> {
        let folder = std::env::temp_dir().join(format!("t3dd-merge-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let versions = Self { folder };
        for (name, text) in ["base", "ours", "theirs"].into_iter().zip(texts) {
            std::fs::write(versions.folder.join(name), text)?;
        }
        Ok(versions)
    }

    fn merge(&self, options: &MergeOptions) -> Outcome<(String, DriverOutcome)> {
        let at = |name: &str| self.folder.join(name);
        let done = merge_files(&at("base"), &at("ours"), &at("theirs"), options)?;
        let text = String::from_utf8_lossy(&std::fs::read(at("ours"))?).into_owned();
        Ok((text, done))
    }
}

impl Drop for Versions {
    fn drop(&mut self) {
        // A folder of the tests left behind changes no result.
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn scene(mass: &str, label: &str) -> String {
    super::scene(&super::object(
        1,
        "order = \"a\"",
        &super::crate_of(mass, label),
    ))
}

#[test]
fn the_driver_writes_the_merge_in_our_file() -> Outcome {
    let [base, ours, theirs] = [
        scene("1.0", "\"a\""),
        scene("2.0", "\"a\""),
        scene("1.0", "\"b\""),
    ];
    let files = Versions::new(
        "clean",
        [base.as_bytes(), ours.as_bytes(), theirs.as_bytes()],
    )?;
    let (text, done) = files.merge(&MergeOptions::default())?;
    assert_eq!(text, scene("2.0", "\"b\""));
    assert!(!done.conflicts && done.fallback.is_none());
    let theirs = scene("3.0", "\"b\"");
    let files = Versions::new(
        "conflict",
        [base.as_bytes(), ours.as_bytes(), theirs.as_bytes()],
    )?;
    let (text, done) = files.merge(&MergeOptions::default())?;
    assert!(done.conflicts && done.fallback.is_none());
    assert_eq!(done.report.conflicts.len(), 1);
    assert!(text.starts_with(&scene("2.0", "\"b\"")) && text.contains("[[merge_conflict]]"));
    Ok(())
}

#[test]
fn merge_driver_falls_back_to_git_text() -> Outcome {
    let lines = |first: &str, last: &str| format!("{first}\nb\nc\nd\n{last}\n");
    // Not TOML: git merges the lines, clean here.
    let texts = [lines("a", "e"), lines("x", "e"), lines("a", "y")];
    let files = Versions::new(
        "lines",
        [&texts[0], &texts[1], &texts[2]].map(|text| text.as_bytes()),
    )?;
    let (text, done) = files.merge(&MergeOptions::default())?;
    assert_eq!(text, lines("x", "y"));
    assert!(!done.conflicts);
    assert!(matches!(
        done.fallback,
        Some(MergeError::Unreadable { side: "base", .. })
    ));
    // The same line changed twice: the markers of git, and the status that says so.
    let texts = [lines("a", "e"), lines("x", "e"), lines("y", "e")];
    let files = Versions::new(
        "markers",
        [&texts[0], &texts[1], &texts[2]].map(|text| text.as_bytes()),
    )?;
    let (text, done) = files.merge(&MergeOptions::default())?;
    assert!(done.conflicts);
    assert!(
        text.contains("<<<<<<< ours") && text.contains(">>>>>>> theirs"),
        "{text}"
    );
    // A format more recent than this tool, and a merge of more conflicts than the limit.
    let newer = |text: String| text.replace("t3dd.scene.v1", "t3dd.scene.v9");
    let limit = MergeOptions {
        max_conflicts: 0,
        ..MergeOptions::default()
    };
    let same = |mass: &str| scene(mass, "\"a\"");
    let cases = [
        (
            "newer",
            [newer(same("1.0")), newer(same("2.0")), newer(same("1.0"))],
            MergeOptions::default(),
        ),
        ("many", [same("1.0"), same("2.0"), same("3.0")], limit),
    ];
    for (name, texts, options) in cases {
        let files = Versions::new(
            name,
            [&texts[0], &texts[1], &texts[2]].map(|text| text.as_bytes()),
        )?;
        let (text, done) = files.merge(&options)?;
        assert!(done.fallback.is_some(), "{name}");
        assert!(text.contains("mass = 2.0"), "{name}: {text}");
    }
    // Bytes that are not text are never taken for a file that did not exist.
    let ours = scene("1.0", "\"a\"");
    let files = Versions::new("bytes", [b"\xff\xfe", ours.as_bytes(), b"\xff\xfe"])?;
    let (_, done) = files.merge(&MergeOptions::default())?;
    assert!(done.fallback.is_some());
    Ok(())
}
