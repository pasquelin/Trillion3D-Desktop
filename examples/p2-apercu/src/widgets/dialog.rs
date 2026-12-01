//! What an alert says: the alerts and the questions of the editor are the system's own boxes,
//! which take these words.

/// The words of an alert, from the table of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DialogWords<'a> {
    /// Its title.
    pub(crate) title: &'a str,
    /// Its message.
    pub(crate) message: &'a str,
    /// The word of its default button.
    pub(crate) confirm: &'a str,
    /// The word of its button that cancels.
    pub(crate) cancel: &'a str,
}
