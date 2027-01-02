//! A conflict settled in the text of a document: each sort of place takes what is picked, and
//! nothing else of the document changes.

use t3dd_base::test_support::Outcome;
use t3dd_scene::format::syntax::{SourceTree, write_source_tree};
use t3dd_scene::merge::{Settled, conflicts_of, settle_conflict};
use t3dd_scene::test_support::tree_of;

use super::{addressed, crate_of, id, merged, named, object, scene, written};

/// The text of the merge `text` once its one conflict takes `value`; why, when it cannot.
fn settled(text: &str, value: Option<&str>) -> Outcome<Result<String, Settled>> {
    let tree = tree_of(text)?;
    let conflicts = conflicts_of(&tree);
    let [conflict] = conflicts.as_slice() else {
        return Err(format!("one conflict, not {conflicts:?}").into());
    };
    let mut out = SourceTree::new();
    Ok(match settle_conflict(&tree, conflict, value, &mut out) {
        Settled::Done => {
            let mut text = String::new();
            write_source_tree(&out, &mut text);
            let mut again = String::new();
            write_source_tree(&tree_of(&text)?, &mut again);
            assert_eq!(again, text, "the result is canonical");
            Ok(text)
        }
        refused => Err(refused),
    })
}

/// Merges three texts that give one conflict, then checks that ours gives our text and theirs
/// the other one: the three differ at the place of the conflict only.
fn settles_to_each_side([base, ours, theirs]: [&str; 3]) -> Outcome {
    let (text, report) = merged([base, ours, theirs])?;
    let [conflict] = report.conflicts.as_slice() else {
        return Err(format!("one conflict, not {:?}", report.conflicts).into());
    };
    for (value, wanted) in [(&conflict.ours, ours), (&conflict.theirs, theirs)] {
        match settled(&text, value.as_deref())? {
            Ok(found) => assert_eq!(found, wanted, "{conflict:?}"),
            Err(refused) => return Err(format!("{conflict:?}: {refused:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn each_sort_of_place_takes_either_side() -> Outcome {
    let crates = |mass: &str| scene(&object(1, "order = \"a\"", &crate_of(mass, "\"a\"")));
    settles_to_each_side([&crates("1.0"), &crates("2.0"), &crates("3.0")])?;
    let keys = |name: &str| scene(&object(1, &format!("name = \"{name}\"\norder = \"a\""), ""));
    settles_to_each_side([&keys("a"), &keys("b"), &keys("c")])?;
    let meta = |note: &str| {
        scene(&object(
            1,
            "order = \"a\"",
            &format!("[object.meta]\nnote = \"{note}\"\n"),
        ))
    };
    settles_to_each_side([&meta("a"), &meta("b"), &meta("c")])?;
    let setting = |value: &str| scene(&format!("[settings.values]\n\"a.b\" = {value}\n"));
    settles_to_each_side([&setting("1"), &setting("2"), &setting("3")])?;
    // A component at two versions: the whole block is the place.
    let version = |version: u32, mass: &str| {
        let block = format!("[object.\"test.crate@{version}\"]\nmass = {mass}\n");
        scene(&object(1, "order = \"a\"", &block))
    };
    settles_to_each_side([&version(1, "1.0"), &version(1, "2.0"), &version(2, "3.0")])?;
    // A comment, on a line of its own or at the end of one.
    let comment = |text: &str| {
        let block = format!("{text}[object.\"test.crate@1\"]\nmass = 1.0\n");
        scene(&object(1, "order = \"a\"", &block))
    };
    settles_to_each_side([&comment("# a\n"), &comment("# b\n"), &comment("# c\n# d\n")])?;
    let ended = |text: &str| crates(&format!("1.0 # {text}"));
    settles_to_each_side([&ended("a"), &ended("b"), &ended("c")])?;
    // An override of a whole object of the instance: no component, and not the object itself.
    let moved = |rank: u64| {
        let part = format!(
            "[[object.override]]\ntarget = \"{}\"\nparent = \"{}\"\n",
            id(2),
            id(rank)
        );
        scene(&object(1, "order = \"a\"", &part))
    };
    settles_to_each_side([&moved(3), &moved(4), &moved(5)])?;
    // A comment of the object: its curve, which no conflict names, takes none of it.
    let noted = |text: &str| {
        let curve = "field = \"mass\"\n\n[object.track.curve]\nkind = \"linear\"";
        let track = addressed("track", "test.crate@1", curve);
        scene(&format!("{text}{}", object(1, "order = \"a\"", &track)))
    };
    settles_to_each_side([&noted("# a\n"), &noted("# b\n"), &noted("# c\n")])
}

/// An object a cell delta removes hides what the other side changed of it: both stay, it is said,
/// and the removal is kept or taken away, the change untouched.
#[test]
fn a_removal_of_a_delta_that_hides_a_change_is_listed_then_settled() -> Outcome {
    let delta = |mass: &str, removed: Option<u64>| {
        let change = format!(
            "[[override]]\ntarget = \"{}\"\ncomponent = \"test.crate@1\"\nfield = \"mass\"\nvalue = {mass}\n",
            id(2)
        );
        let removed = removed.map_or_else(String::new, |rank| {
            format!("\n[[removed]]\ntarget = \"{}\"\n", id(rank))
        });
        written(format!(
            "format = \"t3dd.cell_delta.v1\"\ncell = \"L3:12,-4,0\"\n\n{change}{removed}"
        ))
    };
    let (base, changed) = (delta("1.0", None), delta("3.0", None));
    let both = delta("3.0", Some(2));
    for swapped in [false, true] {
        let (ours, theirs) = if swapped {
            (changed.clone(), delta("1.0", Some(2)))
        } else {
            (delta("1.0", Some(2)), changed.clone())
        };
        let (text, report) = merged([&base, &ours, &theirs])?;
        assert_eq!(named(&report), [format!("override removed {}", id(2))]);
        assert!(text.starts_with(&both), "{text}");
        let [conflict] = report.conflicts.as_slice() else {
            return Err(format!("one conflict, not {:?}", report.conflicts).into());
        };
        for value in [&conflict.ours, &conflict.theirs] {
            let wanted = if value.is_some() { &both } else { &changed };
            assert_eq!(settled(&text, value.as_deref())?.as_ref(), Ok(wanted));
        }
    }
    // The removal of another object hides nothing.
    let (text, report) = merged([&base, &delta("1.0", Some(3)), &changed])?;
    assert_eq!(
        (text, report.conflicts),
        (delta("3.0", Some(3)), Vec::new())
    );
    Ok(())
}

/// What a conflict names may leave the document before the conflict is settled: it then goes, and
/// puts nothing.
#[test]
fn a_conflict_of_an_object_gone_goes_with_it() -> Outcome {
    let crates = |mass: &str| scene(&object(1, "order = \"a\"", &crate_of(mass, "\"a\"")));
    let (text, _) = merged([&crates("1.0"), &crates("2.0"), &crates("3.0")])?;
    let conflict = text.find("[[merge_conflict]]").ok_or("the conflict")?;
    for body in [String::new(), object(1, "order = \"a\"", "")] {
        let left = scene(&body);
        let text = format!("{left}\n{}", &text[conflict..]);
        let tree = tree_of(&text)?;
        let kept = conflicts_of(&tree);
        let mut out = SourceTree::new();
        let done = settle_conflict(&tree, kept.first().ok_or("one")?, Some("3.0"), &mut out);
        assert_eq!(done, Settled::Gone);
        let mut text = String::new();
        write_source_tree(&out, &mut text);
        assert_eq!(text, left);
    }
    Ok(())
}

/// An object one version removed and the other changed goes when the removal is picked, and
/// not while another lies under it.
#[test]
fn an_object_removed_by_one_side_goes_when_picked() -> Outcome {
    let one = |mass: &str| object(1, "order = \"a\"", &crate_of(mass, "\"a\""));
    let other = object(2, "order = \"b\"", "");
    let base = scene(&format!("{}\n{other}", one("1.0")));
    let (text, _) = merged([
        &base,
        &scene(&other),
        &scene(&format!("{}\n{other}", one("2.0"))),
    ])?;
    assert_eq!(settled(&text, None)?, Ok(scene(&other)));

    let under = object(3, &format!("parent = \"{}\"\norder = \"a\"", id(1)), "");
    let theirs = scene(&format!("{}\n{under}\n{other}", one("2.0")));
    let (text, _) = merged([&base, &scene(&other), &theirs])?;
    assert!(matches!(
        settled(&text, None)?,
        Err(Settled::NotApplicable(why)) if why.contains("under this one")
    ));
    Ok(())
}

/// What is given is one value of the place: never a text that slips something else in.
#[test]
fn a_value_that_is_not_one_is_refused() -> Outcome {
    let crates = |mass: &str| scene(&object(1, "order = \"a\"", &crate_of(mass, "\"a\"")));
    let (text, _) = merged([&crates("1.0"), &crates("2.0"), &crates("3.0")])?;
    for value in [
        "",
        "1.0\nlabel = \"b\"",
        "1.0\n[object.\"test.other@1\"]",
        "1.0\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000009\"",
        "= 2",
        "1.0 2.0",
    ] {
        assert!(
            matches!(settled(&text, Some(value))?, Err(Settled::NotApplicable(_))),
            "{value:?}"
        );
    }
    assert_eq!(settled(&text, Some("4.5"))?, Ok(crates("4.5")));
    Ok(())
}
