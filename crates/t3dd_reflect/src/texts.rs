//! The level "texts" of the reflection: documentation, titles, categories and hints of the
//! editor. Kept only with the option `descriptions` (the build setting
//! `reflect.descriptions`); without it the texts are dropped where they are built, and
//! every reader below answers `None`.
//!
//! The descriptors always hold a reference to their texts, so that a descriptor written by
//! hand in any crate compiles whatever the options of this one: the texts are built by the
//! constant functions below, never by a struct literal. Without the option, those functions
//! keep nothing, and the literals they were given are not stored in the binary.

/// How the inspector of the editor shows a field (`editor(display = "…")`). It never guesses
/// that four floats are a color.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EditorDisplay {
    /// A color picker.
    Color,
    /// An angle.
    Angle,
    /// A length.
    Length,
    /// A slider between the bounds of the field.
    Slider,
    /// Not shown.
    Hidden,
}

/// A builder method that keeps a text with the option `descriptions` and drops it without.
macro_rules! text_setter {
    ($(#[$doc:meta])* $name:ident($param:ident: $ty:ty) => $field:ident = $value:expr) => {
        $(#[$doc])*
        pub const fn $name(self, $param: $ty) -> Self {
            #[cfg(feature = "descriptions")]
            {
                Self {
                    $field: $value,
                    ..self
                }
            }
            #[cfg(not(feature = "descriptions"))]
            {
                let _ = $param;
                self
            }
        }
    };
}

/// A reader of an optional text: `None` without the option `descriptions`.
macro_rules! text_getter {
    ($(#[$doc:meta])* $name:ident: $ty:ty) => {
        $(#[$doc])*
        pub fn $name(&self) -> Option<$ty> {
            #[cfg(feature = "descriptions")]
            {
                self.$name
            }
            #[cfg(not(feature = "descriptions"))]
            {
                None
            }
        }
    };
}

/// The documentation, when kept and not empty.
macro_rules! doc_getter {
    () => {
        /// The documentation; `None` without the option `descriptions` or when empty.
        pub fn doc(&self) -> Option<&'static str> {
            #[cfg(feature = "descriptions")]
            {
                Some(self.doc).filter(|doc| !doc.is_empty())
            }
            #[cfg(not(feature = "descriptions"))]
            {
                None
            }
        }
    };
}

/// The texts of a type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TypeTexts {
    #[cfg(feature = "descriptions")]
    doc: &'static str,
    #[cfg(feature = "descriptions")]
    title: Option<&'static str>,
    #[cfg(feature = "descriptions")]
    category: Option<&'static str>,
    #[cfg(feature = "descriptions")]
    display: Option<EditorDisplay>,
}

/// The texts of a field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FieldTexts {
    #[cfg(feature = "descriptions")]
    doc: &'static str,
    #[cfg(feature = "descriptions")]
    title: Option<&'static str>,
    #[cfg(feature = "descriptions")]
    category: Option<&'static str>,
    #[cfg(feature = "descriptions")]
    group: Option<&'static str>,
    #[cfg(feature = "descriptions")]
    order: Option<u32>,
    #[cfg(feature = "descriptions")]
    display: Option<EditorDisplay>,
    #[cfg(feature = "descriptions")]
    multi_edit: bool,
}

/// The texts of a variant of an enumeration.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VariantTexts {
    #[cfg(feature = "descriptions")]
    doc: &'static str,
    #[cfg(feature = "descriptions")]
    title: Option<&'static str>,
}

impl TypeTexts {
    /// No text.
    pub const NONE: Self = Self::documented("");

    /// The documentation of the type, nothing else.
    pub const fn documented(doc: &'static str) -> Self {
        #[cfg(feature = "descriptions")]
        {
            Self {
                doc,
                title: None,
                category: None,
                display: None,
            }
        }
        #[cfg(not(feature = "descriptions"))]
        {
            let _ = doc;
            Self {}
        }
    }

    text_setter!(
        /// With a title.
        titled(title: &'static str) => title = Some(title)
    );
    text_setter!(
        /// In a category of the menu "add a component".
        in_category(category: &'static str) => category = Some(category)
    );
    text_setter!(
        /// Shown by default in this form.
        shown_as(display: EditorDisplay) => display = Some(display)
    );

    doc_getter!();
    text_getter!(
        /// The title.
        title: &'static str
    );
    text_getter!(
        /// The category.
        category: &'static str
    );
    text_getter!(
        /// The form the editor shows it in.
        display: EditorDisplay
    );
}

impl FieldTexts {
    /// No text; edited across several objects at once.
    pub const NONE: Self = Self::documented("");

    /// The documentation of the field, nothing else; edited across several objects.
    pub const fn documented(doc: &'static str) -> Self {
        #[cfg(feature = "descriptions")]
        {
            Self {
                doc,
                title: None,
                category: None,
                group: None,
                order: None,
                display: None,
                multi_edit: true,
            }
        }
        #[cfg(not(feature = "descriptions"))]
        {
            let _ = doc;
            Self {}
        }
    }

    text_setter!(
        /// With a title.
        titled(title: &'static str) => title = Some(title)
    );
    text_setter!(
        /// In a category.
        in_category(category: &'static str) => category = Some(category)
    );
    text_setter!(
        /// In a section of the inspector that folds.
        in_group(group: &'static str) => group = Some(group)
    );
    text_setter!(
        /// At this rank of display, instead of the order of the fields.
        ordered(order: u32) => order = Some(order)
    );
    text_setter!(
        /// Shown in this form.
        shown_as(display: EditorDisplay) => display = Some(display)
    );
    text_setter!(
        /// Whether a value is edited across several objects at once; `false` where a value
        /// common to N objects has no meaning (an identity, a link, a group key).
        edited_together(multi_edit: bool) => multi_edit = multi_edit
    );

    doc_getter!();
    text_getter!(
        /// The title.
        title: &'static str
    );
    text_getter!(
        /// The category.
        category: &'static str
    );
    text_getter!(
        /// The section of the inspector.
        group: &'static str
    );
    text_getter!(
        /// The rank of display.
        order: u32
    );
    text_getter!(
        /// The form the editor shows it in.
        display: EditorDisplay
    );

    /// Whether a value is edited across several objects at once; `None` without the option
    /// `descriptions`.
    pub fn multi_edit(&self) -> Option<bool> {
        #[cfg(feature = "descriptions")]
        {
            Some(self.multi_edit)
        }
        #[cfg(not(feature = "descriptions"))]
        {
            None
        }
    }
}

impl VariantTexts {
    /// No text.
    pub const NONE: Self = Self::documented("");

    /// The documentation of the variant.
    pub const fn documented(doc: &'static str) -> Self {
        #[cfg(feature = "descriptions")]
        {
            Self { doc, title: None }
        }
        #[cfg(not(feature = "descriptions"))]
        {
            let _ = doc;
            Self {}
        }
    }

    text_setter!(
        /// With a title.
        titled(title: &'static str) => title = Some(title)
    );

    doc_getter!();
    text_getter!(
        /// The title.
        title: &'static str
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: FieldTexts = FieldTexts::documented("The speed.")
        .titled("Speed")
        .in_category("motion")
        .in_group("advanced")
        .ordered(3)
        .shown_as(EditorDisplay::Slider)
        .edited_together(false);

    const TYPE: TypeTexts = TypeTexts::documented("A body.")
        .titled("Body")
        .in_category("physics")
        .shown_as(EditorDisplay::Color);

    #[cfg(feature = "descriptions")]
    #[test]
    fn texts_are_kept_with_descriptions() {
        assert_eq!(FIELD.doc(), Some("The speed."));
        assert_eq!(FIELD.title(), Some("Speed"));
        assert_eq!(FIELD.category(), Some("motion"));
        assert_eq!(FIELD.group(), Some("advanced"));
        assert_eq!(FIELD.order(), Some(3));
        assert_eq!(FIELD.display(), Some(EditorDisplay::Slider));
        assert_eq!(FIELD.multi_edit(), Some(false));
        assert_eq!(FieldTexts::NONE.multi_edit(), Some(true));
        assert_eq!(FieldTexts::NONE.doc(), None);
        assert_eq!(TYPE.doc(), Some("A body."));
        assert_eq!(TYPE.title(), Some("Body"));
        assert_eq!(TYPE.category(), Some("physics"));
        assert_eq!(TYPE.display(), Some(EditorDisplay::Color));
        let variant = VariantTexts::documented("A sphere.").titled("Sphere");
        assert_eq!(variant.doc(), Some("A sphere."));
        assert_eq!(variant.title(), Some("Sphere"));
    }

    #[cfg(not(feature = "descriptions"))]
    #[test]
    fn texts_are_dropped_without_descriptions() {
        assert_eq!(size_of::<FieldTexts>(), 0);
        assert_eq!(size_of::<TypeTexts>(), 0);
        assert_eq!(size_of::<VariantTexts>(), 0);
        assert_eq!(FIELD.doc(), None);
        assert_eq!(FIELD.display(), None);
        assert_eq!(FIELD.multi_edit(), None);
        assert_eq!(TYPE.category(), None);
        assert_eq!(VariantTexts::documented("A sphere.").doc(), None);
    }
}
