//! The codes of the refusals of the domain `shader_build`.

t3dd_base::error_codes! {
    /// A manifest of shaders that does not read, or that declares something impossible.
    pub MANIFEST_INVALID = "shader_build.manifest_invalid";
    /// A source, or a file it includes, that is not there.
    pub SOURCE_MISSING = "shader_build.source_missing";
    /// A source or a recipe declares more programs or pipelines than its budget.
    pub BUDGET_EXCEEDED = "shader_build.budget_exceeded";
    /// A block of pushed data outside the shape every API lays out alike.
    pub PUSH_BLOCK_SHAPE = "shader_build.push_block_shape";
    /// A shared structure whose field has no form in Rust.
    pub STRUCTURE_SHAPE = "shader_build.structure_shape";
    /// A binding other than the resources, the samplers and the pushed data.
    pub BINDING_OUTSIDE_CONVENTION = "shader_build.binding_outside_convention";
    /// A capability no path of the engine names.
    pub UNKNOWN_CAPABILITY = "shader_build.unknown_capability";
    /// A compiler refused a source, or wrote an output that does not read.
    pub COMPILE_FAILED = "shader_build.compile_failed";
    /// A compiler stopped at its deadline, with its whole tree.
    pub JOB_TIMED_OUT = "shader_build.job_timed_out";
    /// A compiler that is not there, or not of the version the project names.
    pub TOOL_MISSING = "shader_build.tool_missing";
    /// An API whose chain is blocked.
    pub API_BLOCKED = "shader_build.api_blocked";
    /// A language whose chain is blocked.
    pub LANGUAGE_BLOCKED = "shader_build.language_blocked";
    /// A build for delivery with no seed of a key of delivery.
    pub RELEASE_KEY_MISSING = "shader_build.release_key_missing";
    /// The seed of a key is unreadable, damaged, or its rights let others in.
    pub KEY_UNREADABLE = "shader_build.key_unreadable";
    /// This program holds no key: the tool or the service of the shaders builds instead.
    pub SIGNING_ABSENT = "shader_build.signing_absent";
    /// A build is running already.
    pub ALREADY_RUNNING = "shader_build.already_running";
    /// The build was cancelled.
    pub CANCELLED = "shader_build.cancelled";
    /// A recipe, a source or the values of a variant the manifests do not declare.
    pub UNKNOWN_VARIANT = "shader_build.unknown_variant";
    /// A file that exists, and `replace` was not given.
    pub FILE_EXISTS = "shader_build.file_exists";
    /// A check found something out of date or refused.
    pub CHECK_FAILED = "shader_build.check_failed";
    /// The cache of the jobs could not be read or written.
    pub CACHE_FAILED = "shader_build.cache_failed";
    /// The host did not give the build its folders yet.
    pub NOT_SERVING = "shader_build.not_serving";
}
