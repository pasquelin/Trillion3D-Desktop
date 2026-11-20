//! The vectors, matrices and world positions of the maths, through their public fields and
//! accessors. A vector or a matrix is a list of a fixed count of `f32` (a matrix by
//! columns, as its fields hold it): a document writes `[12.5, 0.0, -3.25]`. A world
//! position is read and written whole, as three `f64`.

use t3dd_math::{Mat3, Mat4, Quat, Vec3, Vec4, WorldPosition};

use super::reflect_scalar;
use crate::desc::{FieldDesc, TypeDesc, ValueKind};
use crate::error::ReflectError;
use crate::reflect::{Reflect, Reflected, boxed_default, value_as};
use crate::visit::ValueVisitor;

/// The width of the floats of the vectors and matrices.
const F32_BITS: u8 = 32;

/// The item of every vector and matrix.
const F32_ITEM: &[FieldDesc] = &[FieldDesc::of::<f32>("item")];

reflect_scalar!(
    WorldPosition,
    "math.world_position",
    ValueKind::WorldPosition,
    Some(boxed_default::<WorldPosition>),
    |value, visitor| visitor.world_position(value.to_array())
);

/// Reflects a type of the maths as a fixed list of `f32`: the fields named, in order.
macro_rules! reflect_float_list {
    ($ty:ty, $name:literal, $count:literal, [$($($place:ident).+),+]) => {
        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::List {
                fixed: Some($count),
            };
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
                $name,
                ValueKind::List {
                    fixed: Some($count),
                },
                F32_ITEM,
                Some(boxed_default::<$ty>),
            );
        }

        impl Reflect for $ty {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn Reflect> {
                let items: [&f32; $count] = [$(&self.$($place).+),+];
                items.get(index).map(|item| *item as &dyn Reflect)
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                let items: [&mut f32; $count] = [$(&mut self.$($place).+),+];
                items
                    .into_iter()
                    .nth(index)
                    .map(|item| item as &mut dyn Reflect)
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                let items: [f32; $count] = [$(self.$($place).+),+];
                visitor.begin_list(items.len());
                for item in items {
                    visitor.float(f64::from(item), F32_BITS);
                }
                visitor.end_list();
            }

            fn item_count(&self) -> usize {
                $count
            }

            fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
                match count.cmp(&$count) {
                    core::cmp::Ordering::Equal => Ok(()),
                    core::cmp::Ordering::Less => Err(ReflectError::TooShort),
                    core::cmp::Ordering::Greater => Err(ReflectError::TooLong),
                }
            }
        }
    };
}

reflect_float_list!(Vec3, "math.vec3", 3, [x, y, z]);
reflect_float_list!(Vec4, "math.vec4", 4, [x, y, z, w]);
reflect_float_list!(Quat, "math.quat", 4, [x, y, z, w]);
reflect_float_list!(
    Mat3,
    "math.mat3",
    9,
    [
        x_axis.x, x_axis.y, x_axis.z, y_axis.x, y_axis.y, y_axis.z, z_axis.x, z_axis.y, z_axis.z
    ]
);
reflect_float_list!(
    Mat4,
    "math.mat4",
    16,
    [
        x_axis.x, x_axis.y, x_axis.z, x_axis.w, y_axis.x, y_axis.y, y_axis.z, y_axis.w, z_axis.x,
        z_axis.y, z_axis.z, z_axis.w, w_axis.x, w_axis.y, w_axis.z, w_axis.w
    ]
);
