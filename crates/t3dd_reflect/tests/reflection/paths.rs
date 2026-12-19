//! The meaning of the ranks of a path (`004-monde-entites-et-composants`): its form in names, its resolution, and
//! the capacity every declared type fits in.

use core::sync::atomic::{AtomicUsize, Ordering};

use t3dd_base::FieldPath;
use t3dd_reflect::{
    FieldDesc, Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor,
    check_field_paths_fit, copy_value, resolve, resolve_mut, value_as, visit_composite,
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
    // Cut before its first step: the mark alone.
    let mut empty = FieldPath::EMPTY;
    empty.mark_truncated();
    assert_eq!(names(&empty)?, "/…");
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

/// The descriptors of the levels below asked for: each step of a walk asks for one.
static LEVEL_LOOKUPS: AtomicUsize = AtomicUsize::new(0);

/// The descriptor of `T`, counted.
fn counted<T: Reflected>() -> &'static TypeDesc {
    LEVEL_LOOKUPS.fetch_add(1, Ordering::Relaxed);
    T::TYPE_DESC
}

/// A structure of two fields of the type `$inner`: each level doubles the paths below it.
macro_rules! doubling {
    ($($name:ident($inner:ty, $stable:literal);)*) => {$(
        #[derive(Clone, Debug, Default, PartialEq)]
        struct $name {
            left: $inner,
            right: $inner,
        }

        impl Reflected for $name {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
                core::any::TypeId::of::<Self>(),
                $stable,
                1,
                &[
                    FieldDesc {
                        kind: counted::<$inner>,
                        ..FieldDesc::of::<$inner>("left")
                    },
                    FieldDesc {
                        kind: counted::<$inner>,
                        ..FieldDesc::of::<$inner>("right")
                    },
                ],
                None,
            );
        }

        impl Reflect for $name {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn Reflect> {
                match index {
                    0 => Some(&self.left),
                    1 => Some(&self.right),
                    _ => None,
                }
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                match index {
                    0 => Some(&mut self.left),
                    1 => Some(&mut self.right),
                    _ => None,
                }
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                copy_value(self, other)
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visit_composite(self, visitor);
            }
        }
    )*};
}

doubling! {
    Level1(u8, "test.level_1");
    Level2(Level1, "test.level_2");
    Level3(Level2, "test.level_3");
    Level4(Level3, "test.level_4");
    Level5(Level4, "test.level_5");
    Level6(Level5, "test.level_6");
    Level7(Level6, "test.level_7");
    Level8(Level7, "test.level_8");
    Level9(Level8, "test.level_9");
    Level10(Level9, "test.level_10");
    Level11(Level10, "test.level_11");
    Level12(Level11, "test.level_12");
    Level13(Level12, "test.level_13");
    Level14(Level13, "test.level_14");
    Level15(Level14, "test.level_15");
    Level16(Level15, "test.level_16");
    Level17(Level16, "test.level_17");
    Level18(Level17, "test.level_18");
    Level19(Level18, "test.level_19");
    Level20(Level19, "test.level_20");
    Level21(Level20, "test.level_21");
    Level22(Level21, "test.level_22");
    Level23(Level22, "test.level_23");
    Level24(Level23, "test.level_24");
}

#[test]
fn a_type_that_comes_back_is_walked_once() -> Outcome {
    // 2²⁴ paths, through 24 types: walked once each, as long as the path does not grow.
    // Each type is entered twice, once by each field: the work is linear in the types.
    LEVEL_LOOKUPS.store(0, Ordering::Relaxed);
    check_field_paths_fit(Level24::TYPE_DESC)?;
    let lookups = LEVEL_LOOKUPS.load(Ordering::Relaxed);
    assert!(lookups <= 2 * 24, "{lookups} descriptors asked for");
    Ok(())
}
