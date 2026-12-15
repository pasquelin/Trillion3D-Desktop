//! The vectors, matrices and world positions of the maths, through their public fields and
//! accessors. A vector or a matrix is a list of a fixed count of `f32` (a matrix by
//! columns, as its fields hold it): a document writes `[12.5, 0.0, -3.25]`. A world
//! position is read and written whole, as three `f64`.

use t3dd_math::{
    AXES, MAT3_TERMS, MAT4_TERMS, Mat3, Mat4, QUAT_PARTS, Quat, VEC4_AXES, Vec3, Vec4,
    WorldPosition,
};

use super::{BITS_32, reflect_scalar, resize_fixed};
use crate::desc::{FieldDesc, TypeDesc, ValueKind};
use crate::error::ReflectError;
use crate::reflect::{Reflect, Reflected, boxed_default, value_as};
use crate::visit::ValueVisitor;

/// The item of every vector and matrix.
const F32_ITEM: &[FieldDesc] = &[FieldDesc::of::<f32>("item")];

reflect_scalar!(
    WorldPosition,
    "math.world_position",
    ValueKind::WorldPosition,
    Some(WorldPosition::default()),
    |value, visitor| visitor.world_position(value.to_array())
);

/// A rank among the items of a list, as a constant a pattern may name: `item_at!` writes one
/// arm per item, `ItemRank::<{ rank }>::INDEX`, where a literal rank would be written by
/// hand.
struct ItemRank<const RANK: usize>;

impl<const RANK: usize> ItemRank<RANK> {
    /// The rank, as the index of an item.
    const INDEX: usize = RANK;
}

/// The item at `index` among the items given, each at its place: one `match` on `index`,
/// one arm per item, its rank counted from the first, so the compiler makes of it what it
/// makes of a `match` whose ranks are written by hand.
macro_rules! item_at {
    ($index:ident; $($item:expr),+) => {
        item_at!(@arms $index, 0, []; $($item),+)
    };
    (@arms $index:ident, $rank:expr, [$($arms:tt)*];) => {
        match $index {
            $($arms)*
            _ => None,
        }
    };
    (@arms $index:ident, $rank:expr, [$($arms:tt)*]; $first:expr $(, $rest:expr)*) => {
        item_at!(
            @arms $index,
            $rank + 1,
            [$($arms)* ItemRank::<{ $rank }>::INDEX => Some($first),];
            $($rest),*
        )
    };
}

/// Reflects a type of the maths as a fixed list of `f32` of `$count` items, the count the
/// maths publish: each item named by its rank, its place among the fields given, so that an
/// access reaches one field, never a table of all of them. The crate does not build unless
/// as many fields are given as the maths count, none twice; their order is not checked when
/// it compiles: the test of the reflection of the maths reaches every item at its rank.
macro_rules! reflect_float_list {
    ($ty:ty, $name:literal, $count:expr, [$($($place:ident).+),+]) => {
        const _: () = {
            let fields = [$(stringify!($($place).+)),+];
            assert!(
                fields.len() == $count,
                concat!("the fields given for ", $name, " are as many as its items"),
            );
            let mut first = 0;
            while first < fields.len() {
                let mut other = first + 1;
                while other < fields.len() {
                    assert!(
                        !t3dd_base::same_text(fields[first].as_bytes(), fields[other].as_bytes()),
                        concat!("a field given for ", $name, " is given twice"),
                    );
                    other += 1;
                }
                first += 1;
            }
        };

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::List {
                fixed: Some(t3dd_base::noise::saturated_u32($count)),
            };
            const ITEM_KIND: ValueKind = ValueKind::Float { bits: BITS_32 };
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
                core::any::TypeId::of::<Self>(),
                $name,
                Self::VALUE_KIND,
                F32_ITEM,
                Some(boxed_default::<$ty>),
            );

            fn starting() -> Option<Self> {
                Some(<$ty>::default())
            }

            fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                value_as::<Self>(value).copied()
            }
        }

        impl Reflect for $ty {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn Reflect> {
                item_at!(index; $(&self.$($place).+),+)
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                item_at!(index; $(&mut self.$($place).+),+)
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visitor.begin_list($count);
                $(self.$($place).+.visit(visitor);)+
                visitor.end_list();
            }

            fn item_count(&self) -> usize {
                $count
            }

            fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
                resize_fixed(count, $count)
            }
        }
    };
}

reflect_float_list!(Vec3, "math.vec3", AXES, [x, y, z]);
reflect_float_list!(Vec4, "math.vec4", VEC4_AXES, [x, y, z, w]);
reflect_float_list!(Quat, "math.quat", QUAT_PARTS, [x, y, z, w]);
reflect_float_list!(
    Mat3,
    "math.mat3",
    MAT3_TERMS,
    [
        x_axis.x, x_axis.y, x_axis.z, y_axis.x, y_axis.y, y_axis.z, z_axis.x, z_axis.y, z_axis.z
    ]
);
reflect_float_list!(
    Mat4,
    "math.mat4",
    MAT4_TERMS,
    [
        x_axis.x, x_axis.y, x_axis.z, x_axis.w, y_axis.x, y_axis.y, y_axis.z, y_axis.w, z_axis.x,
        z_axis.y, z_axis.z, z_axis.w, w_axis.x, w_axis.y, w_axis.z, w_axis.w
    ]
);
