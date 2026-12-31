//! What the engine refused the editor, and when it is asked again: one rule for the view in space, the
//! debugging and the main window (`editor.engine_host.ask_again_ms`). A refusal is never final: what
//! refused may pass (a place among the sources taken by another client).

use std::time::{Duration, Instant};

/// An asking refused, or none.
#[derive(Debug, Default)]
pub(crate) struct AskAgain {
    /// When it is asked again, and why it was refused.
    refused: Option<(Instant, String)>,
}

impl AskAgain {
    /// Refused for `why`: asked again `after` that long. Whether the reason is another than before,
    /// to be said once.
    pub(crate) fn refused(&mut self, why: String, after: Duration) -> bool {
        let new = self.why() != Some(why.as_str());
        self.refused = Some((Instant::now() + after, why));
        new
    }

    /// Granted, or no longer to ask.
    pub(crate) fn granted(&mut self) {
        self.refused = None;
    }

    /// Whether it may be asked at `now`.
    pub(crate) fn is_due(&self, now: Instant) -> bool {
        self.at().is_none_or(|at| at <= now)
    }

    /// When it is asked again; none while nothing was refused.
    pub(crate) fn at(&self) -> Option<Instant> {
        self.refused.as_ref().map(|(at, _)| *at)
    }

    /// Why it was refused last.
    pub(crate) fn why(&self) -> Option<&str> {
        self.refused.as_ref().map(|(_, why)| why.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What was refused is asked again once its time passed, its reason said once. Fault to see
    /// failing: a refusal that waits for something else to change.
    #[test]
    fn a_refusal_is_asked_again_and_said_once() {
        let mut asking = AskAgain::default();
        let now = Instant::now();
        assert!(asking.is_due(now));
        let after = Duration::from_secs(1);
        assert!(asking.refused("no place".to_owned(), after), "said");
        assert!(!asking.refused("no place".to_owned(), after), "said once");
        assert!(!asking.is_due(now));
        assert!(asking.at().is_some_and(|at| asking.is_due(at)));
        assert!(asking.refused("no room".to_owned(), after), "another");
        assert_eq!(asking.why(), Some("no room"));
        asking.granted();
        assert!(asking.is_due(now) && asking.why().is_none());
    }
}
