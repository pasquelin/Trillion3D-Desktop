//! Ten thousand random merges against a model written apart: the objects as maps, each rule of
//! §3.19 applied by hand, without the walk, the trees nor the texts of the merge.

use std::collections::{BTreeMap, BTreeSet};

use t3dd_base::StableId;
use t3dd_base::test_support::{Draws, Outcome};
use t3dd_scene::format::syntax::{SourceTree, TableKind, write_source_tree};
use t3dd_scene::merge::{ConflictKind, MergeConflict, Settled, conflicts_of, settle_conflict};
use t3dd_scene::test_support::tree_of;

use super::{id, merged};

/// The merges drawn (§12: 10 000).
const MERGES: usize = 10_000;

/// The seed of the cases: the same on every machine.
const SEED: u64 = 0x1f2c_4a1b_7e3d_5f61;

/// The identities the cases draw from.
const IDS: u64 = 6;

/// A field of a component of the model: `<component>.<field>`.
type Path = (&'static str, &'static str);

/// The leaves the cases change: the keys of an object, then the fields of two components.
const LEAVES: [Path; 6] = [
    ("", "name"),
    ("", "parent"),
    ("crate", "mass"),
    ("crate", "label"),
    ("link", "to"),
    ("link", "gain"),
];

/// An object: its leaves, each with its text. A component exists while it has a leaf.
type Model = BTreeMap<u64, BTreeMap<Path, String>>;

/// What a conflict of the model names.
type Named = (&'static str, u64, String, String);

fn draw_value(draws: &mut Draws, leaf: Path) -> String {
    match leaf {
        ("", "parent") | ("link", "to") => format!("\"{}\"", id(draws.within(1, IDS))),
        ("", _) | ("crate", "label") => format!("\"{}\"", ["a", "b", "c"][draws.below(3)]),
        _ => format!("{}.5", draws.below(3)),
    }
}

/// Changes `model` a few times: a leaf written or taken away, an object added or removed.
fn change(draws: &mut Draws, model: &mut Model, times: usize) {
    for _ in 0..times {
        let object = draws.within(1, IDS);
        match draws.below(8) {
            0 => {
                model.remove(&object);
            }
            1 => {
                model.entry(object).or_default();
            }
            at => {
                let leaf = LEAVES[draws.below(LEAVES.len())];
                let Some(leaves) = model.get_mut(&object) else {
                    continue;
                };
                if at == 2 {
                    leaves.remove(&leaf);
                } else {
                    leaves.insert(leaf, draw_value(draws, leaf));
                }
            }
        }
    }
    // A version a person saved holds no loop of parents.
    while let Some(object) = on_loop(model).into_iter().next() {
        if let Some(leaves) = model.get_mut(&object) {
            leaves.remove(&("", "parent"));
        }
    }
}

/// The objects that are above themselves, found by climbing more steps than there are objects.
fn on_loop(model: &Model) -> BTreeSet<u64> {
    let above = |object: u64| {
        let text = model.get(&object)?.get(&("", "parent"))?;
        (1..=IDS).find(|&other| *text == format!("\"{}\"", id(other)))
    };
    model
        .keys()
        .copied()
        .filter(|&object| {
            let mut at = above(object);
            for _ in 0..IDS {
                match at {
                    Some(parent) if parent == object => return true,
                    Some(parent) => at = above(parent),
                    None => return false,
                }
            }
            false
        })
        .collect()
}

fn text_of(model: &Model) -> String {
    let mut text = "format = \"t3dd.scene.v1\"\n".to_owned();
    for (object, leaves) in model {
        text.push_str(&format!("\n[[object]]\nid = \"{}\"\n", id(*object)));
        for component in ["", "crate", "link"] {
            let mut fields = leaves
                .iter()
                .filter(|(leaf, _)| leaf.0 == component)
                .peekable();
            if fields.peek().is_some() && !component.is_empty() {
                text.push_str(&format!("\n[object.\"test.{component}@1\"]\n"));
            }
            for ((_, field), value) in fields {
                text.push_str(&format!("{field} = {value}\n"));
            }
        }
    }
    text
}

/// The model of a text, read from its tree.
fn model_of(tree: &SourceTree) -> Model {
    let mut model = Model::new();
    for object in tree.objects() {
        let leaves = model.entry(object.id().rank()).or_default();
        for table in tree.tables(object) {
            let component = match table.kind() {
                TableKind::ObjectKeys => "",
                _ => tree.name(table).trim_start_matches("test."),
            };
            for entry in tree.entries(table) {
                let named = LEAVES
                    .into_iter()
                    .find(|leaf| leaf.0 == component && leaf.1 == tree.key(entry));
                if let Some(leaf) = named {
                    leaves.insert(leaf, tree.value(entry).to_owned());
                }
            }
        }
    }
    model
}

/// The fields of one component of an object.
fn part(leaves: &BTreeMap<Path, String>, component: &str) -> BTreeMap<Path, String> {
    leaves
        .iter()
        .filter(|(leaf, _)| leaf.0 == component)
        .map(|(leaf, value)| (*leaf, value.clone()))
        .collect()
}

/// The merge of the model, and its conflicts.
fn expected(base: &Model, ours: &Model, theirs: &Model) -> (Model, BTreeSet<Named>) {
    // The objects that keep our parent, found by merging again while the result holds a loop.
    let mut kept_ours = BTreeSet::new();
    loop {
        let (mut model, mut conflicts) = expected_with(base, ours, theirs, &kept_ours);
        let moved_by_theirs: Vec<u64> = on_loop(&model)
            .into_iter()
            .filter(|object| {
                let parent =
                    |side: &Model| side.get(object).map(|o| o.get(&("", "parent")).cloned());
                parent(ours).is_some() && parent(&model) != parent(ours)
            })
            .collect();
        if moved_by_theirs.is_empty() {
            // A loop a version broken already makes: its first object goes to the root.
            while let Some(object) = on_loop(&model).into_iter().next() {
                if let Some(leaves) = model.get_mut(&object) {
                    leaves.remove(&("", "parent"));
                }
                conflicts.insert(("key", object, String::new(), "parent".to_owned()));
            }
            return (model, conflicts);
        }
        kept_ours.extend(moved_by_theirs);
    }
}

fn expected_with(
    base: &Model,
    ours: &Model,
    theirs: &Model,
    kept_ours: &BTreeSet<u64>,
) -> (Model, BTreeSet<Named>) {
    let mut model = Model::new();
    let mut conflicts = BTreeSet::new();
    for object in 1..=IDS {
        let (b, o, t) = (base.get(&object), ours.get(&object), theirs.get(&object));
        let whole = |kind| (kind, object, String::new(), String::new());
        let kept = match (b, o, t) {
            (_, None, None) => None,
            (None, Some(one), None) | (None, None, Some(one)) => Some(one.clone()),
            (None, Some(o), Some(t)) => {
                if o != t {
                    conflicts.insert(whole("duplicate_id"));
                }
                Some(o.clone())
            }
            (Some(b), Some(one), None) | (Some(b), None, Some(one)) => (b != one).then(|| {
                conflicts.insert(whole("removed_and_changed"));
                one.clone()
            }),
            (Some(b), Some(o), Some(t)) => {
                let (leaves, found) = merged_leaves(object, b, o, t, kept_ours.contains(&object));
                conflicts.extend(found);
                Some(leaves)
            }
        };
        if let Some(leaves) = kept {
            model.insert(object, leaves);
        }
    }
    // What one side removed and something the other wrote names comes back, and what holds it.
    loop {
        let mut back = Vec::new();
        for gone in (1..=IDS).filter(|gone| !model.contains_key(gone)) {
            for (remover, keeper) in [(ours, theirs), (theirs, ours)] {
                if remover.contains_key(&gone) || !keeper.contains_key(&gone) {
                    continue;
                }
                let name = format!("\"{}\"", id(gone));
                let needs = model.iter().any(|(object, leaves)| {
                    leaves.iter().any(|(leaf, value)| {
                        let at =
                            |side: &Model| side.get(object).and_then(|one| one.get(leaf)).cloned();
                        let written = at(keeper).as_deref() == Some(name.as_str());
                        let news = at(base) != at(keeper)
                            // An object back or kept against its removal: all it says counts.
                            || !remover.contains_key(object)
                            || (kept_ours.contains(object) && leaf.1 == "parent");
                        *value == name && written && news && at(remover) != at(keeper)
                    })
                });
                // An object brought back asks for what holds it alone, not for what it names.
                if needs {
                    back.push((gone, keeper));
                }
            }
        }
        if back.is_empty() {
            return (model, conflicts);
        }
        for (gone, keeper) in back {
            if let Some(leaves) = keeper.get(&gone) {
                model.insert(gone, leaves.clone());
                conflicts.insert(("removed_and_changed", gone, String::new(), String::new()));
            }
        }
    }
}

/// The leaves of an object both sides hold.
fn merged_leaves(
    object: u64,
    b: &BTreeMap<Path, String>,
    o: &BTreeMap<Path, String>,
    t: &BTreeMap<Path, String>,
    keeps_ours: bool,
) -> (BTreeMap<Path, String>, Vec<Named>) {
    let (mut leaves, mut conflicts) = (BTreeMap::new(), Vec::new());
    for component in ["", "crate", "link"] {
        let named = |component: &str| {
            if component.is_empty() {
                String::new()
            } else {
                format!("test.{component}")
            }
        };
        let (pb, po, pt) = (part(b, component), part(o, component), part(t, component));
        let removed = |one: &BTreeMap<Path, String>| {
            !component.is_empty() && !pb.is_empty() && one.is_empty()
        };
        if (removed(&po) && !pt.is_empty()) || (removed(&pt) && !po.is_empty()) {
            let one = if po.is_empty() { &pt } else { &po };
            if *one != pb {
                conflicts.push((
                    "removed_and_changed",
                    object,
                    named(component),
                    String::new(),
                ));
                leaves.extend(one.clone());
            }
            continue;
        }
        let both_new = !component.is_empty() && pb.is_empty() && !po.is_empty() && !pt.is_empty();
        for leaf in LEAVES.into_iter().filter(|leaf| leaf.0 == component) {
            let (vb, vo, vt) = (pb.get(&leaf), po.get(&leaf), pt.get(&leaf));
            let value = if vo == vt || (vb == vt && !both_new) {
                vo
            } else if vb == vo && !both_new && !(keeps_ours && leaf.1 == "parent") {
                vt
            } else {
                let kind = if component.is_empty() { "key" } else { "field" };
                conflicts.push((kind, object, named(component), leaf.1.to_owned()));
                vo
            };
            if let Some(value) = value {
                leaves.insert(leaf, value.clone());
            }
        }
    }
    (leaves, conflicts)
}

/// Settles every conflict the merge `tree` keeps, by ours then by theirs: ours everywhere is the
/// merge without its conflicts, and theirs puts at each place what the other version held.
fn settled(tree: &SourceTree, [ours, theirs]: [&String; 2]) -> Outcome {
    let merged = model_of(tree);
    for (picks_ours, side) in [
        (true, model_of(&tree_of(ours)?)),
        (false, model_of(&tree_of(theirs)?)),
    ] {
        let mut text = String::new();
        write_source_tree(tree, &mut text);
        for conflict in conflicts_of(tree) {
            let now = tree_of(&text)?;
            let value = if picks_ours {
                &conflict.ours
            } else {
                &conflict.theirs
            };
            let mut next = SourceTree::new();
            match settle_conflict(&now, &conflict, value.as_deref(), &mut next) {
                Settled::Done => {}
                // Objects under the one to take away, or a loop of parents: told, never done.
                Settled::NotApplicable(why) if why.contains("under") => continue,
                refused => return Err(format!("{conflict:?}: {refused:?}\n{text}").into()),
            }
            text.clear();
            write_source_tree(&next, &mut text);
            let read = tree_of(&text)?;
            assert!(
                !conflicts_of(&read)
                    .iter()
                    .any(|kept| kept.same_place(&conflict))
            );
            let object = conflict.object.ok_or("an object")?.rank();
            let (held, wanted) = (model_of(&read), side.get(&object));
            let Some(field) = &conflict.field else {
                if conflict.component.is_none() {
                    assert_eq!(held.get(&object), wanted, "{conflict:?}\n{text}");
                }
                continue;
            };
            let at = |leaves: Option<&BTreeMap<Path, String>>| {
                let name = conflict.component.as_deref().unwrap_or_default();
                let component = name.trim_start_matches("test.");
                leaves?
                    .iter()
                    .find(|(leaf, _)| leaf.0 == component && leaf.1 == field)
                    .map(|(_, value)| value.clone())
            };
            assert_eq!(at(held.get(&object)), at(wanted), "{conflict:?}\n{text}");
        }
        let removals = |conflict: &MergeConflict| conflict.kind == ConflictKind::RemovedAndChanged;
        if picks_ours && !conflicts_of(tree).iter().any(removals) {
            assert_eq!(model_of(&tree_of(&text)?), merged, "{text}");
        }
    }
    Ok(())
}

#[test]
fn merge3_random_against_oracle() -> Outcome {
    /// Each side makes fewer changes than this: enough that the two often meet.
    const CHANGES_BELOW: usize = 12;
    let mut draws = Draws::new(SEED);
    let (mut clean, mut listed, mut kinds) = (0, 0, BTreeSet::new());
    for case in 0..MERGES {
        let mut base = Model::new();
        change(&mut draws, &mut base, 24);
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        let times = draws.below(CHANGES_BELOW);
        change(&mut draws, &mut ours, times);
        let times = draws.below(CHANGES_BELOW);
        change(&mut draws, &mut theirs, times);
        let texts = [text_of(&base), text_of(&ours), text_of(&theirs)];
        let (text, report) = merged([&texts[0], &texts[1], &texts[2]])?;
        let found: BTreeSet<Named> = report
            .conflicts
            .iter()
            .map(|conflict| {
                (
                    conflict.kind.text(),
                    conflict.object.map_or(0, StableId::rank),
                    conflict.component.clone().unwrap_or_default(),
                    conflict.field.clone().unwrap_or_default(),
                )
            })
            .collect();
        let tree = tree_of(&text)?;
        let (model, conflicts) = expected(&base, &ours, &theirs);
        let said = || {
            format!(
                "case {case}\n{}\n---- ours\n{}\n---- theirs\n{}\n---- merged\n{text}",
                texts[0], texts[1], texts[2]
            )
        };
        assert_eq!(found, conflicts, "{}", said());
        assert_eq!(model_of(&tree), model, "{}", said());
        assert_eq!(conflicts_of(&tree), report.conflicts, "{}", said());
        assert_eq!(
            report.conflicts.len(),
            found.len(),
            "one conflict per place: {}",
            said()
        );
        settled(&tree, [&texts[1], &texts[2]])?;
        if found.is_empty() {
            clean += 1;
        } else {
            listed += 1;
        }
        kinds.extend(found.into_iter().map(|conflict| conflict.0));
    }
    // The cases reach both outcomes, and every sort a leaf or an object gives.
    assert!(
        clean > MERGES / 10 && listed > MERGES / 10,
        "{clean} clean, {listed} listed"
    );
    let every = ["duplicate_id", "field", "key", "removed_and_changed"];
    assert_eq!(kinds, BTreeSet::from(every));
    Ok(())
}
