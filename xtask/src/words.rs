//! The words the tool writes in more than one place, each written once here: the actions a
//! failure of the file system names, the streams a failure names, the words of Cargo the tool
//! reads or passes, and the marks of the tables of the repository it reads.

/// The actions of a failure of the file system ([`crate::error::Error::Io`]), said as
/// ``cannot <action> `<path>` ``: the ones more than one site names.
pub mod action {
    /// Reading a file, or reading from a stream.
    pub const READ: &str = "read";
    /// Writing a file, or writing to a stream.
    pub const WRITE: &str = "write";
    /// Listing a folder.
    pub const READ_DIRECTORY: &str = "read directory";
    /// Making a folder, and the folders above it when asked.
    pub const CREATE_DIRECTORY: &str = "create directory";
    /// Making a file, or a folder.
    pub const CREATE: &str = "create";
    /// Opening a file.
    pub const OPEN: &str = "open";
    /// Reading the metadata of a path.
    pub const INSPECT: &str = "inspect";
    /// Reading what a path is (file, folder, link).
    pub const READ_KIND: &str = "read the kind of";
    /// Reading where a symbolic link points.
    pub const READ_LINK: &str = "read link";
    /// Making a link.
    pub const LINK: &str = "link";
    /// Copying a file.
    pub const COPY: &str = "copy";
    /// Renaming a path.
    pub const RENAME: &str = "rename";
    /// Deleting a file or a folder, in the measures of the build time.
    pub const DELETE: &str = "delete";
    /// Removing a file or a folder, elsewhere: the same act as [`DELETE`], said in another word
    /// the messages already print.
    pub const REMOVE: &str = "remove";
    /// Making a path absolute, its links followed.
    pub const RESOLVE: &str = "resolve";
    /// Taking the lock of a file.
    pub const LOCK: &str = "lock";
    /// Giving the lock of a file back: only tests that run on Unix give one back by hand.
    #[cfg(all(test, unix))]
    pub const UNLOCK: &str = "unlock";
    /// Waiting for a program to end.
    pub const WAIT_FOR: &str = "wait for";
    /// Opening the pipe that carries a stream of a program.
    pub const OPEN_PIPE: &str = "open a pipe for";
}

/// The stream on which a command of the tool says what it does, as a failure to write on it
/// names it.
pub const PROGRESS_STREAM: &str = "the progress stream";

/// The messages Cargo writes as JSON lines, as a failure to read them names them.
pub const CARGO_MESSAGES: &str = "the messages of Cargo";

/// Fixed (format): the lock file of a workspace of Cargo, beside its root manifest: it lists
/// every package a build uses.
pub const LOCK_FILE: &str = "Cargo.lock";

/// Fixed (format): the option of Cargo that turns features of the packages on.
pub const FEATURES_OPTION: &str = "--features";

/// Fixed (format): what starts a comment line of a table of the repository under `tools/`
/// (`tools/crates.tsv`, `tools/hors-livre.tsv`).
pub const TABLE_COMMENT: char = '#';

/// Fixed (format): what separates the columns of a line of a table of the repository under
/// `tools/`.
pub const TABLE_COLUMN_SEPARATOR: char = '\t';
