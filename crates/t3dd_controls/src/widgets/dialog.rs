//! What an alert says: the alerts and the questions of the editor are the system's own boxes,
//! which take these words.

/// The words of an alert, from the table of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogWords<'a> {
    /// Its title.
    pub title: &'a str,
    /// Its message.
    pub message: &'a str,
    /// The word of its default button.
    pub confirm: &'a str,
    /// The word of its button that cancels.
    pub cancel: &'a str,
}
