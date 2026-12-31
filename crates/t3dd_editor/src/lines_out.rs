//! What the editor says on its stream of errors and on its standard output, each written by a thread
//! of its own (`t3dd_base::hold_errors`, `t3dd_base::hold_output`; docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, §5): a line said while an image is
//! drawn, or while the editor closes, never waits for whoever reads the stream.

use std::time::Instant;

use t3dd_base::{HeldStream, StreamWriter};

/// Fixed (structure): the names of the threads that write the lines.
const WRITER_THREADS: [&str; 2] = ["errors-out", "lines-out"];

/// The streams held by the editor, until its close; or written as the lines are said.
#[derive(Default)]
pub(crate) struct LinesOut {
    held: Vec<HeldStream>,
}

impl LinesOut {
    /// Holds the streams, their threads started. Without a thread, each line is written as it is
    /// said.
    pub(crate) fn start() -> Self {
        let [errors, output] = WRITER_THREADS;
        let held = [
            (errors, t3dd_base::hold_errors()),
            (output, t3dd_base::hold_output()),
        ];
        Self {
            held: held
                .into_iter()
                .filter_map(|(name, held)| written_by(name, held?))
                .collect(),
        }
    }

    /// Has every line said so far written, waiting until `until` at the latest. Once.
    pub(crate) fn close(&mut self, until: Instant) {
        for held in self.held.drain(..) {
            held.close(until.saturating_duration_since(Instant::now()));
        }
    }
}

/// The stream held, its lines written by a thread `name`; none without that thread.
fn written_by(name: &str, (held, writer): (HeldStream, StreamWriter)) -> Option<HeldStream> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || writer.run())
        .ok()
        .map(|_ends_with_the_close| held)
}
