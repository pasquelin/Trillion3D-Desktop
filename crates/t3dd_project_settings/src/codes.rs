//! The codes a creation of a project is refused with, in the domain `project`: written once for the
//! tool and for the editor, which both make projects, and which each registers them.

t3dd_base::error_codes! {
    list LIST;
    /// The name cannot be the one of a project: empty, of a character or a word a system refuses,
    /// or too long; the message says which.
    pub NAME_INVALID = "project.name_invalid";
    /// Something is already there, a folder that holds something, a file or a link: it is never
    /// written over.
    pub ALREADY_EXISTS = "project.already_exists";
    /// The folder that is to hold the project is not there, or is no folder.
    pub NO_FOLDER = "project.no_folder";
    /// The path of the project is longer than the system opens.
    pub PATH_TOO_LONG = "project.path_too_long";
    /// The disk has no room left for the project.
    pub DISK_FULL = "project.disk_full";
    /// The system lets no one write in the folder that is to hold the project.
    pub NOT_WRITABLE = "project.not_writable";
    /// A file of the project could not be read or written.
    pub IO_FAILED = "project.io_failed";
}
