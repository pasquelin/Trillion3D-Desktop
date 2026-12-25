//! The steps of an image in plain words. The graphics card times the passes of the engine, whose
//! names speak to who writes it (`render_cull_instances`): the passes that do one thing for a
//! person are one step here, under a name each language has. Their own names stay in the bubble of
//! the step, in the search and in the answers of the commands. A pass this table does not know is
//! a step of its own, its name made readable.

use crate::labels::{Label, Language};

/// Fixed (format): the passes known, by the name the engine gives them, and the step each is part
/// of. The first pass of a step stands for it ([`key_of`]).
const KNOWN: [(&str, Label); 21] = [
    ("render_scene_upload", Label::DebugStepScene),
    ("render_scene_apply", Label::DebugStepScene),
    ("render_view_setup", Label::DebugStepVisible),
    ("render_cull_instances", Label::DebugStepVisible),
    ("render_spread_meshlets", Label::DebugStepVisible),
    ("render_write_dispatch", Label::DebugStepVisible),
    ("render_cull_meshlets", Label::DebugStepVisible),
    ("render_write_groups", Label::DebugStepVisible),
    ("render_sort_groups", Label::DebugStepVisible),
    ("render_write_draws", Label::DebugStepVisible),
    ("render_read_counts", Label::DebugStepVisible),
    ("render_raster_instances", Label::DebugStepShapes),
    ("render_shade_plain", Label::DebugStepLight),
    ("render_helpers_send", Label::DebugStepHelpers),
    ("render_helpers_draw", Label::DebugStepHelpers),
    ("present_final", Label::DebugStepColours),
    ("present_painted", Label::DebugStepInterface),
    ("present_view", Label::DebugStepInterface),
    ("present_view_drawn", Label::DebugStepInterface),
    ("present_covers", Label::DebugStepInterface),
    ("present_copy", Label::DebugStepScreen),
];

/// Fixed (format): what the names of the passes of the engine begin with, said of no step.
const MODULES: [&str; 2] = ["render_", "present_"];

/// The name of `pass` without the rank a second view or a second world adds to it (`_1`).
fn without_rank(pass: &str) -> &str {
    match pass.rsplit_once('_') {
        Some((name, rank)) if !rank.is_empty() && rank.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => pass,
    }
}

/// The step the pass `pass` is part of, by the pass that stands for it.
pub(crate) fn key_of(pass: &str) -> &str {
    let pass = without_rank(pass);
    let Some(step) = label_of(pass) else {
        return pass;
    };
    KNOWN
        .iter()
        .find(|(_, other)| *other == step)
        .map_or(pass, |(first, _)| *first)
}

/// The plain name of the step `key` stands for, if it is known.
fn label_of(key: &str) -> Option<Label> {
    KNOWN
        .iter()
        .find(|(pass, _)| *pass == key)
        .map(|(_, step)| *step)
}

/// Writes the name of the step of `key` into `out`; of a pass not known, its own, its words parted.
pub(crate) fn write_name(out: &mut String, key: &str, language: Language) {
    if let Some(step) = label_of(key) {
        out.push_str(step.text(language));
        return;
    }
    let short = MODULES
        .iter()
        .find_map(|module| key.strip_prefix(module))
        .unwrap_or(key);
    let mut letters = short
        .chars()
        .map(|letter| if letter == '_' { ' ' } else { letter });
    out.extend(letters.next().into_iter().flat_map(char::to_uppercase));
    out.extend(letters);
}

#[cfg(test)]
mod tests {
    use super::{KNOWN, key_of, write_name};
    use crate::labels::Language;

    fn name(pass: &str) -> String {
        let mut out = String::new();
        write_name(&mut out, key_of(pass), Language::French);
        out
    }

    /// The passes of one step share its key and its name, whatever their rank. Fault to see failing:
    /// the second view taken for another step; a pass of the elimination left out of the table.
    #[test]
    fn the_passes_of_a_step_are_one() {
        assert_eq!(key_of("render_cull_meshlets_1"), "render_view_setup");
        assert_eq!(name("render_cull_meshlets_1"), name("render_view_setup"));
        for pass in ["spread_meshlets", "write_groups", "sort_groups"] {
            assert_eq!(key_of(&format!("render_{pass}")), "render_view_setup");
        }
        for (pass, _) in KNOWN {
            assert!(!name(pass).contains('_'), "{pass}");
            assert_eq!(key_of(key_of(pass)), key_of(pass), "{pass}");
        }
    }

    /// A pass the table does not know reads as words, never as a name of code.
    #[test]
    fn a_pass_not_known_is_readable() {
        assert_eq!(name("render_volume_fog"), "Volume fog");
        assert_eq!(name("sky"), "Sky");
        assert_eq!(name(""), "");
    }
}
