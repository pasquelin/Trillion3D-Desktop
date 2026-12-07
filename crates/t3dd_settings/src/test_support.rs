//! What the tests of this crate and of the crates that declare settings share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates): the origin of a file of the tests, a file that gives values, the effective common value
//! of a setting.

use t3dd_collections::ContentHash;

use crate::{
    Address, DeclIndex, EntryValue, FileLayer, FileOrigin, FilePosition, Lookup,
    ParsedSettingsFile, SettingValue, SettingsRegistry,
};

/// Fixed (format): the path of the project file of the tests.
pub const PROJECT_FILE_PATH: &str = "settings/project.toml";

/// The origin of the file `path` of `layer`, its content named by its path.
pub fn file_origin(layer: FileLayer, path: &str) -> FileOrigin {
    FileOrigin {
        layer,
        path: Box::from(path),
        content: ContentHash::of(path.as_bytes()),
    }
}

/// The file of `origin` giving `values`, each on its own line from the first, named through
/// `index`.
pub fn file_with_values(
    index: &DeclIndex,
    origin: FileOrigin,
    values: &[(&str, SettingValue)],
) -> ParsedSettingsFile {
    let mut parsed = ParsedSettingsFile::new(origin);
    for (line, (name, value)) in (1..).zip(values) {
        parsed.push_value(
            index,
            name,
            EntryValue::Value(value.clone()),
            FilePosition { line, column: 1 },
        );
    }
    parsed
}

/// The project file of the tests giving `values`, named through `index`.
pub fn project_file(index: &DeclIndex, values: &[(&str, SettingValue)]) -> ParsedSettingsFile {
    file_with_values(
        index,
        file_origin(FileLayer::Project, PROJECT_FILE_PATH),
        values,
    )
}

/// The effective common value of `name` in `registry`; `None` when no setting has that name
/// or it has no value.
pub fn common_value(registry: &SettingsRegistry, name: &str) -> Option<SettingValue> {
    let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
        return None;
    };
    registry.effective(key, Address::Common).cloned()
}
