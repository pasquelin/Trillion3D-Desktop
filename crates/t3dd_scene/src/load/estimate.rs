//! The peak a loading reaches, estimated before any decoding (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md §6, « Sur
//! une petite machine »): from the size of its text, by the factor the bench measured for the
//! reading (`scene.load.read_peak_ratio`), plus two copies of the values (the batches, then the
//! world, while it is applied). A loading starts only if that peak holds in
//! `scene.load.memory_margin_fraction` of what remains of the memory allowed to the process;
//! otherwise it is refused before any allocation (`scene.memory_insufficient`).

use crate::project::ProjectionError;
use crate::settings::SceneLoadSettings;

/// What a loading read from files is admitted against, given by whoever asks it: the memory
/// allowed to the process that remains then, and the settings of the loading
/// (`scene.load.read_peak_ratio`, `scene.load.memory_margin_fraction`).
#[derive(Clone, Debug)]
pub struct LoadAdmission {
    /// The bytes of the memory allowed to the process that remain.
    pub memory_left: u64,
    /// The settings of the loading.
    pub settings: SceneLoadSettings,
}

/// Fixed (structure): the copies of the values while a projection is applied — the batches,
/// then the world — each no larger than the text it is decoded from.
const VALUE_COPIES: u64 = 2;

/// The peak, in bytes, of the loading of a text of `text_bytes` bytes, its reading weighing
/// `scene.load.read_peak_ratio` of `settings` times the text.
pub fn estimate_peak(text_bytes: u64, settings: &SceneLoadSettings) -> u64 {
    t3dd_base::noise::whole_rounded_up(
        t3dd_base::noise::real(text_bytes) * settings.read_peak_ratio,
    )
    .saturating_add(text_bytes.saturating_mul(VALUE_COPIES))
}

/// Admits the loading of a text of `text_bytes` bytes while `allowed_left` bytes of the memory
/// allowed to the process remain, the share `scene.load.memory_margin_fraction` of `settings`
/// of which it may take: its estimated peak.
///
/// # Errors
///
/// `MemoryInsufficient`: the peak does not hold.
pub fn admit_loading(
    text_bytes: u64,
    allowed_left: u64,
    settings: &SceneLoadSettings,
) -> Result<u64, ProjectionError> {
    let estimate = estimate_peak(text_bytes, settings);
    let room = t3dd_base::noise::whole_of(
        t3dd_base::noise::real(allowed_left) * settings.memory_margin_fraction,
    );
    if estimate > room {
        return Err(ProjectionError::MemoryInsufficient { estimate, room });
    }
    Ok(estimate)
}

#[cfg(test)]
mod tests {
    use t3dd_base::HasErrorCode;

    use super::*;

    #[test]
    fn a_loading_starts_only_if_its_peak_holds_in_its_margin() {
        // 1 MiB of text: 1.04 MiB to read it, 2 MiB of values.
        let text = 1_048_576;
        let settings = SceneLoadSettings::default();
        assert_eq!(estimate_peak(text, &settings), 1_090_520 + 2 * text);
        assert!(admit_loading(text, 8 * text, &settings).is_ok());
        let refused = admit_loading(text, 4 * text, &settings);
        assert!(
            matches!(refused, Err(ProjectionError::MemoryInsufficient { room, .. }) if room == 2 * text)
        );
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(crate::project::codes::MEMORY_INSUFFICIENT)
        );
    }
}
