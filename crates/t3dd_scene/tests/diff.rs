//! The tests of the comparison (docs/design/scene.md §3.11, §3.19, §9, §12; lot scene-L8):
//! the walk the merge shares, pairing two or three trees by identity, table and key, without
//! the engine; the semantic entries, a move one entry and never a removal and an addition,
//! with the readable paths of each side; their text form, the same bytes for the same trees;
//! the validation of a file, its remarks judged, its conflicts and its canonical form; the
//! fields a world holds otherwise than its document.

mod common;

use t3dd_scene::diff::tree::{
    EntrySides, ObjectSides, Place, TableAddress, TableSides, TreeVisitor, TreeWalk,
};
use t3dd_scene::format::syntax::{SourceTree, TableKind, read_source_tree};

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Reads `text` by syntax.
fn tree_of(text: &str) -> Result<SourceTree, Box<dyn std::error::Error>> {
    let mut tree = SourceTree::new();
    read_source_tree(text, &mut tree)?;
    Ok(tree)
}

// ---- the walk, without the engine ----

/// What a walk paired, one line per pairing: the trees that hold it, by rank.
#[derive(Default)]
struct Pairings {
    lines: Vec<String>,
}

fn held<T>(sides: &[Option<T>]) -> String {
    sides
        .iter()
        .map(|side| if side.is_some() { 'x' } else { '-' })
        .collect()
}

fn address_line(address: &TableAddress<'_>) -> String {
    let names: Vec<&str> = address
        .names()
        .iter()
        .copied()
        .filter(|name| !name.is_empty())
        .collect();
    format!(
        "{:?} [{}] #{} of {}",
        address.kind,
        names.join(" "),
        address.occurrence,
        address.owner
    )
}

impl<'t> TreeVisitor<'t> for Pairings {
    fn object(&mut self, _trees: &[&'t SourceTree], object: &ObjectSides) -> bool {
        self.lines.push(format!(
            "object {} #{} {}",
            object.id,
            object.occurrence,
            held(&object.nodes)
        ));
        true
    }

    fn table(&mut self, _trees: &[&'t SourceTree], table: &TableSides<'t>) -> bool {
        let place = match table.place {
            Place::Head => "head",
            Place::Object(_) => "  table",
            Place::Trailer => "trailer",
        };
        self.lines.push(format!(
            "{place} {} {}",
            address_line(&table.address),
            held(&table.tables)
        ));
        table.address.kind == TableKind::Component
    }

    fn entry(
        &mut self,
        _trees: &[&'t SourceTree],
        _table: &TableSides<'t>,
        entry: &EntrySides<'t>,
    ) {
        self.lines
            .push(format!("    {} {}", entry.key, held(&entry.entries)));
    }
}

const BASE: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[[variant]]
name = "loaded"

[[variant.override]]
target = "1f2c4a1b7e3d5f60-0000000000000009"
component = "test.crate@2"
field = "mass"
value = 9.0

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"

[object."test.crate@2"]
label = "crate"
mass = 1.0

[[object.track]]
component = "test.placement@1"
field = "position"

[object.track.curve]
kind = "linear"

[[object.track]]
component = "test.placement@1"
field = "position"

[object.track.curve]
kind = "step"
"#;

const OURS: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[[variant]]
name = "loaded"

[[variant.override]]
target = "1f2c4a1b7e3d5f60-0000000000000009"
component = "test.crate@2"
field = "mass"
value = 8.0

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"

[object."test.crate@2"]
label = "crate"
mass = 2.0

[[object.track]]
component = "test.placement@1"
field = "position"

[[object.track]]
component = "test.placement@1"
field = "position"

[object.track.curve]
kind = "step"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Twin"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Twin again"
"#;

const THEIRS: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002c"
name = "Theirs"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Twin"

[object."test.crate@3"]
count = 1
"#;

#[test]
fn walk_pairs_three_trees_by_identity_table_and_key() -> Outcome {
    let (base, ours, theirs) = (tree_of(BASE)?, tree_of(OURS)?, tree_of(THEIRS)?);
    let mut pairings = Pairings::default();
    TreeWalk::new().walk_three(&base, &ours, &theirs, &mut pairings);
    let expected = [
        "head Head [] #0 of 0 xxx",
        // A variant and its override: the override paired under its variant, right after it.
        "head Variant [\"loaded\"] #0 of 0 xx-",
        "head VariantOverride [\"loaded\" \"1f2c4a1b7e3d5f60-0000000000000009\" \"test.crate@2\" \"mass\"] #0 of 0 xx-",
        "object 1f2c4a1b7e3d5f60-000000000000002a #0 xx-",
        "  table ObjectKeys [] #0 of 0 xx-",
        "  table Component [test.crate] #0 of 0 xx-",
        "    label xx-",
        "    mass xx-",
        // Two tracks of the same target: paired by rank, each curve with its own track.
        "  table Track [\"test.placement@1\" \"position\"] #0 of 0 xx-",
        "  table Curve [\"test.placement@1\" \"position\"] #0 of 0 x--",
        "  table Track [\"test.placement@1\" \"position\"] #1 of 1 xx-",
        "  table Curve [\"test.placement@1\" \"position\"] #0 of 1 xx-",
        // An identity written twice: paired by its rank among the objects of that identity.
        "object 1f2c4a1b7e3d5f60-000000000000002b #0 -xx",
        "  table ObjectKeys [] #0 of 0 -xx",
        // Version 3 against nothing: a component is named by its type, not its version.
        "  table Component [test.crate] #0 of 0 --x",
        "    count --x",
        "object 1f2c4a1b7e3d5f60-000000000000002b #1 -x-",
        "  table ObjectKeys [] #0 of 0 -x-",
        "object 1f2c4a1b7e3d5f60-000000000000002c #0 --x",
        "  table ObjectKeys [] #0 of 0 --x",
    ];
    assert_eq!(pairings.lines, expected);
    Ok(())
}

#[test]
fn a_warm_walk_allocates_nothing() -> Outcome {
    let (base, ours, theirs) = (tree_of(BASE)?, tree_of(OURS)?, tree_of(THEIRS)?);
    let mut walk = TreeWalk::new();
    let mut quiet = Quiet;
    walk.walk_three(&base, &ours, &theirs, &mut quiet);
    let counted = allocation_counter::measure(|| {
        walk.walk_three(&base, &ours, &theirs, &mut quiet);
        walk.walk_two(&base, &ours, &mut quiet);
    });
    assert_eq!(counted.count_total, 0, "a warm walk allocates nothing");
    Ok(())
}

/// A visitor that walks everything and keeps nothing.
struct Quiet;

impl<'t> TreeVisitor<'t> for Quiet {
    fn object(&mut self, _trees: &[&'t SourceTree], _object: &ObjectSides) -> bool {
        true
    }

    fn table(&mut self, _trees: &[&'t SourceTree], _table: &TableSides<'t>) -> bool {
        true
    }

    fn entry(&mut self, _: &[&'t SourceTree], _: &TableSides<'t>, _: &EntrySides<'t>) {}
}

#[test]
fn walk_of_a_file_with_itself_pairs_every_table_on_both_sides() -> Outcome {
    for (path, text) in common::golden("v1")? {
        let tree = tree_of(&text)?;
        let mut pairings = Pairings::default();
        TreeWalk::new().walk_two(&tree, &tree, &mut pairings);
        assert!(
            pairings
                .lines
                .iter()
                .all(|line| line.ends_with(" xx") || line.ends_with(" xx-")),
            "{}: {:#?}",
            path.display(),
            pairings.lines
        );
        let tables: usize = tree
            .objects()
            .iter()
            .map(|object| tree.tables(object).len())
            .sum::<usize>()
            + tree.head_tables().len()
            + tree.trailer_tables().len();
        let walked = pairings
            .lines
            .iter()
            .filter(|line| {
                line.contains("table ") || line.starts_with("head") || line.starts_with("trailer")
            })
            .count();
        assert_eq!(walked, tables, "{}", path.display());
    }
    Ok(())
}

// ---- the semantic comparison, the validation, the projection ----

#[cfg(feature = "engine")]
mod engine {
    use super::{Outcome, tree_of};
    use crate::common;

    use t3dd_base::StableId;
    use t3dd_ecs::{Component, EcsFacts, EcsRules, ReflectedValues, StableIdentity, World};
    use t3dd_scene::compose::{
        CompositionSources, Resolution, ResolveContext, ResolveLimits, Resolver,
    };
    use t3dd_scene::diff::{
        DenyRule, DiffEntry, DiffEntryKind, DiffReport, DiffWindow, ProjectionDiff,
        ProjectionDifferenceKind, RemarkSort, SceneDiff, Validation, Validator, codes, diff_trees,
        write_entry_line,
    };
    use t3dd_scene::document::{
        Document, DocumentKey, DocumentLimits, DocumentRead, DocumentWriter,
    };
    use t3dd_scene::format::syntax::{SourceTree, write_source_tree};
    use t3dd_scene::format::{ReadReport, RecordReader, codes as format_codes};

    use common::types::{
        Crate, Lamp, Placement, SECOND_OBJECT, migrations, one_object, read, types,
    };

    /// One entry, its texts owned.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Seen {
        kind: DiffEntryKind,
        path_a: Option<String>,
        path_b: Option<String>,
        component: Option<String>,
        target: Option<String>,
        field: Option<String>,
        key: Option<String>,
        before: Option<String>,
        after: Option<String>,
    }

    impl Seen {
        fn of(entry: &DiffEntry<'_>) -> Self {
            let own = |text: Option<&str>| text.map(str::to_owned);
            Self {
                kind: entry.kind,
                path_a: own(entry.path_a),
                path_b: own(entry.path_b),
                component: own(entry.component),
                target: own(entry.target),
                field: own(entry.field),
                key: own(entry.key),
                before: own(entry.before),
                after: own(entry.after),
            }
        }
    }

    fn entries(a: &SourceTree, b: &SourceTree) -> (Vec<Seen>, String, DiffReport) {
        let mut seen = Vec::new();
        let mut text = String::new();
        let report = diff_trees(a, b, &mut |entry| {
            seen.push(Seen::of(entry));
            write_entry_line(entry, &mut text);
        });
        (seen, text, report)
    }

    const BEFORE: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 60

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000007"
name = "Level"
order = "a0"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000008"
name = "Shelf"
order = "a1"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0"

[object."test.crate@2"]
label = "crate"
mass = 1.0

[[object.track]]
component = "test.placement@1"
field = "position"

[object.track.curve]
kind = "linear"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Lamp"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a1"

[object.meta]
supplier = "north"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002c"
name = "Old"
parent = "1f2c4a1b7e3d5f60-0000000000000008"
order = "a0"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002e"
name = "Tower"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a2"
instance_of = { document = "291f00000000beef-0000000000000001", path = "scenes/tower.scene.toml" }

[[object.override]]
target = "291f00000000beef-0000000000000003"
component = "test.crate@2"
field = "label"
value = "old"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002f"
name = "Box"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a3"

# The old box
[object."test.crate@1"]
title = "box"
"#;

    /// The crate moved under the shelf and heavier, its curve stepped; the lamp renamed, given
    /// a lamp, supplied from the south; the old object gone, a new one; the tower relabelled;
    /// the box migrated; the rate of the simulation halved.
    const AFTER: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 30

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000007"
name = "Level"
order = "a0"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000008"
name = "Shelf"
order = "a1"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000008"
order = "a1"

[object."test.crate@2"]
label = "crate"
mass = 2.0

[[object.track]]
component = "test.placement@1"
field = "position"

[object.track.curve]
kind = "step"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Light"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a1"

[object."test.lamp@3"]
power = 60.0
mode = "steady"

[object.meta]
supplier = "south"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002d"
name = "New"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a4"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002e"
name = "Tower"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a2"
instance_of = { document = "291f00000000beef-0000000000000001", path = "scenes/tower.scene.toml" }

[[object.override]]
target = "291f00000000beef-0000000000000003"
component = "test.crate@2"
field = "label"
value = "new"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002f"
name = "Box"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a3"

# The box
[object."test.crate@2"]
label = "box"
"#;

    fn bare(kind: DiffEntryKind) -> Seen {
        Seen {
            kind,
            path_a: None,
            path_b: None,
            component: None,
            target: None,
            field: None,
            key: None,
            before: None,
            after: None,
        }
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    #[test]
    fn diff_reports_moved_and_renamed() -> Outcome {
        let (a, b) = (tree_of(BEFORE)?, tree_of(AFTER)?);
        let (seen, _, report) = entries(&a, &b);
        // The crate moved: one entry, with its path on each side; never removed then added.
        let moved = Seen {
            path_a: some("/Level/Crate"),
            path_b: some("/Shelf/Crate"),
            field: some("parent"),
            before: some("\"1f2c4a1b7e3d5f60-0000000000000007\""),
            after: some("\"1f2c4a1b7e3d5f60-0000000000000008\""),
            ..bare(DiffEntryKind::ObjectMoved)
        };
        let renamed = Seen {
            path_a: some("/Level/Lamp"),
            path_b: some("/Level/Light"),
            field: some("name"),
            before: some("\"Lamp\""),
            after: some("\"Light\""),
            ..bare(DiffEntryKind::ObjectRenamed)
        };
        let crate_paths = Seen {
            path_a: some("/Level/Crate"),
            path_b: some("/Shelf/Crate"),
            ..bare(DiffEntryKind::FieldChanged)
        };
        let lamp_paths = Seen {
            path_a: some("/Level/Lamp"),
            path_b: some("/Level/Light"),
            ..bare(DiffEntryKind::FieldChanged)
        };
        let box_paths = Seen {
            path_a: some("/Level/Box"),
            path_b: some("/Level/Box"),
            ..bare(DiffEntryKind::FieldChanged)
        };
        let expected = vec![
            Seen {
                component: some("values"),
                field: some("frame.sim.rate_hz"),
                before: some("60"),
                after: some("30"),
                ..bare(DiffEntryKind::SettingsChanged)
            },
            moved,
            Seen {
                component: some("test.crate"),
                field: some("mass"),
                before: some("1.0"),
                after: some("2.0"),
                ..crate_paths.clone()
            },
            Seen {
                kind: DiffEntryKind::TrackChanged,
                component: some("test.placement@1"),
                field: some("position"),
                key: some("curve.kind"),
                before: some("\"linear\""),
                after: some("\"step\""),
                ..crate_paths
            },
            renamed,
            Seen {
                kind: DiffEntryKind::ComponentAdded,
                component: some("test.lamp"),
                after: some("3"),
                ..lamp_paths.clone()
            },
            Seen {
                kind: DiffEntryKind::MetaChanged,
                field: some("supplier"),
                before: some("\"north\""),
                after: some("\"south\""),
                ..lamp_paths
            },
            Seen {
                path_a: some("/Shelf/Old"),
                ..bare(DiffEntryKind::ObjectRemoved)
            },
            Seen {
                path_a: some("/Level/Tower"),
                path_b: some("/Level/Tower"),
                target: some("291f00000000beef-0000000000000003"),
                component: some("test.crate@2"),
                field: some("label"),
                key: some("value"),
                before: some("\"old\""),
                after: some("\"new\""),
                ..bare(DiffEntryKind::OverrideChanged)
            },
            Seen {
                kind: DiffEntryKind::CommentChanged,
                component: some("test.crate"),
                ..box_paths.clone()
            },
            Seen {
                kind: DiffEntryKind::ComponentMigrated,
                component: some("test.crate"),
                before: some("1"),
                after: some("2"),
                ..box_paths.clone()
            },
            Seen {
                component: some("test.crate"),
                field: some("label"),
                after: some("\"box\""),
                ..box_paths.clone()
            },
            Seen {
                component: some("test.crate"),
                field: some("title"),
                before: some("\"box\""),
                ..box_paths
            },
            Seen {
                path_b: some("/Level/New"),
                ..bare(DiffEntryKind::ObjectAdded)
            },
        ];
        assert_eq!(seen, expected);
        assert_eq!(report.total, 14);
        assert_eq!(report.given, 14);
        assert!(
            !seen
                .iter()
                .any(|entry| entry.path_a.as_deref() == Some("/Level/Crate")
                    && entry.kind == DiffEntryKind::ObjectRemoved),
            "a move is no removal"
        );
        Ok(())
    }

    #[test]
    fn diff_text_form_is_stable() -> Outcome {
        let (a, b) = (tree_of(BEFORE)?, tree_of(AFTER)?);
        let (_, first, _) = entries(&a, &b);
        let (_, again, _) = entries(&tree_of(BEFORE)?, &tree_of(AFTER)?);
        assert_eq!(first, again, "the same trees give the same bytes");
        let expected = concat!(
            "settings_changed values frame.sim.rate_hz: 60 -> 30\n",
            "object_moved /Level/Crate -> /Shelf/Crate parent: \"1f2c4a1b7e3d5f60-0000000000000007\" -> \"1f2c4a1b7e3d5f60-0000000000000008\"\n",
            "field_changed /Level/Crate -> /Shelf/Crate test.crate mass: 1.0 -> 2.0\n",
            "track_changed /Level/Crate -> /Shelf/Crate test.placement@1 position (curve.kind): \"linear\" -> \"step\"\n",
            "object_renamed /Level/Lamp -> /Level/Light name: \"Lamp\" -> \"Light\"\n",
            "component_added /Level/Lamp -> /Level/Light test.lamp: (none) -> 3\n",
            "meta_changed /Level/Lamp -> /Level/Light supplier: \"north\" -> \"south\"\n",
            "object_removed /Shelf/Old\n",
            "override_changed /Level/Tower test.crate@2 291f00000000beef-0000000000000003 label (value): \"old\" -> \"new\"\n",
            "comment_changed /Level/Box test.crate\n",
            "component_migrated /Level/Box test.crate: 1 -> 2\n",
            "field_changed /Level/Box test.crate label: (none) -> \"box\"\n",
            "field_changed /Level/Box test.crate title: \"box\" -> (none)\n",
            "object_added /Level/New\n",
        );
        assert_eq!(first, expected);
        Ok(())
    }

    #[test]
    fn diff_text_form_keeps_one_line_per_entry() -> Outcome {
        let before = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000007\"\nname = \"Two\\nlines\"\n";
        let after = before.replace("Two\\nlines", "One");
        let (_, text, _) = entries(&tree_of(before)?, &tree_of(&after)?);
        assert_eq!(
            text,
            "object_renamed /Two\\nlines -> /One name: \"\"\"\\nTwo\\nlines\"\"\" -> \"One\"\n"
        );
        assert_eq!(text.lines().count(), 1);
        Ok(())
    }

    #[test]
    fn diff_of_a_file_with_itself_is_empty() -> Outcome {
        for (path, text) in common::golden("v1")? {
            let (a, b) = (tree_of(&text)?, tree_of(&text)?);
            let (seen, _, report) = entries(&a, &b);
            assert!(seen.is_empty(), "{}: {seen:#?}", path.display());
            assert_eq!(report, DiffReport::default());
        }
        Ok(())
    }

    #[test]
    fn diff_gives_a_page_and_counts_them_all() -> Outcome {
        let (a, b) = (tree_of(BEFORE)?, tree_of(AFTER)?);
        let (all, _, _) = entries(&a, &b);
        let mut diff = SceneDiff::new();
        let window = DiffWindow { skip: 3, limit: 4 };
        let mut page = Vec::new();
        let report = diff.diff(&a, &b, window, &mut |entry| page.push(Seen::of(entry)));
        assert_eq!(report.total, 14);
        assert_eq!(report.given, 4);
        assert_eq!(report.next(window), Some(7));
        assert_eq!(page.as_slice(), all.get(3..7).ok_or("the page")?);
        let last = DiffWindow { skip: 12, limit: 4 };
        let report = diff.diff(&a, &b, last, &mut |_| {});
        assert_eq!((report.given, report.next(last)), (2, None));
        Ok(())
    }

    #[test]
    fn diff_entry_kinds_have_their_names() {
        let names: Vec<&str> = DiffEntryKind::ALL.iter().map(|kind| kind.name()).collect();
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
        assert!(names.contains(&"object_moved") && names.contains(&"object_renamed"));
    }

    const LIMITS: DocumentLimits = DocumentLimits {
        source_key_max_bytes: 256,
    };

    /// The canonical text of `text`: read, then written by the writer of the documents.
    fn canonical(text: &str) -> Result<String, Box<dyn std::error::Error>> {
        let (types, migrations) = (types()?, migrations()?);
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: LIMITS,
        };
        let mut document = Document::new();
        document.read(
            text,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        let mut out = String::new();
        DocumentWriter::new().write_text(&document, &mut out)?;
        Ok(out)
    }

    fn validate(
        text: &str,
        check_canonical: bool,
        deny: &[&str],
    ) -> Result<Validation, Box<dyn std::error::Error>> {
        let (types, migrations) = (types()?, migrations()?);
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: LIMITS,
        };
        let mut out = Validation::new();
        Validator::new().validate_text(text, &context, check_canonical, &mut out)?;
        let rules: Vec<DenyRule<'_>> = deny
            .iter()
            .map(|text| DenyRule::parse(text))
            .collect::<Result<_, _>>()?;
        out.judge(&rules);
        Ok(out)
    }

    const CRATE_DOCUMENT: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
order = "a0"

[object."test.crate@2"]
label = "crate"
mass = 1.0
kind = "fixed"
tags = []
"#;

    #[test]
    fn validate_reports_filled_fields_and_denies_them_on_demand() -> Outcome {
        // The count is absent: filled with its starting value.
        let passed = validate(CRATE_DOCUMENT, false, &[])?;
        let filled: Vec<&str> = passed
            .remarks()
            .of(format_codes::FIELD_FILLED)
            .map(|remark| passed.remarks().subject(remark))
            .collect();
        assert_eq!(filled, ["test.crate.count"]);
        assert!(passed.passed(), "a remark not denied does not fail");
        let refused = validate(CRATE_DOCUMENT, false, &["filled"])?;
        assert!(!refused.passed());
        assert_eq!(refused.denied().count(), 1);
        let by_code = validate(CRATE_DOCUMENT, false, &["scene.field_filled"])?;
        assert!(!by_code.passed());
        Ok(())
    }

    #[test]
    fn validate_checks_the_canonical_form() -> Outcome {
        let written = canonical(CRATE_DOCUMENT)?;
        let clean = validate(&written, true, &[])?;
        assert_eq!(
            clean.remarks().of(codes::NOT_CANONICAL).count(),
            0,
            "a file the engine wrote: {written}"
        );
        assert!(clean.passed());
        // The keys of the object out of their order: a save would change the file there.
        let shuffled = written.replace(
            "name = \"Crate\"\norder = \"a0\"",
            "order = \"a0\"\nname = \"Crate\"",
        );
        assert_ne!(shuffled, written);
        let changed = validate(&shuffled, true, &[])?;
        let spots: Vec<u32> = changed
            .remarks()
            .of(codes::NOT_CANONICAL)
            .map(|remark| remark.spot.line)
            .collect();
        let line = shuffled
            .lines()
            .position(|line| line == "order = \"a0\"")
            .ok_or("the line moved")?;
        assert_eq!(spots, [u32::try_from(line + 1)?]);
        assert!(!changed.passed(), "asked, a form a save would change fails");
        // Not asked: not said.
        assert!(validate(&shuffled, false, &[])?.passed());
        Ok(())
    }

    #[test]
    fn validate_denies_kept_merge_conflicts() -> Outcome {
        let written = canonical(CRATE_DOCUMENT)?;
        let conflicted = format!(
            "{written}\n[[merge_conflict]]\nkind = \"field\"\nobject = \"1f2c4a1b7e3d5f60-000000000000002a\"\ncomponent = \"test.crate@2\"\nfield = \"mass\"\nbase = \"1.0\"\nours = \"2.0\"\ntheirs = \"3.0\"\n"
        );
        let open = validate(&conflicted, false, &[])?;
        let conflicts: Vec<_> = open.remarks().of(codes::CONFLICTS_PRESENT).collect();
        assert_eq!(conflicts.len(), 1);
        let conflict = conflicts.first().ok_or("the conflict")?;
        assert_eq!(open.remarks().subject(conflict), "field");
        assert_eq!(
            conflict.spot.object,
            Some(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2a))
        );
        let line = conflicted
            .lines()
            .position(|line| line == "[[merge_conflict]]")
            .ok_or("the table")?;
        assert_eq!(conflict.spot.line, u32::try_from(line + 1)?);
        assert!(open.passed(), "kept, said, not denied");
        assert!(!validate(&conflicted, false, &["merge_conflict"])?.passed());
        Ok(())
    }

    #[test]
    fn validate_gives_the_remarks_of_the_reading() -> Outcome {
        let text = one_object(
            "\n[object.\"test.crate@2\"]\nlabel = \"crate\"\nmass = 1.0\nkind = \"fixed\"\ntags = []\ncount = 1\nshine = true\n",
        );
        let (records, report) = read(&text)?;
        assert_eq!(records.all::<Crate>().len(), 1, "the crate read");
        let validation = validate(&text, false, &[])?;
        let codes_of = |remarks: &t3dd_scene::format::Remarks| -> Vec<&str> {
            remarks
                .list()
                .iter()
                .map(|remark| remark.code.as_str())
                .collect()
        };
        let read_codes = codes_of(&report.remarks);
        assert!(
            read_codes.contains(&"scene.field_unknown"),
            "{read_codes:?}"
        );
        let validated = codes_of(validation.remarks());
        assert!(
            read_codes.iter().all(|code| validated.contains(code)),
            "{read_codes:?} in {validated:?}"
        );
        assert!(validation.passed());
        assert!(!validate(&text, false, &["unknown"])?.passed());
        Ok(())
    }

    #[test]
    fn an_object_the_cut_of_the_file_does_not_see_compares_as_any() -> Outcome {
        // The second object is indented: read with the first, the same tree all the same.
        let text = format!("{}{SECOND_OBJECT}", one_object(""));
        let tree = tree_of(&text)?;
        let mut written = String::new();
        write_source_tree(&tree, &mut written);
        let (seen, _, report) = entries(&tree, &tree_of(&written)?);
        assert!(seen.is_empty(), "{seen:#?}");
        assert_eq!(report.total, 0);
        let (seen, lines, _) = entries(&tree, &tree_of(&one_object(""))?);
        assert_eq!(seen.len(), 1);
        assert_eq!(lines, "object_removed /1f2c4a1b7e3d5f60-000000000000002b\n");
        Ok(())
    }

    #[test]
    fn deny_rules_read_sorts_and_codes() {
        for sort in RemarkSort::ALL {
            assert_eq!(DenyRule::parse(sort.name()), Ok(DenyRule::Sort(sort)));
        }
        assert!(DenyRule::parse("no such sort").is_err());
    }

    #[test]
    fn a_document_compares_as_the_file_it_writes() -> Outcome {
        let (types, migrations) = (types()?, migrations()?);
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: LIMITS,
        };
        let written = canonical(CRATE_DOCUMENT)?;
        let mut document = Document::new();
        document.read(
            &written,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        let mut diff = SceneDiff::new();
        let mut from_document = SourceTree::new();
        diff.document_tree(&document, &mut from_document)?;
        let file = tree_of(&written)?;
        let report = diff.diff(&file, &from_document, DiffWindow::ALL, &mut |entry| {
            panic!("no difference: {entry:?}")
        });
        assert_eq!(report.total, 0);
        let heavier = tree_of(&written.replace("mass = 1.0", "mass = 4.0"))?;
        let report = diff.diff(&from_document, &heavier, DiffWindow::ALL, &mut |entry| {
            assert_eq!(entry.kind, DiffEntryKind::FieldChanged);
            assert_eq!(entry.path_a, Some("/Crate"));
        });
        assert_eq!(report.total, 1);
        Ok(())
    }

    // ---- the comparison of a projection ----

    /// The documents of a projection.
    struct Sources(Vec<Document>);

    impl CompositionSources for Sources {
        fn document(&self, key: DocumentKey) -> Option<&Document> {
            self.0.iter().find(|document| document.key() == Some(key))
        }
    }

    fn rules() -> EcsRules {
        EcsRules::with_rules(EcsFacts {
            l1d_bytes: Some(128 * 1024),
            page_bytes: 4 * 1024,
            allowed_bytes: 1 << 30,
            returns_to_system: true,
            memory_budget_bytes: 1 << 29,
            max_backlog_ticks: 16,
        })
    }

    const PROJECTED: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
order = "a0"

[object."test.crate@2"]
label = "crate"
mass = 1.0
kind = "fixed"
tags = []
count = 2

[object."test.placement@1"]
position = [1.0, 2.0, 3.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Shelf"
order = "a1"

[object."test.placement@1"]
position = [0.0, 0.0, 0.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002c"
name = "Gone"
order = "a2"
"#;

    #[test]
    fn projection_diff_lists_the_authored_fields_the_world_changed() -> Outcome {
        let (types, migrations) = (types()?, migrations()?);
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: LIMITS,
        };
        let mut document = Document::new();
        document.read(
            PROJECTED,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        let key = document.key().ok_or("a document with an identity")?;
        let sources = Sources(vec![document]);
        let mut resolution = Resolution::new();
        Resolver::new().resolve(
            key,
            &ResolveContext {
                sources: &sources,
                types: &types,
                migrations: &migrations,
                limits: ResolveLimits {
                    max_depth: 32,
                    decoded_keep_ratio: 1,
                },
                expanded: &[],
            },
            &mut resolution,
        )?;
        // The world: the crate pushed by the simulation and given a lamp; the shelf without
        // its placement; no entity for the last object.
        let mut world = World::new(&types, &rules())?;
        let crate_id = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2a);
        let shelf_id = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2b);
        let pushed = Placement {
            position: [1.0, 2.0, 7.5],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        };
        let body = Crate {
            label: "crate".to_owned(),
            mass: 1.0,
            count: 2,
            ..Crate::default()
        };
        let lamp = Lamp::default();
        let crate_entity = world.create_now(&mut ReflectedValues(&[
            (Crate::DECL, &body),
            (Placement::DECL, &pushed),
            (Lamp::DECL, &lamp),
        ]))?;
        world.insert_now(crate_entity, StableIdentity(crate_id))?;
        let shelf_entity = world.create_now(&mut ReflectedValues(&[]))?;
        world.insert_now(shelf_entity, StableIdentity(shelf_id))?;
        let mut found = Vec::new();
        let report = ProjectionDiff::new().diff(&resolution, &sources, &world, None, &mut |d| {
            found.push((
                d.kind,
                d.object,
                d.component.map(str::to_owned),
                d.field.map(str::to_owned),
                d.document.map(str::to_owned),
                d.world.map(str::to_owned),
            ));
        })?;
        let gone = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2c);
        let expected = vec![
            (
                ProjectionDifferenceKind::FieldChanged,
                crate_id,
                Some("test.placement".to_owned()),
                Some("position".to_owned()),
                Some("[1.0, 2.0, 3.0]".to_owned()),
                Some("[1.0, 2.0, 7.5]".to_owned()),
            ),
            (
                ProjectionDifferenceKind::ComponentExtra,
                crate_id,
                Some("test.lamp".to_owned()),
                None,
                None,
                None,
            ),
            (
                ProjectionDifferenceKind::ComponentMissing,
                shelf_id,
                Some("test.placement".to_owned()),
                None,
                None,
                None,
            ),
            (
                ProjectionDifferenceKind::EntityMissing,
                gone,
                None,
                None,
                None,
                None,
            ),
        ];
        assert_eq!(found, expected);
        assert_eq!(report.objects, 3);
        assert_eq!(report.differences, 4);
        // Only the types asked for.
        let placement = types.key_of::<Placement>().ok_or("the placement")?;
        let mut kinds = Vec::new();
        ProjectionDiff::new().diff(
            &resolution,
            &sources,
            &world,
            Some(&[placement]),
            &mut |d| {
                kinds.push(d.kind);
            },
        )?;
        assert_eq!(
            kinds,
            [
                ProjectionDifferenceKind::FieldChanged,
                ProjectionDifferenceKind::ComponentMissing,
                ProjectionDifferenceKind::EntityMissing,
            ]
        );
        Ok(())
    }
}
