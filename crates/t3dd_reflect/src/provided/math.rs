//! The vectors, matrices and world positions of the maths, through their public fields and
//! accessors. A vector or a matrix is a list of a fixed count of `f32` (a matrix by
//! columns, as its fields hold it): a document writes `[12.5, 0.0, -3.25]`. A world
//! position is read and written whole, as three `f64`.

use t3dd_math::{Mat3, Mat4, Quat, Vec3, Vec4, WorldPosition};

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
    Some(boxed_default::<WorldPosition>),
    Some(WorldPosition::default()),
    |value, visitor| visitor.world_position(value.to_array())
);

/// Reflects a type of the maths as a fixed list of `f32`: each item named by its rank, so
/// that an access reaches one field, never a table of all of them.
macro_rules! reflect_float_list {
    ($ty:ty, $name:literal, $count:literal, [$($rank:literal => $($place:ident).+),+]) => {
        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::List {
                fixed: Some($count),
            };
            const ITEM_KIND: ValueKind = ValueKind::Float { bits: BITS_32 };
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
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
                match index {
                    $($rank => Some(&self.$($place).+),)+
                    _ => None,
                }
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                match index {
                    $($rank => Some(&mut self.$($place).+),)+
                    _ => None,
                }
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

reflect_float_list!(Vec3, "math.vec3", 3, [0 => x, 1 => y, 2 => z]);
reflect_float_list!(Vec4, "math.vec4", 4, [0 => x, 1 => y, 2 => z, 3 => w]);
reflect_float_list!(Quat, "math.quat", 4, [0 => x, 1 => y, 2 => z, 3 => w]);
reflect_float_list!(
    Mat3,
    "math.mat3",
    9,
    [
        0 => x_axis.x, 1 => x_axis.y, 2 => x_axis.z,
        3 => y_axis.x, 4 => y_axis.y, 5 => y_axis.z,
        6 => z_axis.x, 7 => z_axis.y, 8 => z_axis.z
    ]
);
reflect_float_list!(
    Mat4,
    "math.mat4",
    16,
    [
        0 => x_axis.x, 1 => x_axis.y, 2 => x_axis.z, 3 => x_axis.w,
        4 => y_axis.x, 5 => y_axis.y, 6 => y_axis.z, 7 => y_axis.w,
        8 => z_axis.x, 9 => z_axis.y, 10 => z_axis.z, 11 => z_axis.w,
        12 => w_axis.x, 13 => w_axis.y, 14 => w_axis.z, 15 => w_axis.w
    ]
);
