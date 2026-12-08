//! A document read within the bounds of the declared defaults, as the tests of documents read
//! one. Each test file that reads documents takes this file as a module of its own, by its
//! path: a file of the tests holds only what it uses.

use t3dd_ecs::FrozenTypes;
use t3dd_scene::document::{Document, DocumentLimits, DocumentRead};
use t3dd_scene::format::syntax::DocumentFormat;
use t3dd_scene::format::{ReadReport, RecordReader, SceneError};
use t3dd_scene::migrate::MigrationRegistry;

/// What a document of `types` is read with: the steps of `migrations`, the bounds of the
/// declared defaults.
pub fn read_context<'c>(
    types: &'c FrozenTypes,
    migrations: &'c MigrationRegistry,
) -> DocumentRead<'c> {
    DocumentRead {
        types,
        migrations,
        limits: DocumentLimits::default(),
    }
}

/// Reads `text` into `document` (emptied first) with `types` and the steps of `migrations`;
/// what the reading met goes to `report`.
pub fn read_document(
    document: &mut Document,
    text: &str,
    types: &FrozenTypes,
    migrations: &MigrationRegistry,
    report: &mut ReadReport,
) -> Result<DocumentFormat, SceneError> {
    let context = read_context(types, migrations);
    document.read(text, &context, &mut RecordReader::new(), report)
}

/// Opens `text` as a document of its own, with `types` and the steps of `migrations`: the
/// document and what its reading met.
pub fn open_document(
    text: &str,
    types: &FrozenTypes,
    migrations: &MigrationRegistry,
) -> Result<(Document, ReadReport), SceneError> {
    let mut document = Document::new();
    let mut report = ReadReport::new();
    read_document(&mut document, text, types, migrations, &mut report)?;
    Ok((document, report))
}

/// The canonical text of `document`; everything it holds is written, nothing unknown left out.
pub fn written(document: &Document) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = String::new();
    let report = t3dd_scene::document::DocumentWriter::new().write_text(document, &mut out)?;
    assert_eq!(report.unknown_not_written, 0);
    Ok(out)
}
