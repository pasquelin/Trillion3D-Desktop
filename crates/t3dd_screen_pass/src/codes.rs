//! The error codes of the domain `screen_pass`.

t3dd_base::error_codes! {
    list LIST;
    /// No loaded package holds the shaders of the final pass, or the package that does was refused.
    /// What to do: list the packages (`shader.package.list`), and prepare them again
    /// (`shader_build.run`).
    pub SHADER_ABSENT = "screen_pass.shader_absent";
    /// The pipeline of the final pass could not be made. What to do: read why in
    /// `screen_pass.status`, and prepare the shaders again (`shader_build.run`).
    pub PIPELINE_REFUSED = "screen_pass.pipeline_refused";
    /// The profile of a high range is written and closed: no output takes it yet. What to do: keep
    /// the standard range; `present.path.list` says each profile.
    pub PROFILE_BLOCKED = "screen_pass.profile_blocked";
    /// The pipeline of that output is not made yet, or the output has no surface yet. What to do:
    /// follow the module (`ScreenPass::follow`) and ask the plan again.
    pub NOT_READY = "screen_pass.not_ready";
    /// The final pass has no recipe that writes that format. What to do: read the formats of the
    /// display (`present.status`), and those of the pass (`screen_pass.status`).
    pub FORMAT_UNSERVED = "screen_pass.format_unserved";
    /// The source is not in linear light, or its space is one a project named, which has no known
    /// primaries: nothing was declared. What to do: give the image of the engine in one of the
    /// linear spaces the engine knows.
    pub COLOR_SPACE_UNSERVED = "screen_pass.color_space_unserved";
}

/// The number of `code` in the event of the module: its place in the list plus one, 0 for a code of
/// another list. A new code goes to the end of the list: no number published moves.
pub(crate) fn number_of(code: t3dd_base::ErrorCode) -> u64 {
    LIST.codes
        .iter()
        .position(|known| **known == code)
        .map_or(0, |rank| u64::from(t3dd_base::saturated_u32(rank)) + 1)
}
