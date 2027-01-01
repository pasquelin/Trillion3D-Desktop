//! The codes the reading and the writing of a scene file give, in the domain `scene`: the
//! errors that refuse a file, and the remarks of an opening that succeeds (each goes out by
//! its channel, docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9, « Signalements »). A closed list: `ALL` holds it.

t3dd_base::error_codes! {
    /// A text that is not valid TOML, a block that breaks the grammar of the format, or a
    /// conflict marker left by a merge.
    pub PARSE_FAILED = "scene.parse_failed";
    /// A format more recent than the engine: the grammar itself may have changed.
    pub FORMAT_TOO_NEW = "scene.format_too_new";
    /// A file whose `format` key names no format of the engine.
    pub FORMAT_UNKNOWN = "scene.format_unknown";
    /// A block more recent than the code: kept as is, read only, not projected.
    pub TYPE_VERSION_TOO_NEW = "scene.type_version_too_new";
    /// An older block that no declared step brings to the version of the code: kept as is.
    pub MIGRATION_MISSING = "scene.migration_missing";
    /// A component of a module the project does not take: kept as is.
    pub MODULE_MISSING = "scene.module_missing";
    /// A type its module no longer declares: kept as is.
    pub TYPE_RETIRED = "scene.type_retired";
    /// A field absent from a block, filled with the starting value of its type.
    pub FIELD_FILLED = "scene.field_filled";
    /// A field the type no longer knows: kept as is, written again after the known fields.
    pub FIELD_UNKNOWN = "scene.field_unknown";
    /// A value out of its bounds or of the wrong kind: the block is kept as is.
    pub VALUE_INVALID = "scene.value_invalid";
    /// A key the format reserves for a later use: kept as is and written again.
    pub RESERVED_KEY_KEPT = "scene.reserved_key_kept";
    /// A kind of curve, or an edge of a curve, that the engine does not know: kept, never
    /// evaluated.
    pub CURVE_KIND_UNKNOWN = "scene.curve_kind_unknown";
    /// A path where the identity of an asset or the name of an event is due: refused, kept.
    pub ASSET_PATH_REFUSED = "scene.asset_path_refused";
    /// A delta of a cell whose base is no longer the fingerprint of the cell: kept, never
    /// applied.
    pub CELL_DELTA_BASE_CHANGED = "scene.cell_delta_base_changed";
    /// A game save more recent than the game: refused, the versions named.
    pub SAVE_NEWER_THAN_GAME = "scene.save_newer_than_game";
    /// A value the writer cannot put in TOML: an empty optional value inside a list, a
    /// reference to an entity the document does not hold, a component that is not a
    /// structure.
    pub VALUE_UNWRITABLE = "scene.value_unwritable";
    /// A file larger than the reader addresses (4 GiB): to be cut into shards.
    pub FILE_TOO_LARGE = "scene.file_too_large";
}

#[cfg(test)]
mod tests {
    use t3dd_base::ErrorCode;

    /// The code lists of the modules the engine brings; without it, only the list of the format
    /// exists.
    #[cfg(feature = "engine")]
    const ENGINE_LISTS: &[&[&ErrorCode]] = &[
        crate::compose::codes::ALL,
        crate::diff::codes::ALL,
        crate::document::codes::ALL,
        crate::edit::codes::ALL,
        crate::identity::codes::ALL,
        crate::index::codes::ALL,
        crate::migrate::codes::ALL,
        crate::project::codes::ALL,
        crate::save::codes::ALL,
    ];
    #[cfg(not(feature = "engine"))]
    const ENGINE_LISTS: &[&[&ErrorCode]] = &[];

    /// Every code list of the crate, side by side: a new list of codes joins it.
    #[test]
    fn scene_codes_are_distinct_and_in_their_domain() {
        let every: Vec<&ErrorCode> = [&[super::ALL, crate::merge::codes::ALL][..], ENGINE_LISTS]
            .concat()
            .concat();
        t3dd_base::test_support::codes_are_distinct_in(&every, "scene");
    }
}
