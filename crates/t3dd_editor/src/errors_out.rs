//! What the editor says on its stream of errors, written by a thread of its own
//! (`t3dd_base::hold_errors`; docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, §5): a line said while an image is
//! drawn never waits for whoever reads the stream.

use std::time::Instant;

use t3dd_base::HeldErrors;

/// Fixed (structure): the name of the thread that writes the lines.
const WRITER_THREAD: &str = "errors-out";

/// The stream of errors held by the editor, until its close; or written as the lines are said.
#[derive(Default)]
pub(crate) struct ErrorsOut {
    held: Option<HeldErrors>,
}

impl ErrorsOut {
    /// Holds the stream, its thread started. Without a thread, each line is written as it is said.
    pub(crate) fn start() -> Self {
        let held = t3dd_base::hold_errors().and_then(|(held, writer)| {
            std::thread::Builder::new()
                .name(WRITER_THREAD.to_owned())
                .spawn(move || writer.run())
                .ok()
                .map(|_ends_with_the_close| held)
        });
        Self { held }
    }

    /// Has every line said so far written, waiting until `until` at the latest. Once.
    pub(crate) fn close(&mut self, until: Instant) {
        if let Some(held) = self.held.take() {
            held.close(until.saturating_duration_since(Instant::now()));
        }
    }
}
