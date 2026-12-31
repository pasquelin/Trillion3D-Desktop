//! The codes of the refusals of a package, in the domain `shader`: written once, here, for the
//! module `shader`, which declares them to the registry of codes with its own, and for the tool
//! that writes packages, which reads them back.

t3dd_base::error_codes! {
    /// The file of a package could not be read. What to do: check the path (`shader.package.dir`)
    /// and the rights of the file, then load it again (`shader.package.load`).
    pub PACKAGE_UNREADABLE = "shader.package_unreadable";
    /// The bytes of a package do not hold the archived form of a package, or one of its ranks
    /// points past its list. Nothing of it was declared. What to do: prepare the package again
    /// (`shader_build.run`).
    pub PACKAGE_MALFORMED = "shader.package_malformed";
    /// A package written in another version of the format. What to do: prepare it again with
    /// the tool of this engine (`shader_build.run`).
    pub PACKAGE_VERSION = "shader.package_version";
}
