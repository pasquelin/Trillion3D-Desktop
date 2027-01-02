//! The tests of the three-way merge (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19, lot scene-L10): what
//! each leaf gives, the conflicts listed and kept in the document, what the objects say together
//! (a parent removed under a child, two moves that close a loop), the shard files, and ten
//! thousand merges against a model written apart. All of it without the engine but the blocks
//! brought to one version first, which need the code of the types.

#[path = "merge/driver.rs"]
mod driver;
#[cfg(feature = "engine")]
#[path = "merge/host.rs"]
mod host;
#[path = "merge/laws.rs"]
mod laws;
#[path = "merge/oracle.rs"]
mod oracle;
#[path = "merge/settle.rs"]
mod settle;

use t3dd_base::StableId;
use t3dd_base::test_support::Outcome;
use t3dd_scene::format::syntax::{TreeWriter, shard_of, write_source_tree};
use t3dd_scene::merge::{
    ConflictKind, MergeConflict, MergeError, MergeOptions, MergeReport, MergeScope, conflicts_of,
    merge_texts, merge3,
};
use t3dd_scene::test_support::tree_of;

/// An identity of the tests, `rank` in hexadecimal.
fn id(rank: u64) -> String {
    StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank).to_string()
}

/// A scene of the objects and tables `body`, as the document writes it.
fn scene(body: &str) -> String {
    written(format!("format = \"t3dd.scene.v1\"\n\n{body}"))
}

/// `text` as the document writes it; a text that does not read stays as it is.
fn written(text: String) -> String {
    tree_of(&text).map_or(text, |tree| {
        let mut canonical = String::new();
        write_source_tree(&tree, &mut canonical);
        canonical
    })
}

/// An object `rank`, its other keys `keys`, then `blocks`.
fn object(rank: u64, keys: &str, blocks: &str) -> String {
    let gap = if blocks.is_empty() { "" } else { "\n" };
    format!("[[object]]\nid = \"{}\"\n{keys}\n{gap}{blocks}", id(rank))
}

/// The text of the merge of three texts, and its report. The result is checked at each merge: it
/// reads again, it is written in canonical form, and it keeps the conflicts the report lists.
fn merged(texts: [&str; 3]) -> Outcome<(String, MergeReport)> {
    merged_as(texts, &MergeOptions::default())
}

fn merged_as(texts: [&str; 3], options: &MergeOptions) -> Outcome<(String, MergeReport)> {
    let mut report = MergeReport::default();
    let text = merge_texts(texts, options, &mut report)?;
    if text.contains("format = ") {
        let read = tree_of(&text)?;
        let mut again = String::new();
        write_source_tree(&read, &mut again);
        assert_eq!(again, text, "the result is canonical");
        let kept = conflicts_of(&read);
        for conflict in &report.conflicts {
            assert!(kept.contains(conflict), "{conflict:?} not in {text}");
        }
    }
    Ok((text, report))
}

/// What the conflicts of a report name, one line each.
fn named(report: &MergeReport) -> Vec<String> {
    report.conflicts.iter().map(line).collect()
}

fn line(conflict: &MergeConflict) -> String {
    let object = conflict.object.map(|object| object.rank().to_string());
    [
        Some(conflict.kind.text()),
        object.as_deref(),
        conflict.component.as_deref(),
        conflict.target.as_deref(),
        conflict.field.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// A crate of mass `mass` and label `label`.
fn crate_of(mass: &str, label: &str) -> String {
    format!("[object.\"test.crate@1\"]\nmass = {mass}\nlabel = {label}\n")
}

#[test]
fn merge3_disjoint_fields_clean() -> Outcome {
    let with = |mass: &str, label: &str| scene(&object(1, "order = \"a\"", &crate_of(mass, label)));
    let (text, report) = merged([
        &with("1.0", "\"a\""),
        &with("2.0", "\"a\""),
        &with("1.0", "\"b\""),
    ])?;
    assert_eq!(report.conflicts, Vec::new());
    assert_eq!(report.merged, 1, "the label of theirs");
    assert_eq!(text, with("2.0", "\"b\""));
    Ok(())
}

#[test]
fn merge3_same_field_conflict_listed() -> Outcome {
    let with = |mass: &str| scene(&object(1, "order = \"a\"", &crate_of(mass, "\"a\"")));
    let (text, report) = merged([&with("1.0"), &with("2.0"), &with("3.0")])?;
    assert_eq!(
        report.conflicts,
        vec![MergeConflict {
            kind: ConflictKind::Field,
            object: StableId::parse(&id(1)).ok(),
            component: Some("test.crate".to_owned()),
            field: Some("mass".to_owned()),
            target: None,
            base: Some("1.0".to_owned()),
            ours: Some("2.0".to_owned()),
            theirs: Some("3.0".to_owned()),
        }]
    );
    assert!(report.blocks());
    assert!(text.starts_with(&with("2.0")), "ours stays: {text}");
    assert!(!text.contains("<<<<"), "no marker: {text}");
    // The same change on both sides is no conflict.
    let (text, report) = merged([&with("1.0"), &with("2.0"), &with("2.0")])?;
    assert_eq!((text, report.conflicts), (with("2.0"), Vec::new()));
    // A field one side took away and the other changed: ours, and it is listed.
    let without = scene(&object(
        1,
        "order = \"a\"",
        "[object.\"test.crate@1\"]\nlabel = \"a\"\n",
    ));
    let (text, report) = merged([&with("1.0"), &without, &with("3.0")])?;
    assert_eq!(named(&report), vec!["field 1 test.crate mass"]);
    assert!(text.starts_with(&without), "{text}");
    let (text, report) = merged([&with("1.0"), &with("3.0"), &without])?;
    assert_eq!(named(&report), vec!["field 1 test.crate mass"]);
    assert!(text.starts_with(&with("3.0")), "{text}");
    Ok(())
}

#[test]
fn merge3_moved_and_changed_clean() -> Outcome {
    let with = |keys: &str, mass: &str| {
        scene(&format!(
            "{}\n{}\n{}",
            object(1, "order = \"a\"", ""),
            object(2, "order = \"b\"", ""),
            object(3, keys, &crate_of(mass, "\"a\"")),
        ))
    };
    let under = |rank: u64| format!("parent = \"{}\"\norder = \"c\"", id(rank));
    let (text, report) = merged([
        &with(&under(1), "1.0"),
        &with(&under(2), "1.0"),
        &with(&under(1), "4.0"),
    ])?;
    assert_eq!(report.conflicts, Vec::new());
    let merged = tree_of(&text)?;
    let moved = StableId::parse(&id(3))
        .ok()
        .and_then(|id| merged.object(id));
    let moved = moved.ok_or("the object moved")?;
    assert_eq!(moved.parent(), StableId::parse(&id(2)).ok());
    assert!(text.contains("mass = 4.0"), "{text}");
    // Moved to two places: a key like another.
    let (_, report) = merged_as(
        [
            &with(&under(1), "1.0"),
            &with(&under(2), "1.0"),
            &with("order = \"c\"", "1.0"),
        ],
        &MergeOptions::default(),
    )?;
    assert_eq!(named(&report), vec!["key 3 parent"]);
    Ok(())
}

#[test]
fn merge3_removed_and_changed_listed() -> Outcome {
    let other = object(1, "order = \"a\"", "");
    let with = |mass: &str| {
        scene(&format!(
            "{other}\n{}",
            object(2, "order = \"b\"", &crate_of(mass, "\"a\""))
        ))
    };
    let without = scene(&other);
    for (ours, theirs) in [
        (without.as_str(), with("5.0")),
        (&with("5.0"), without.clone()),
    ] {
        let (text, report) = merged([&with("1.0"), ours, &theirs])?;
        assert_eq!(named(&report), vec!["removed_and_changed 2"]);
        assert!(text.starts_with(&with("5.0")), "kept as changed: {text}");
    }
    // Removed on one side and untouched on the other: gone, whatever the side.
    for (ours, theirs) in [(&without, &with("1.0")), (&with("1.0"), &without)] {
        let (text, report) = merged([&with("1.0"), ours, theirs])?;
        assert_eq!((text, report.conflicts), (without.clone(), Vec::new()));
    }
    // A comment alone is a change: nothing else would say that it goes.
    let noted = with("1.0").replace("mass = 1.0", "mass = 1.0 # weighed");
    let (text, report) = merged([&with("1.0"), &without, &noted])?;
    assert_eq!(named(&report), vec!["removed_and_changed 2"]);
    assert!(text.contains("# weighed"));
    // A component too.
    let bare = scene(&format!("{other}\n{}", object(2, "order = \"b\"", "")));
    let (text, report) = merged([&with("1.0"), &bare, &with("5.0")])?;
    assert_eq!(named(&report), vec!["removed_and_changed 2 test.crate"]);
    assert!(text.contains("mass = 5.0"));
    Ok(())
}

#[test]
fn an_object_removed_comes_back_when_the_other_side_needs_it() -> Outcome {
    let under = |rank: u64, order: &str| format!("parent = \"{}\"\norder = \"{order}\"", id(rank));
    let root = object(1, "order = \"a\"", "");
    let holder = object(2, &under(1, "b"), "");
    let base = scene(&format!("{root}\n{holder}"));
    let removed = scene("");
    // Theirs puts a new object under one that ours removed: its parents come back.
    let added = scene(&format!(
        "{root}\n{holder}\n{}",
        object(3, &under(2, "c"), "")
    ));
    for texts in [[&base, &removed, &added], [&base, &added, &removed]] {
        let (text, report) = merged(texts.map(String::as_str))?;
        assert_eq!(
            named(&report),
            vec!["removed_and_changed 2", "removed_and_changed 1"]
        );
        assert_eq!(tree_of(&text)?.objects().len(), 3, "{text}");
    }
    // Theirs names in a field an object that ours removed.
    let base = scene(&format!("{root}\n{}", object(4, "order = \"d\"", "")));
    let gone = scene(&object(4, "order = \"d\"", ""));
    let link = format!("[object.\"test.link@1\"]\nto = \"{}\"\n", id(1));
    let naming = scene(&format!("{root}\n{}", object(4, "order = \"d\"", &link)));
    let (text, report) = merged([&base, &gone, &naming])?;
    assert_eq!(named(&report), vec!["removed_and_changed 1"]);
    assert_eq!(tree_of(&text)?.objects().len(), 2);
    // Both wrote the same name, and one of them removed the object it names.
    let cut = scene(&object(4, "order = \"d\"", &link));
    for texts in [[&base, &cut, &naming], [&base, &naming, &cut]] {
        let (text, report) = merged(texts.map(String::as_str))?;
        assert_eq!(named(&report), vec!["removed_and_changed 1"]);
        assert_eq!(tree_of(&text)?.objects().len(), 2);
    }
    // A side that removed a parent and kept the child did it knowingly.
    let base = scene(&format!("{root}\n{}", object(2, &under(1, "b"), "")));
    let orphaned = scene(&object(2, "order = \"b\"", ""));
    let (text, report) = merged([&base, &orphaned, &base])?;
    assert_eq!((text, report.conflicts), (orphaned, Vec::new()));
    Ok(())
}

#[test]
fn two_moves_that_close_a_loop_keep_our_parents() -> Outcome {
    let with = |first: &str, second: &str| {
        let key = |parent: &str| {
            if parent.is_empty() {
                "order = \"a\"".to_owned()
            } else {
                format!("parent = \"{parent}\"\norder = \"a\"")
            }
        };
        scene(&format!(
            "{}\n{}",
            object(1, &key(first), ""),
            object(2, &key(second), "")
        ))
    };
    let (text, report) = merged([&with("", ""), &with(&id(2), ""), &with("", &id(1))])?;
    assert_eq!(named(&report), vec!["key 2 parent"]);
    let tree = tree_of(&text)?;
    let parents: Vec<Option<u64>> = tree
        .objects()
        .iter()
        .map(|object| object.parent().map(StableId::rank))
        .collect();
    assert_eq!(parents, vec![None, Some(2)], "the root, then its child");
    Ok(())
}

/// Ours put 2 under 1, which it removed: it was broken already. Theirs put 1 under 2, so 1 comes
/// back under it: one of the two goes to the root, and it is said.
#[test]
fn a_loop_of_a_version_broken_already_is_undone_and_listed() -> Outcome {
    let root = "order = \"a\"".to_owned();
    let under = |rank: u64| format!("parent = \"{}\"\norder = \"a\"", id(rank));
    let base = scene(&format!(
        "{}\n{}",
        object(1, &root, ""),
        object(2, &root, "")
    ));
    let ours = scene(&object(2, &under(1), ""));
    let theirs = scene(&format!(
        "{}\n{}",
        object(1, &under(2), ""),
        object(2, &root, "")
    ));
    let (text, report) = merged([&base, &ours, &theirs])?;
    assert_eq!(
        named(&report),
        vec!["removed_and_changed 1", "key 1 parent"]
    );
    let wanted = scene(&format!(
        "{}\n{}",
        object(1, &root, ""),
        object(2, &under(1), "")
    ));
    assert!(text.starts_with(&wanted), "{text}");
    Ok(())
}

#[test]
fn two_new_objects_of_one_identity_are_listed() -> Outcome {
    let root = object(1, "order = \"a\"", "");
    let with = |mass: &str| {
        scene(&format!(
            "{root}\n{}",
            object(7, "order = \"b\"", &crate_of(mass, "\"a\""))
        ))
    };
    let (text, report) = merged([&scene(&root), &with("1.0"), &with("2.0")])?;
    assert_eq!(named(&report), vec!["duplicate_id 7"]);
    assert!(text.starts_with(&with("1.0")), "ours: {text}");
    let (text, report) = merged([&scene(&root), &with("1.0"), &with("1.0")])?;
    assert_eq!((text, report.conflicts), (with("1.0"), Vec::new()));
    // An identity a file holds twice: its objects are taken from one side, never mixed.
    let twice = |a: &str, b: &str| {
        scene(&format!(
            "{}\n{}",
            object(7, "order = \"a\"", &crate_of(a, "\"a\"")),
            object(7, "order = \"b\"", &crate_of(b, "\"a\""))
        ))
    };
    let (text, report) = merged([
        &twice("1.0", "1.0"),
        &twice("2.0", "1.0"),
        &twice("1.0", "3.0"),
    ])?;
    assert_eq!(named(&report), vec!["duplicate_id 7"]);
    assert!(text.starts_with(&twice("2.0", "1.0")), "{text}");
    // Removed on one side while the other put an object under them: they all come back.
    let base = twice("1.0", "2.0");
    let under = object(3, &format!("parent = \"{}\"\norder = \"c\"", id(7)), "");
    let (text, report) = merged([&base, &scene(""), &format!("{base}\n{under}")])?;
    assert_eq!(named(&report), vec!["removed_and_changed 7"]);
    assert_eq!(tree_of(&text)?.objects().len(), 3, "{text}");
    Ok(())
}

#[test]
fn a_block_at_two_versions_is_taken_or_listed() -> Outcome {
    let with = |version: u32, mass: &str| {
        let block = format!("[object.\"test.crate@{version}\"]\nmass = {mass}\n");
        scene(&object(1, "order = \"a\"", &block))
    };
    // One side alone changed it, its version included.
    for (ours, theirs) in [
        (with(1, "1.0"), with(2, "9.0")),
        (with(2, "9.0"), with(1, "1.0")),
    ] {
        let (text, report) = merged([&with(1, "1.0"), &ours, &theirs])?;
        assert_eq!((text, report.conflicts), (with(2, "9.0"), Vec::new()));
    }
    let (text, report) = merged([&with(1, "1.0"), &with(1, "2.0"), &with(2, "9.0")])?;
    assert_eq!(named(&report), vec!["version_split 1 test.crate"]);
    assert!(text.starts_with(&with(1, "2.0")), "ours: {text}");
    let split = report.conflicts.first().ok_or("the split")?;
    assert_eq!(
        split.theirs.as_deref(),
        Some("[object.\"test.crate@2\"]\nmass = 9.0"),
        "the whole block"
    );
    // Both at a version the base has not: a value equal to that of the base says nothing.
    let (_, report) = merged([&with(1, "1.0"), &with(2, "1.0"), &with(2, "9.0")])?;
    assert_eq!(named(&report), vec!["field 1 test.crate mass"]);
    Ok(())
}

#[test]
fn a_component_both_sides_added_is_not_mixed() -> Outcome {
    let with = |block: &str| scene(&object(1, "order = \"a\"", block));
    let ours = with("[object.\"test.crate@1\"]\nmass = 1.0\n");
    let theirs = with("[object.\"test.crate@1\"]\nmass = 1.0\nlabel = \"b\"\n");
    let (text, report) = merged([&with(""), &ours, &theirs])?;
    assert_eq!(named(&report), vec!["field 1 test.crate label"]);
    assert!(text.starts_with(&ours), "{text}");
    Ok(())
}

#[test]
fn comments_are_merged_apart_and_never_stop() -> Outcome {
    let with = |before: &str, after: &str, mass: &str| {
        let block = format!("[object.\"test.crate@1\"]\n{before}mass = {mass}{after}\n");
        scene(&object(1, "order = \"a\"", &block))
    };
    let base = with("", "", "1.0");
    let (text, report) = merged([&base, &with("# heavy\n", "", "1.0"), &with("", "", "2.0")])?;
    assert_eq!(
        (text, report.conflicts),
        (with("# heavy\n", "", "2.0"), Vec::new())
    );
    let (text, report) = merged([
        &base,
        &with("# heavy\n", "", "1.0"),
        &with("", " # light", "1.0"),
    ])?;
    assert_eq!(named(&report), vec!["comment 1 test.crate mass"]);
    assert!(!report.blocks(), "a comment never stops a merge");
    assert!(text.starts_with(&with("# heavy\n", "", "1.0")), "{text}");
    Ok(())
}

#[test]
fn track_merged_by_target() -> Outcome {
    let track = |target: u64, keys: &str| {
        format!(
            "[[object.track]]\ntarget = \"{}\"\ncomponent = \"test.crate\"\nfield = \"mass\"\n\n\
             [object.track.curve]\nkind = \"linear\"\nkeys = {keys}\n",
            id(target)
        )
    };
    let with = |first: &str, second: &str| {
        scene(&object(
            1,
            "order = \"a\"",
            &format!("{}\n{}", track(2, first), track(3, second)),
        ))
    };
    let (one, two) = ("[[0.0, 1.0]]", "[[0.0, 2.0]]");
    let (text, report) = merged([&with(one, one), &with(two, one), &with(one, two)])?;
    assert_eq!((text, report.conflicts), (with(two, two), Vec::new()));
    // The same track changed on both sides: whole, its curve with it.
    let three = "[[0.0, 3.0]]";
    let (text, report) = merged([&with(one, one), &with(two, one), &with(three, one)])?;
    assert_eq!(
        named(&report),
        vec![format!("track 1 test.crate {} mass", id(2))]
    );
    assert!(text.starts_with(&with(two, one)), "{text}");
    let theirs = report
        .conflicts
        .first()
        .and_then(|one| one.theirs.as_deref());
    assert!(
        theirs.is_some_and(
            |text| text.contains("[object.track.curve]") && text.contains("[0.0, 3.0]")
        )
    );
    Ok(())
}

#[test]
fn overrides_and_metadata_are_leaves() -> Outcome {
    let part = |rank: u64, mass: &str| {
        format!(
            "[[object.override]]\ntarget = \"{}\"\ncomponent = \"test.crate@1\"\nfield = \"mass\"\nvalue = {mass}\n",
            id(rank)
        )
    };
    let with = |first: &str, second: &str, meta: &str| {
        scene(&object(
            1,
            &format!(
                "order = \"a\"\ninstance_of = {{ document = \"{}\" }}",
                id(9)
            ),
            &format!(
                "{}\n{}\n[object.meta]\n{meta}\n",
                part(2, first),
                part(3, second)
            ),
        ))
    };
    let (text, report) = merged([
        &with("1.0", "1.0", "a = 1"),
        &with("2.0", "1.0", "a = 1\nb = 2"),
        &with("1.0", "3.0", "a = 4"),
    ])?;
    assert_eq!(report.conflicts, Vec::new());
    assert_eq!(text, with("2.0", "3.0", "a = 4\nb = 2"));
    let (_, report) = merged([
        &with("1.0", "1.0", "a = 1"),
        &with("2.0", "1.0", "a = 2"),
        &with("3.0", "1.0", "a = 3"),
    ])?;
    assert_eq!(
        named(&report),
        vec![
            format!("override 1 test.crate {} mass", id(2)),
            "meta 1 meta a".to_owned()
        ]
    );
    Ok(())
}

#[test]
fn the_header_is_merged_by_key_and_by_table() -> Outcome {
    let include = |rank: u64| format!("[[include]]\ndocument = \"{}\"\n", id(rank));
    let variant = |name: &str, mass: &str| {
        format!(
            "[[variant]]\nname = \"{name}\"\n\n[[variant.override]]\ntarget = \"{}\"\ncomponent = \"test.crate@1\"\nfield = \"mass\"\nvalue = {mass}\n",
            id(1)
        )
    };
    let head = |settings: &str, tables: &[String]| {
        scene(&format!(
            "[settings.values]\n{settings}\n\n{}",
            tables.join("\n")
        ))
    };
    let (text, report) = merged([
        &head(
            "\"a.b\" = 1\n\"a.c\" = 1",
            &[include(1), variant("day", "1.0")],
        ),
        &head(
            "\"a.b\" = 2\n\"a.c\" = 1",
            &[
                include(1),
                include(2),
                variant("day", "1.0"),
                variant("dusk", "1.0"),
            ],
        ),
        &head(
            "\"a.b\" = 1\n\"a.c\" = 3",
            &[include(3), include(1), variant("day", "4.0")],
        ),
    ])?;
    assert_eq!(report.conflicts, Vec::new());
    assert_eq!(
        text,
        head(
            "\"a.b\" = 2\n\"a.c\" = 3",
            &[
                include(3),
                include(1),
                include(2),
                variant("day", "4.0"),
                variant("dusk", "1.0")
            ]
        )
    );
    let (_, report) = merged([
        &head(
            "\"a.b\" = 1",
            &[include(1), include(2), variant("day", "1.0")],
        ),
        &head("\"a.b\" = 2", &[include(1), variant("day", "2.0")]),
        &head(
            "\"a.b\" = 3",
            &[include(1), include(2), variant("day", "3.0")],
        ),
    ])?;
    assert_eq!(
        named(&report),
        vec![
            "field settings.values a.b".to_owned(),
            format!("override test.crate day/{} mass", id(1)),
        ]
    );
    // The same inclusions in two new orders.
    let order = |ranks: &[u64]| {
        head(
            "\"a.b\" = 1",
            &ranks.iter().copied().map(include).collect::<Vec<_>>(),
        )
    };
    let (text, report) = merged([&order(&[1, 2, 3]), &order(&[2, 1, 3]), &order(&[3, 2, 1])])?;
    assert_eq!(named(&report), vec!["key include"]);
    assert!(text.starts_with(&order(&[2, 1, 3])), "{text}");
    Ok(())
}

/// The file of the objects `ranks` in the shard `shard` of two, each of mass `mass`.
fn shard_file(shard: u32, mass: impl Fn(u64) -> String) -> String {
    (1..=8)
        .filter(|&rank| StableId::parse(&id(rank)).is_ok_and(|id| shard_of(id, 2) == shard))
        .map(|rank| object(rank, "order = \"a\"", &crate_of(&mass(rank), "\"a\"")))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_files_of_shards_are_merged_one_by_one() -> Outcome {
    let changed = |rank: u64, mass: &str| {
        let mass = mass.to_owned();
        move |at: u64| {
            if at == rank {
                mass.clone()
            } else {
                "1.0".to_owned()
            }
        }
    };
    let held: Vec<u64> = (1..=8)
        .filter(|&rank| StableId::parse(&id(rank)).is_ok_and(|id| shard_of(id, 2) == 0))
        .collect();
    let [first, second, ..] = held[..] else {
        return Err("two objects in the first shard".into());
    };
    let base = shard_file(0, |_| "1.0".to_owned());
    let (text, report) = merged([
        &base,
        &shard_file(0, changed(first, "2.0")),
        &shard_file(0, changed(second, "3.0")),
    ])?;
    assert_eq!(report.conflicts, Vec::new());
    assert!(
        text.contains("mass = 2.0") && text.contains("mass = 3.0"),
        "{text}"
    );
    assert!(!text.contains("format"), "a shard names no format: {text}");
    // A conflict is kept in the shard file itself, which merges again.
    let (conflicted, report) = merged([
        &base,
        &shard_file(0, changed(first, "2.0")),
        &shard_file(0, changed(first, "3.0")),
    ])?;
    assert_eq!(report.conflicts.len(), 1);
    assert!(conflicted.contains("[[merge_conflict]]"));
    let (again, report) = merged([&conflicted, &conflicted, &conflicted])?;
    assert_eq!((again, report.conflicts), (conflicted, Vec::new()));
    // A new file on both sides has an empty base; a document is no shard.
    let (text, report) = merged(["", &base, &base])?;
    assert_eq!((text, report.conflicts), (base.clone(), Vec::new()));
    let refused = merge_texts(
        [&base, &base, &scene("")],
        &MergeOptions::default(),
        &mut MergeReport::default(),
    );
    assert_eq!(refused, Err(MergeError::FormatsDiffer));
    Ok(())
}

#[test]
fn a_change_of_shards_is_listed_file_by_file_and_merged_whole() -> Outcome {
    let head = |shards: u32| {
        format!("format = \"t3dd.scene.v1\"\nlayout = \"sharded\"\nshards = {shards}\n")
    };
    for (ours, theirs) in [(2, 4), (4, 2)] {
        let (text, report) = merged([&head(2), &head(ours), &head(theirs)])?;
        assert_eq!(named(&report), vec!["layout_changed shards"]);
        assert!(text.starts_with(&head(ours)), "ours: {text}");
        let whole = MergeOptions {
            scope: MergeScope::Document,
            ..MergeOptions::default()
        };
        let (text, report) = merged_as([&head(2), &head(ours), &head(theirs)], &whole)?;
        assert_eq!((text, report.conflicts), (head(4), Vec::new()));
    }
    Ok(())
}

#[test]
fn the_conflicts_kept_are_merged_like_the_rest() -> Outcome {
    let with = |mass: &str, kept: &str| {
        let text = scene(&object(1, "order = \"a\"", &crate_of(mass, "\"a\"")));
        format!("{text}{kept}")
    };
    let (conflicted, _) = merged([&with("1.0", ""), &with("2.0", ""), &with("3.0", "")])?;
    // Settled by one side: gone.
    let (text, report) = merged([&conflicted, &with("3.0", ""), &conflicted])?;
    assert_eq!((text, report.conflicts), (with("3.0", ""), Vec::new()));
    // Found again at the same place: the new one alone.
    let heavier = conflicted.replace("mass = 2.0", "mass = 7.0");
    let lighter = conflicted.replace("mass = 2.0", "mass = 8.0");
    let (text, report) = merged([&conflicted, &heavier, &lighter])?;
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(conflicts_of(&tree_of(&text)?), report.conflicts);
    Ok(())
}

/// The same inclusion, or the same variant, taken away on both sides: the others keep their place,
/// each once.
#[test]
fn what_both_sides_took_away_moves_nothing_else() -> Outcome {
    for table in ["include", "variant"] {
        let write = |ranks: &[u64]| {
            let block = |&rank: &u64| match table {
                "include" => format!("\n[[include]]\ndocument = \"{}\"\n", id(rank)),
                _ => format!("\n[[variant]]\nname = \"v{rank}\"\n"),
            };
            scene(&ranks.iter().map(block).collect::<String>())
        };
        for left in [&[2, 3][..], &[1, 3], &[1, 2], &[3]] {
            let (base, side) = (write(&[1, 2, 3]), write(left));
            let (text, report) = merged([&base, &side, &side])?;
            assert_eq!((text, report.conflicts), (side, Vec::new()));
        }
        // And another one on one side alone.
        let (text, report) = merged([&write(&[1, 2, 3, 4]), &write(&[2, 3, 4]), &write(&[2, 4])])?;
        assert_eq!((text, report.conflicts), (write(&[2, 4]), Vec::new()));
    }
    Ok(())
}

/// Two variants a file gives one name keep each its own overrides, whoever changed the file.
#[test]
fn two_variants_of_one_name_keep_their_overrides() -> Outcome {
    let variant = |target: u64, mass: &str| {
        format!(
            "[[variant]]\nname = \"day\"\n\n[[variant.override]]\ntarget = \"{}\"\ncomponent = \"test.crate@1\"\nfield = \"mass\"\nvalue = {mass}\n",
            id(target)
        )
    };
    let with = |mass: &str, body: &str| {
        scene(&format!(
            "{}\n{}\n{body}",
            variant(1, "1.0"),
            variant(2, mass)
        ))
    };
    let base = with("1.0", "");
    for theirs in [
        with("1.0", &object(3, "order = \"a\"", "")),
        with("2.0", ""),
    ] {
        let (text, report) = merged([&base, &base, &theirs])?;
        assert_eq!((text, report.conflicts), (theirs, Vec::new()));
    }
    Ok(())
}

/// A file cut to nothing is no scene whose objects were all removed: git merges its lines.
#[test]
fn a_version_cut_to_nothing_is_refused() {
    let full = scene(&object(1, "order = \"a\"", &crate_of("1.0", "\"a\"")));
    for (side, cut) in [
        ("ours", ""),
        ("theirs", ""),
        ("theirs", "# a comment alone\n"),
    ] {
        let texts = if side == "ours" {
            [full.as_str(), cut, &full]
        } else {
            [full.as_str(), &full, cut]
        };
        let found = merge_texts(texts, &MergeOptions::default(), &mut MergeReport::default());
        assert!(
            matches!(found, Err(MergeError::Unreadable { side: named, .. }) if named == side),
            "{side} {cut:?}: {found:?}"
        );
    }
}

/// An override, or a track, of one field of one object: of the type `key`.
fn addressed(table: &str, key: &str, value: &str) -> String {
    format!(
        "[[object.{table}]]\ntarget = \"{}\"\ncomponent = \"{key}\"\n{value}\n",
        id(2)
    )
}

/// The two versions of a type name one field: what each side writes of it is never kept twice.
#[test]
fn one_field_overridden_at_two_versions_is_listed() -> Outcome {
    for (table, kind, key) in [
        ("override", "override", "value"),
        ("track", "track", "rate"),
    ] {
        let with = |version: u32, value: &str| {
            let type_key = format!("test.crate@{version}");
            let part = addressed(
                table,
                &type_key,
                &format!("field = \"mass\"\n{key} = {value}"),
            );
            scene(&object(1, "order = \"a\"", &part))
        };
        let none = scene(&object(1, "order = \"a\"", ""));
        for base in [&none, &with(1, "1.0")] {
            let (text, report) = merged([base, &with(2, "2.0"), &with(1, "3.0")])?;
            let place = format!("{kind} 1 test.crate {} mass", id(2));
            assert_eq!(named(&report), vec![place]);
            assert!(text.starts_with(&with(2, "2.0")), "ours alone: {text}");
        }
        // One side alone brought it to the new version.
        let (text, report) = merged([&with(1, "1.0"), &with(1, "1.0"), &with(2, "1.0")])?;
        assert_eq!((text, report.conflicts), (with(2, "1.0"), Vec::new()));
    }
    Ok(())
}

/// An override that takes a component, or an object, away hides what the other side changed under
/// it: both stay, and it is said.
#[test]
fn a_change_hidden_by_an_override_that_removes_is_listed() -> Outcome {
    let with = |parts: &[String]| scene(&object(1, "order = \"a\"", &parts.join("\n")));
    let field = |value: &str| {
        addressed(
            "override",
            "test.crate@1",
            &format!("field = \"mass\"\nvalue = {value}"),
        )
    };
    let gone = addressed("override", "test.crate@1", "remove = true");
    let object_gone = format!(
        "[[object.override]]\ntarget = \"{}\"\nremove = true\n",
        id(2)
    );
    for (taken, place) in [
        (&gone, format!("override 1 test.crate {}", id(2))),
        (&object_gone, format!("override 1 {}", id(2))),
    ] {
        let base = with(&[field("1.0")]);
        let (ours, theirs) = (with(&[field("1.0"), taken.clone()]), with(&[field("3.0")]));
        for texts in [[&base, &ours, &theirs], [&base, &theirs, &ours]] {
            let (text, report) = merged(texts.map(String::as_str))?;
            assert_eq!(named(&report), vec![place.clone()]);
            assert!(
                text.contains("remove = true") && text.contains("value = 3.0"),
                "{text}"
            );
        }
        // Nothing changed under it: nothing to say.
        let (text, report) = merged([&base, &ours, &base])?;
        assert_eq!((text, report.conflicts), (ours, Vec::new()));
    }
    Ok(())
}

#[test]
fn too_many_conflicts_give_the_merge_up() -> Outcome {
    let with = |mass: &str| {
        let objects: Vec<String> = (1..=3)
            .map(|rank| object(rank, "order = \"a\"", &crate_of(mass, "\"a\"")))
            .collect();
        scene(&objects.join("\n"))
    };
    let [base, ours, theirs] = [with("1.0"), with("2.0"), with("3.0")];
    let limited = |max_conflicts: u32| {
        let options = MergeOptions {
            max_conflicts,
            ..MergeOptions::default()
        };
        let mut report = MergeReport::default();
        merge_texts([&base, &ours, &theirs], &options, &mut report)
    };
    assert!(limited(3).is_ok());
    assert_eq!(limited(2), Err(MergeError::TooManyConflicts(2)));
    Ok(())
}

#[test]
fn merge3_output_is_canonical() -> Outcome {
    // The keys, the tables and the objects of each version in another order than the canonical
    // one: the result is written as the document writes it, the same bytes whoever calls.
    let loose = |mass: &str, name: &str| {
        format!(
            "format = \"t3dd.scene.v1\"\n\n[[object]]\norder = \"b\"\nid = \"{}\"\nname = \"{name}\"\n\
             \"test.crate@1\".mass = {mass}\n\n[[object]]\nid = \"{}\"\norder = \"a\"\n",
            id(2),
            id(1)
        )
    };
    let trees = [loose("1", "x"), loose("2", "x"), loose("1", "y")]
        .iter()
        .map(|text| tree_of(text))
        .collect::<Result<Vec<_>, _>>()?;
    let [base, ours, theirs] = &trees[..] else {
        return Err("three trees".into());
    };
    let mut report = MergeReport::default();
    let mut text = "left from before".to_owned();
    merge3(
        base,
        ours,
        theirs,
        &MergeOptions::default(),
        (&mut text, &mut report),
    )?;
    assert_eq!(report.conflicts, Vec::new());
    let mut canonical = String::new();
    TreeWriter::new().write(&tree_of(&text)?, &mut canonical);
    assert_eq!(text, canonical);
    let at = |rank: u64| text.find(&id(rank)).ok_or("an object is missing");
    assert!(at(1)? < at(2)?, "siblings by their order key: {text}");
    assert!(
        text.contains("name = \"y\"") && text.contains("mass = 2"),
        "{text}"
    );
    Ok(())
}
