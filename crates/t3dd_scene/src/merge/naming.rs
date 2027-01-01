//! What a conflict names of a table: the one writing of it, which the merge lists and the
//! settling of a conflict finds again.

use crate::diff::tree::{INCLUDE_DOCUMENT, VARIANT_NAME};
use crate::format::syntax::read::VERSION_SEPARATOR;
use crate::format::syntax::tree::{COMPONENT, FIELD, TARGET};
use crate::format::syntax::{SourceTree, Table, TableKind};
use crate::merge::conflict::{
    INCLUDE_COMPONENT, META_COMPONENT, REMOVED_COMPONENT, SETTINGS_PREFIX, VARIANT_COMPONENT,
    VARIANT_SEPARATOR,
};

/// What names a table, or one of its entries, in a conflict.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct Named {
    pub(crate) component: Option<String>,
    pub(crate) field: Option<String>,
    pub(crate) target: Option<String>,
}

/// The stable type name of the key of a component (`spatial.placement@1`), without its version: an
/// override, or a track, of one field is the same at two versions of its type.
pub(crate) fn type_of(key: &str) -> &str {
    key.rsplit_once(VERSION_SEPARATOR)
        .map_or(key, |(name, _)| name)
}

/// The name of the variant `table` of `tree`.
pub(crate) fn variant_name<'t>(tree: &'t SourceTree, table: &Table) -> &'t str {
    tree.entry(table, VARIANT_NAME)
        .and_then(|entry| tree.text(entry))
        .unwrap_or_default()
}

/// What a conflict names of `table` of `tree`; `variant`, for an override of a variant, is the
/// name of that variant.
pub(crate) fn name_of(tree: &SourceTree, table: &Table, variant: &str) -> Named {
    let text = |key: &str| {
        tree.entry(table, key)
            .and_then(|entry| tree.text(entry))
            .map(str::to_owned)
    };
    let component = || text(COMPONENT).map(|key| type_of(&key).to_owned());
    let of = |component: &str, target: Option<String>| Named {
        component: Some(component.to_owned()),
        field: None,
        target,
    };
    match table.kind() {
        TableKind::Head | TableKind::ObjectKeys | TableKind::Curve => Named::default(),
        TableKind::Settings => of(&format!("{SETTINGS_PREFIX}{}", tree.name(table)), None),
        TableKind::Component | TableKind::Other { .. } | TableKind::Kept => {
            of(tree.name(table), None)
        }
        TableKind::Meta => of(META_COMPONENT, None),
        TableKind::Include => of(INCLUDE_COMPONENT, text(INCLUDE_DOCUMENT)),
        TableKind::Variant => of(
            VARIANT_COMPONENT,
            Some(variant_name(tree, table).to_owned()),
        ),
        TableKind::Removed => of(REMOVED_COMPONENT, text(TARGET)),
        TableKind::Override | TableKind::ObjectOverride | TableKind::Track => Named {
            component: component(),
            field: text(FIELD),
            target: text(TARGET),
        },
        TableKind::VariantOverride => Named {
            component: component(),
            field: text(FIELD),
            target: Some(format!(
                "{variant}{VARIANT_SEPARATOR}{}",
                text(TARGET).unwrap_or_default()
            )),
        },
    }
}
