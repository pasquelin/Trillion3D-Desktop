//! The peak a loading reaches, estimated before any decoding (docs/design/scene.md §6, « Sur
//! une petite machine »): from the size of its text, by the factor the bench measured for the
//! reading, plus two copies of the values (the batches, then the world, while it is applied). A
//! loading starts only if that peak holds in `scene.load.memory_margin_fraction` of what remains
//! of the memory allowed to the process; otherwise it is refused before any allocation
//! (`scene.memory_insufficient`).

use crate::project::ProjectionError;
use crate::settings::SceneLoadSettings;

/// Fixed (measure: bench/resultats/P1/prep-scene-formats.json, Q-SC3): the peak of a reading
/// block by block, text included, in hundredths of the size of the text: 1.04 times.
const READ_PEAK_HUNDREDTHS: u64 = 104;

/// Fixed (structure): the hundredths a size is counted in above.
const HUNDREDTHS: u64 = 100;

/// Fixed (structure): the copies of the values while a projection is applied — the batches,
/// then the world — each no larger than the text it is decoded from.
const VALUE_COPIES: u64 = 2;

/// The peak, in bytes, of the loading of a text of `text_bytes` bytes.
pub fn estimate_peak(text_bytes: u64) -> u64 {
    (text_bytes.saturating_mul(READ_PEAK_HUNDREDTHS) / HUNDREDTHS)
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
    let estimate = estimate_peak(text_bytes);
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
        assert_eq!(estimate_peak(text), 1_090_519 + 2 * text);
        let settings = SceneLoadSettings::default();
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
