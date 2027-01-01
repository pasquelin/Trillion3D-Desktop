//! What a merge owes whatever the documents hold: header, inclusions, variants, tracks, metadata
//! and comments. Checked leaf by leaf on what the files say, without the rules of the merge written
//! again.

use std::collections::{BTreeMap, BTreeSet};

use t3dd_base::test_support::{Draws, Outcome};
use t3dd_scene::format::syntax::{SourceTree, Table, TableKind};
use t3dd_scene::merge::{MergeConflict, MergeReport};
use t3dd_scene::test_support::tree_of;

use super::{id, merged, scene};

/// The merges drawn.
const MERGES: usize = 3_000;

/// The seed of the cases: the same on every machine.
const SEED: u64 = 0x1f2c_4a1b_7e3d_5f62;

/// A document as the lines of its tables: the place of each (0, the header; an object), then its
/// header line and its keys, then its entries, each with its value.
type Draft = BTreeMap<(u64, String), BTreeMap<&'static str, String>>;

/// The header lines a place draws from, the keys that name the table, and its fields.
fn drawn_table(draws: &mut Draws, place: u64) -> (String, &'static [&'static str]) {
    let named = |draws: &mut Draws, head: &str| {
        format!(
            "{head}\ntarget = \"{}\"\ncomponent = \"test.crate\"\nfield = \"{}\"",
            id(draws.within(1, 3)),
            ["mass", "label"][draws.below(2)]
        )
    };
    if place == 0 {
        return match draws.below(3) {
            0 => ("[settings.values]".to_owned(), &["a", "b"]),
            1 => (
                format!("[[include]]\ndocument = \"{}\"", id(draws.within(1, 4))),
                &["path"],
            ),
            _ => (
                format!(
                    "[[variant]]\nname = \"{}\"",
                    ["day", "dusk"][draws.below(2)]
                ),
                &["note"],
            ),
        };
    }
    match draws.below(6) {
        0 | 1 => (String::new(), &["name", "parent", "order"]),
        2 => ("[object.\"test.crate@1\"]".to_owned(), &["mass", "label"]),
        3 => ("[object.\"test.link@1\"]".to_owned(), &["to", "gain"]),
        4 => (named(draws, "[[object.track]]"), &["rate"]),
        _ => ("[object.meta]".to_owned(), &["a", "b"]),
    }
}

fn change(draws: &mut Draws, draft: &mut Draft, times: usize) {
    for _ in 0..times {
        let place = draws.within(0, 5);
        if place > 0 && draws.below(6) == 0 {
            draft.retain(|(at, _), _| *at != place);
            continue;
        }
        let (head, fields) = drawn_table(draws, place);
        let field = fields[draws.below(fields.len())];
        let value = match field {
            // Never a loop: the model of `oracle` undoes them.
            "parent" => format!("\"{}\"", id(place + draws.within(1, 2))),
            "to" => format!("\"{}\"", id(draws.within(1, 5))),
            "order" | "name" | "label" | "path" | "note" => {
                format!("\"{}\"", ["a", "b", "c"][draws.below(3)])
            }
            _ => format!("{}.5", draws.below(3)),
        };
        let note = ["", "", "", " # one", " # two"][draws.below(5)];
        if place > 0 {
            draft.entry((place, String::new())).or_default();
        }
        match draws.below(5) {
            0 if !head.is_empty() => {
                draft.remove(&(place, head));
            }
            1 => {
                draft.entry((place, head)).or_default().remove(field);
            }
            _ => {
                draft
                    .entry((place, head))
                    .or_default()
                    .insert(field, format!("{value}{note}"));
            }
        }
    }
}

fn text_of(draft: &Draft) -> String {
    let mut text = String::new();
    for ((place, head), entries) in draft {
        if *place > 0 && head.is_empty() {
            text.push_str(&format!("\n[[object]]\nid = \"{}\"\n", id(*place)));
        } else {
            text.push_str(&format!("\n{head}\n"));
        }
        for (key, value) in entries {
            text.push_str(&format!("{key} = {value}\n"));
        }
    }
    scene(&text)
}

/// Each leaf of `tree`: its object, and its table and key, with its value.
fn leaves(tree: &SourceTree) -> BTreeMap<(Option<u64>, String), String> {
    let mut found = BTreeMap::new();
    let mut add = |object: Option<u64>, table: &Table| {
        let of = |key: &str| tree.entry(table, key).map_or("", |entry| tree.value(entry));
        let named = ["document", "target", "component", "field"]
            .map(of)
            .join(" ");
        let variant = if table.kind() == TableKind::Variant {
            of("name")
        } else {
            ""
        };
        for entry in tree.entries(table) {
            let name = format!("{} {named} {variant} {}", tree.name(table), tree.key(entry));
            found.insert((object, name), tree.value(entry).to_owned());
        }
    };
    tree.head_tables().iter().for_each(|table| add(None, table));
    for object in tree.objects() {
        let tables = tree.tables(object).iter();
        tables.for_each(|table| add(Some(object.id().rank()), table));
    }
    found
}

fn places(report: &MergeReport) -> BTreeSet<String> {
    report.conflicts.iter().map(super::line).collect()
}

#[test]
fn a_merge_loses_nothing_and_invents_nothing() -> Outcome {
    let mut draws = Draws::new(SEED);
    let mut clean = 0;
    // The first case each law fails on.
    let mut broken: BTreeMap<&str, String> = BTreeMap::new();
    for case in 0..MERGES {
        let mut base = Draft::new();
        change(&mut draws, &mut base, 30);
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        let times = draws.below(8);
        change(&mut draws, &mut ours, times);
        let times = draws.below(8);
        change(&mut draws, &mut theirs, times);
        let [b, o, t] = [&base, &ours, &theirs].map(text_of);
        let (text, report) = merged([&b, &o, &t])?;
        let mut owes = |law: &'static str, held: bool, found: &str| {
            if !held && !broken.contains_key(law) {
                let said = format!(
                    "case {case}: {found}\n{b}\n---- ours\n{o}\n---- theirs\n{t}\n---- merged\n{text}"
                );
                broken.insert(law, said);
            }
        };

        for (law, texts, wanted) in [
            ("ours alone changed", [&b, &o, &b], &o),
            ("theirs alone changed", [&b, &b, &t], &t),
            ("the same change twice", [&b, &o, &o], &o),
        ] {
            let (one, none) = merged(texts.map(String::as_str))?;
            owes(law, one == *wanted && none.conflicts.is_empty(), &one);
        }
        let (windows, _) = merged([&b, &o.replace('\n', "\r\n"), &t])?;
        owes("the line ends of Windows", windows == text, &windows);
        let (again, _) = merged([&b, &text, &t])?;
        let sorted = |text: &str| {
            let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
            lines.sort();
            lines
        };
        owes("merged again", sorted(&again) == sorted(&text), &again);

        let [lb, lo, lt] = [&b, &o, &t].map(|text| tree_of(text).map(|tree| leaves(&tree)));
        let (lb, lo, lt, lm) = (lb?, lo?, lt?, leaves(&tree_of(&text)?));
        let listed: BTreeSet<Option<u64>> = report
            .conflicts
            .iter()
            .map(|conflict: &MergeConflict| conflict.object.map(|object| object.rank()))
            .collect();
        let every: BTreeSet<_> = [&lb, &lo, &lt, &lm]
            .into_iter()
            .flat_map(|all| all.keys())
            .collect();
        for leaf in every {
            let [vb, vo, vt, vm] = [&lb, &lo, &lt, &lm].map(|all| all.get(leaf));
            let wanted = if vb == vo { vt } else { vo };
            let differ = vo != vt && vb != vo && vb != vt;
            let found = format!("{leaf:?}");
            owes("nothing invented", [vb, vo, vt].contains(&vm), &found);
            let held = (vm == wanted && !differ) || listed.contains(&leaf.0);
            owes("nothing lost", held, &found);
        }
        // The other way round: the same document, when nothing is to settle.
        let (other, turned) = merged([&b, &t, &o])?;
        if report.conflicts.is_empty() {
            clean += 1;
            owes("turned", leaves(&tree_of(&other)?) == lm, &other);
        }
        let once = places(&turned).len() == turned.conflicts.len();
        owes(
            "a place listed once",
            once,
            &format!("{:?}", places(&turned)),
        );
    }
    let said = |(law, case): (&&str, &String)| format!("======== {law}\n{case}\n");
    assert!(
        broken.is_empty(),
        "{}",
        broken.iter().map(said).collect::<String>()
    );
    assert!(clean > MERGES / 20, "{clean} clean");
    Ok(())
}
