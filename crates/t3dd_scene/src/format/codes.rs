//! The codes the reading and the writing of a scene file give, in the domain `scene`: the
//! errors that refuse a file, and the remarks of an opening that succeeds (each goes out by
//! its channel, docs/design/scene.md §9, « Signalements »). A closed list: `ALL` holds it.

use t3dd_base::ErrorCode;

t3dd_base::error_code!(
    /// A text that is not valid TOML, a block that breaks the grammar of the format, or a
    /// conflict marker left by a merge.
    pub PARSE_FAILED = "scene.parse_failed"
);
t3dd_base::error_code!(
    /// A format more recent than the engine: the grammar itself may have changed.
    pub FORMAT_TOO_NEW = "scene.format_too_new"
);
t3dd_base::error_code!(
    /// A file whose `format` key names no format of the engine.
    pub FORMAT_UNKNOWN = "scene.format_unknown"
);
t3dd_base::error_code!(
    /// A block more recent than the code: kept as is, read only, not projected.
    pub TYPE_VERSION_TOO_NEW = "scene.type_version_too_new"
);
t3dd_base::error_code!(
    /// An older block that no declared step brings to the version of the code: kept as is.
    pub MIGRATION_MISSING = "scene.migration_missing"
);
t3dd_base::error_code!(
    /// A component of a module the project does not take: kept as is.
    pub MODULE_MISSING = "scene.module_missing"
);
t3dd_base::error_code!(
    /// A type its module no longer declares: kept as is.
    pub TYPE_RETIRED = "scene.type_retired"
);
t3dd_base::error_code!(
    /// A field absent from a block, filled with the starting value of its type.
    pub FIELD_FILLED = "scene.field_filled"
);
t3dd_base::error_code!(
    /// A field the type no longer knows: kept as is, written again after the known fields.
    pub FIELD_UNKNOWN = "scene.field_unknown"
);
t3dd_base::error_code!(
    /// A value out of its bounds or of the wrong kind: the block is kept as is.
    pub VALUE_INVALID = "scene.value_invalid"
);
t3dd_base::error_code!(
    /// A key the format reserves for a later use: kept as is and written again.
    pub RESERVED_KEY_KEPT = "scene.reserved_key_kept"
);
t3dd_base::error_code!(
    /// A kind of curve, or an edge of a curve, that the engine does not know: kept, never
    /// evaluated.
    pub CURVE_KIND_UNKNOWN = "scene.curve_kind_unknown"
);
t3dd_base::error_code!(
    /// A path where the identity of an asset or the name of an event is due: refused, kept.
    pub ASSET_PATH_REFUSED = "scene.asset_path_refused"
);
t3dd_base::error_code!(
    /// A delta of a cell whose base is no longer the fingerprint of the cell: kept, never
    /// applied.
    pub CELL_DELTA_BASE_CHANGED = "scene.cell_delta_base_changed"
);
t3dd_base::error_code!(
    /// A game save more recent than the game: refused, the versions named.
    pub SAVE_NEWER_THAN_GAME = "scene.save_newer_than_game"
);
t3dd_base::error_code!(
    /// A value the writer cannot put in TOML: an empty optional value inside a list, a
    /// reference to an entity the document does not hold, a component that is not a
    /// structure.
    pub VALUE_UNWRITABLE = "scene.value_unwritable"
);
t3dd_base::error_code!(
    /// A file larger than the reader addresses (4 GiB): to be cut into shards.
    pub FILE_TOO_LARGE = "scene.file_too_large"
);

/// Every code of the reading and the writing of a scene file.
pub static ALL: &[&ErrorCode] = &[
    &PARSE_FAILED,
    &FORMAT_TOO_NEW,
    &FORMAT_UNKNOWN,
    &TYPE_VERSION_TOO_NEW,
    &MIGRATION_MISSING,
    &MODULE_MISSING,
    &TYPE_RETIRED,
    &FIELD_FILLED,
    &FIELD_UNKNOWN,
    &VALUE_INVALID,
    &RESERVED_KEY_KEPT,
    &CURVE_KIND_UNKNOWN,
    &ASSET_PATH_REFUSED,
    &CELL_DELTA_BASE_CHANGED,
    &SAVE_NEWER_THAN_GAME,
    &VALUE_UNWRITABLE,
    &FILE_TOO_LARGE,
];
