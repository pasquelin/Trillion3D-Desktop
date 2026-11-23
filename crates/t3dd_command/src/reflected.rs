//! Reflection written by hand for the argument and result types of this crate's own
//! commands: a descriptor and a `Reflect` that reach each field by its rank, as the
//! derivation of `t3dd_reflect` would write them (a descriptor written by hand is worth a
//! derived one). The documentation of each field is its texts, at the level "texts".

/// The stable name of a field: its own, or the one given after `as` (a name that is a
/// keyword of Rust, `return`).
macro_rules! field_name {
    ($field:ident) => {
        stringify!($field)
    };
    ($field:ident $rename:literal) => {
        $rename
    };
}

/// Counts the fields given, as a constant.
macro_rules! count_fields {
    () => { 0_usize };
    ($head:ident $($tail:ident)*) => { 1_usize + $crate::reflected::count_fields!($($tail)*) };
}

/// A structure of named fields with its descriptor and its `Reflect`. Each field gives its
/// type, and may refine its descriptor with a chain of builder calls in brackets
/// (`[.with_range(…)]`), and take a stable name of its own (`as "return"`). The structure
/// derives `Clone`, `Debug`, `Default` and `PartialEq`.
macro_rules! reflected_struct {
    (
        $(#[doc = $doc:literal])*
        $vis:vis struct $name:ident = $stable:literal {
            $(
                $(#[doc = $fdoc:literal])*
                $fvis:vis $field:ident $(as $rename:literal)? : $ty:ty $([ $($chain:tt)* ])?
            ),* $(,)?
        }
    ) => {
        $(#[doc = $doc])*
        #[derive(Clone, Debug, Default, PartialEq)]
        $vis struct $name {
            $(
                $(#[doc = $fdoc])*
                $fvis $field: $ty,
            )*
        }

        impl $name {
            /// The descriptors of the fields, in order.
            const FIELDS: &'static [t3dd_reflect::FieldDesc] = &[
                $(
                    t3dd_reflect::FieldDesc::of::<$ty>($crate::reflected::field_name!($field $($rename)?))
                        $($($chain)*)?
                        .with_texts(&t3dd_reflect::FieldTexts::documented(concat!($($fdoc),*))),
                )*
            ];
        }

        impl t3dd_reflect::Reflected for $name {
            const VALUE_KIND: t3dd_reflect::ValueKind = t3dd_reflect::ValueKind::Composite;
            const TYPE_DESC: &'static t3dd_reflect::TypeDesc = &t3dd_reflect::TypeDesc::structure(
                $stable,
                1,
                $name::FIELDS,
                Some(t3dd_reflect::boxed_default::<$name>),
            )
            .with_texts(&t3dd_reflect::TypeTexts::documented(concat!($($doc),*)));

            fn starting() -> Option<Self> {
                Some(Self::default())
            }

            fn from_reflected(value: &dyn t3dd_reflect::Reflect) -> Option<Self> {
                t3dd_reflect::value_as::<Self>(value).cloned()
            }
        }

        impl t3dd_reflect::Reflect for $name {
            fn type_desc(&self) -> &'static t3dd_reflect::TypeDesc {
                <Self as t3dd_reflect::Reflected>::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn t3dd_reflect::Reflect> {
                let fields: [&dyn t3dd_reflect::Reflect;
                    $crate::reflected::count_fields!($($field)*)] = [$(&self.$field),*];
                fields.get(index).copied()
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn t3dd_reflect::Reflect> {
                let fields: [&mut dyn t3dd_reflect::Reflect;
                    $crate::reflected::count_fields!($($field)*)] = [$(&mut self.$field),*];
                fields.into_iter().nth(index)
            }

            fn set_from(
                &mut self,
                other: &dyn t3dd_reflect::Reflect,
            ) -> Result<(), t3dd_reflect::ReflectError> {
                *self = t3dd_reflect::value_as::<Self>(other)
                    .ok_or(t3dd_reflect::ReflectError::TypeMismatch)?
                    .clone();
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn t3dd_reflect::ValueVisitor) {
                t3dd_reflect::visit_composite(self, visitor);
            }
        }
    };
}

/// An enumeration of variants without data: a choice, written as its variant's name. The
/// first variant is the starting one.
macro_rules! reflected_choice {
    (
        $(#[doc = $doc:literal])*
        $vis:vis enum $name:ident = $stable:literal {
            $(
                $(#[doc = $vdoc:literal])*
                $variant:ident = $text:literal
            ),+ $(,)?
        }
    ) => {
        $(#[doc = $doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        $vis enum $name {
            $(
                $(#[doc = $vdoc])*
                $variant,
            )+
        }

        impl $name {
            /// Every variant, in order.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The descriptors of the variants, in order.
            const VARIANTS: &'static [t3dd_reflect::VariantDesc] = &[
                $(
                    t3dd_reflect::VariantDesc::unit($text)
                        .with_texts(&t3dd_reflect::VariantTexts::documented(concat!($($vdoc),*))),
                )+
            ];

            /// The rank of the variant.
            fn rank(self) -> usize {
                Self::ALL.iter().position(|variant| *variant == self).unwrap_or_default()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::ALL[0]
            }
        }

        impl t3dd_reflect::Reflected for $name {
            const VALUE_KIND: t3dd_reflect::ValueKind = t3dd_reflect::ValueKind::Composite;
            const TYPE_DESC: &'static t3dd_reflect::TypeDesc = &t3dd_reflect::TypeDesc::enumeration(
                $stable,
                1,
                $name::VARIANTS,
                Some(t3dd_reflect::boxed_default::<$name>),
            )
            .with_texts(&t3dd_reflect::TypeTexts::documented(concat!($($doc),*)));

            fn starting() -> Option<Self> {
                Some(Self::default())
            }

            fn from_reflected(value: &dyn t3dd_reflect::Reflect) -> Option<Self> {
                t3dd_reflect::value_as::<Self>(value).copied()
            }
        }

        impl t3dd_reflect::Reflect for $name {
            fn type_desc(&self) -> &'static t3dd_reflect::TypeDesc {
                <Self as t3dd_reflect::Reflected>::TYPE_DESC
            }

            fn field(&self, _index: usize) -> Option<&dyn t3dd_reflect::Reflect> {
                None
            }

            fn field_mut(&mut self, _index: usize) -> Option<&mut dyn t3dd_reflect::Reflect> {
                None
            }

            fn set_from(
                &mut self,
                other: &dyn t3dd_reflect::Reflect,
            ) -> Result<(), t3dd_reflect::ReflectError> {
                *self = *t3dd_reflect::value_as::<Self>(other)
                    .ok_or(t3dd_reflect::ReflectError::TypeMismatch)?;
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn t3dd_reflect::ValueVisitor) {
                t3dd_reflect::visit_composite(self, visitor);
            }

            fn variant_rank(&self) -> Option<usize> {
                Some(self.rank())
            }

            fn select_variant(&mut self, rank: usize) -> Result<(), t3dd_reflect::ReflectError> {
                *self = *Self::ALL
                    .get(rank)
                    .ok_or(t3dd_reflect::ReflectError::NoSuchField)?;
                Ok(())
            }
        }
    };
}

pub(crate) use {count_fields, field_name, reflected_choice, reflected_struct};
