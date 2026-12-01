//! The bubble of help: the system's own, which the host gives the words of the control under the
//! pointer and its rectangle. It says the name of the control, its shortcut at the end of that
//! line, and under it the words that explain.

/// The side of a control a bubble of help sits at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// Above: a horizontal bar.
    Top,
    /// To the right: a line of a menu, a vertical bar.
    Right,
    /// Below.
    Bottom,
}

/// What a bubble of help says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tip<'a> {
    /// The name of the control.
    pub(crate) name: &'a str,
    /// Its shortcut, empty for none.
    pub(crate) shortcut: &'a str,
    /// What it does, or why it cannot be played; empty for nothing more.
    pub(crate) explains: &'a str,
}
