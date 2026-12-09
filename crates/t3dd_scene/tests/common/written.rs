//! The canonical text of a document, as the tests of documents write one. Each test file that
//! writes documents takes this file as a module of its own, by its path.

use t3dd_scene::document::Document;

/// The canonical text of `document`; everything it holds is written, nothing unknown left out.
pub fn written(document: &Document) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = String::new();
    let report = t3dd_scene::document::DocumentWriter::new().write_text(document, &mut out)?;
    assert_eq!(report.unknown_not_written, 0);
    Ok(out)
}
