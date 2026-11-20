//! The meaning of the ranks of a path (amendment 1): its form in names, its resolution, and
//! the capacity every declared type fits in.

use t3dd_base::FieldPath;
use t3dd_reflect::{
    ReflectError, Reflected, check_field_paths_fit, resolve, resolve_mut, value_as,
    write_path_names,
};

use crate::Outcome;
use crate::reader::{path, spawn_expected};
use crate::types::{Node, Shape, Spawn, TooDeep, declared};

fn names(path: &FieldPath) -> Result<String, core::fmt::Error> {
    let mut out = String::new();
    write_path_names(Spawn::TYPE_DESC, path, &mut out)?;
    Ok(out)
}

#[test]
fn paths_in_names() -> Outcome {
    let cases: [(&[u32], &str); 9] = [
        (&[], "/"),
        (&[0], "/count"),
        (&[11, 3, 0], "/items/3/count"),
        (&[6, 1, 0], "/shape/sphere/radius"),
        (&[6, 2, 0], "/shape/circle"),
        (&[6, 3, 1], "/shape/segment/1"),
        (&[9, 0], "/height"),
        (&[5], "/lift"),
        (&[99, 4], "/#99/#4"),
    ];
    for (ranks, expected) in cases {
        assert_eq!(names(&path(ranks)?)?, expected, "{ranks:?}");
    }
    let mut cut = path(&[0])?;
    cut.mark_truncated();
    assert_eq!(names(&cut)?, "/count/…");
    Ok(())
}

#[test]
fn paths_resolve_by_the_meaning_of_their_ranks() -> Outcome {
    let mut spawn = spawn_expected();
    let count = resolve(&spawn, &path(&[11, 1, 0])?)?;
    assert_eq!(value_as::<u16>(count), Some(&2));
    let radius = resolve_mut(&mut spawn, &path(&[6, 1, 0])?)?;
    radius.set_from(&6.5f32)?;
    assert_eq!(spawn.shape, Shape::Sphere { radius: 6.5 });
    // An optional value takes no step: a path past it reaches inside.
    let lift = resolve(&spawn, &path(&[5])?)?;
    assert_eq!(value_as::<Option<f64>>(lift), Some(&Some(1.5)));
    // A variant that is not the current one, a rank the type does not have.
    for refused in [&[6, 2, 0][..], &[6, 9], &[99], &[0, 1], &[11, 7, 0]] {
        assert_eq!(
            resolve(&spawn, &path(refused)?).err(),
            Some(ReflectError::NoSuchField),
            "{refused:?}"
        );
    }
    // A read-only field is not written by path; a cut path is refused.
    assert_eq!(
        resolve_mut(&mut spawn, &path(&[12])?).err(),
        Some(ReflectError::ReadOnly)
    );
    assert!(resolve(&spawn, &path(&[12])?).is_ok());
    let mut cut = path(&[0])?;
    cut.mark_truncated();
    assert_eq!(resolve(&spawn, &cut).err(), Some(ReflectError::PathTooLong));
    Ok(())
}

#[test]
fn declared_types_fit_field_paths() -> Outcome {
    for desc in declared() {
        check_field_paths_fit(desc)?;
    }
    // A recursive type is walked once: its paths are refused where they are built.
    check_field_paths_fit(Node::TYPE_DESC)?;
    // One list too many: refused, with the type and the path.
    let refused = check_field_paths_fit(TooDeep::TYPE_DESC)
        .err()
        .ok_or("refused")?;
    assert!(refused.path.is_truncated());
    let text = refused.to_string();
    assert!(
        text.starts_with("type `test.too_deep`: the path /lists/"),
        "{text}"
    );
    assert!(text.contains("/…"), "{text}");
    Ok(())
}
