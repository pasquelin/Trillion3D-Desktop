//! What an output says of its final pass, and what the final pass reads of its output
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PF.4, PF.6, PF.12, PF.13).
//!
//! The pass itself is a module of its own, `screen_pass`, which this crate does not know: it reads
//! here the tone curve and the dither, one atomic word each per image, and names the output by
//! [`DRAWN_OUTPUT`]. The form of a window that carries that name is filled by a pass: the copy of the
//! image shown is then not due.

use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use t3dd_base::NameKey;
use t3dd_gpu::TextureFormat;

use crate::settings::{PresentFinalSettings, StretchFilter, ToneCurve};
use crate::stage::OutputShared;
use crate::thread::SDR_PREFERENCE;

/// Fixed (format): the name a pass that draws the output of a window imports it under. The form of
/// a window that carries it copies nothing: one writer per image.
pub const DRAWN_OUTPUT: NameKey = match NameKey::new("present_output_drawn") {
    Ok(key) => key,
    Err(_) => panic!("`present_output_drawn` is a name key"),
};

/// Read from `SDR_PREFERENCE`: the formats an output of the standard range may take, in the order
/// it prefers them. A final pass prepares a pipeline for each while the game loads.
pub const SDR_FORMATS: [TextureFormat; SDR_PREFERENCE.len()] =
    [SDR_PREFERENCE[0].format, SDR_PREFERENCE[1].format];

/// The profile of a final pass: the transfer it writes and the range of the screen it is made for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FinalProfile {
    /// The standard range, in sRGB.
    Sdr,
    /// A range extended past 1, linear, on sRGB primaries.
    ExtendedLinear,
    /// Rec. 2100 with the perceptual quantiser.
    Hdr10Pq,
    /// Rec. 2100 with hybrid log-gamma.
    Hlg,
}

// `FinalProfile::ALL`, every profile, and `FinalProfile::rank`, its place there, which `wide_word`
// gives as the value of the axis `profile` of the recipes of the pass.
t3dd_base::define_choice_table!(FinalProfile {
    Sdr,
    ExtendedLinear,
    Hdr10Pq,
    Hlg
} wide);

impl FinalProfile {
    /// The profile of every output, until the profiles of a high range open.
    pub(crate) const OF_OUTPUTS: Self = Self::Sdr;

    /// Its name, as the commands say it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sdr => "sdr",
            Self::ExtendedLinear => "extended_linear",
            Self::Hdr10Pq => "hdr10_pq",
            Self::Hlg => "hlg",
        }
    }

    /// Why no output takes it yet; `None` for the one the outputs take.
    pub const fn blocked(self) -> Option<&'static str> {
        match self {
            Self::Sdr => None,
            Self::ExtendedLinear | Self::Hdr10Pq | Self::Hlg => {
                Some("the outputs of a high range come with presentation-L4")
            }
        }
    }
}

/// The light of the images of an output: what draws over them writes in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct OutputLight {
    /// The primaries and the curve of its signal.
    pub profile: FinalProfile,
    /// The light of the white of a page, in the unit of the profile: 1 for the standard range, a
    /// multiple of it for an extended one, cd/m² for the perceptual quantiser, the light of the
    /// scene for hybrid log-gamma.
    pub paper_white: f32,
}

impl OutputLight {
    /// That of every output, until the profiles of a high range open.
    pub(crate) const OF_OUTPUTS: Self = Self {
        profile: FinalProfile::OF_OUTPUTS,
        paper_white: 1.0,
    };
}

/// What the last image of an output holds, as `present.output.list` says it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OutputContent {
    /// Nothing yet.
    None,
    /// The image shown, copied.
    Copied,
    /// The image a final pass drew.
    Drawn,
}

t3dd_base::define_choice_table!(pub(crate) OutputContent {
    None,
    Copied,
    Drawn
} read byte);

impl OutputContent {
    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Copied => "copied",
            Self::Drawn => "drawn",
        }
    }
}

/// The words an output keeps for its final pass: each read or written alone, once per image.
#[derive(Debug)]
pub(crate) struct FinalPassWords {
    /// `present.final.tone_curve`, as the module last applied it (`ToneCurve` by its number).
    curve: AtomicU8,
    /// `present.final.dither`, as the module last applied it.
    dither: AtomicBool,
    /// `present.final.stretch_filter`, as the module last applied it (`StretchFilter` by its number).
    filter: AtomicU8,
    /// Whether the form of the current image carries [`DRAWN_OUTPUT`]: written by the head of the
    /// graph at each image, read by the copy of the image shown and by the notice.
    drawn: AtomicBool,
    /// What the last image holds (`OutputContent` by its number).
    content: AtomicU8,
}

impl FinalPassWords {
    /// The words under the declared defaults, nothing drawn.
    pub(crate) fn new() -> Self {
        let defaults = PresentFinalSettings::default();
        Self {
            curve: AtomicU8::new(defaults.tone_curve.byte()),
            dither: AtomicBool::new(defaults.dither),
            filter: AtomicU8::new(defaults.stretch_filter.byte()),
            drawn: AtomicBool::new(false),
            content: AtomicU8::new(OutputContent::None.byte()),
        }
    }
}

impl OutputShared {
    /// `present.final.tone_curve`, as last applied: read at each image, one load.
    pub fn tone_curve(&self) -> ToneCurve {
        ToneCurve::from_byte(self.final_pass.curve.load(Ordering::Relaxed)).unwrap_or_default()
    }

    /// `present.final.dither`, as last applied: read at each image, one load.
    pub fn dithers(&self) -> bool {
        self.final_pass.dither.load(Ordering::Relaxed)
    }

    /// `present.final.stretch_filter`, as last applied: read at each image, one load.
    pub fn stretch_filter(&self) -> StretchFilter {
        StretchFilter::from_byte(self.final_pass.filter.load(Ordering::Relaxed)).unwrap_or_default()
    }

    /// Applies the settings of the final pass. Changed under an output a pass draws, they ask an
    /// image: a view that does not move shows them at once.
    pub(crate) fn apply_final(&self, settings: &PresentFinalSettings) {
        let words = &self.final_pass;
        let curve = settings.tone_curve.byte();
        let curve_changed = words.curve.swap(curve, Ordering::Relaxed) != curve;
        let dither_changed =
            words.dither.swap(settings.dither, Ordering::Relaxed) != settings.dither;
        let filter = settings.stretch_filter.byte();
        let filter_changed = words.filter.swap(filter, Ordering::Relaxed) != filter;
        if (curve_changed || dither_changed || filter_changed) && self.drawn_by_a_pass() {
            self.ask_image();
        }
    }

    /// Whether the form of the current image is filled by a pass: the copy of the image shown is
    /// then not due.
    pub(crate) fn drawn_by_a_pass(&self) -> bool {
        self.final_pass.drawn.load(Ordering::Relaxed)
    }

    /// Notes, at the head of an image, whether its form is filled by a pass. Written only when it
    /// changes: the form does, not the image.
    pub(crate) fn note_drawn(&self, drawn: bool) {
        if self.drawn_by_a_pass() != drawn {
            self.final_pass.drawn.store(drawn, Ordering::Relaxed);
        }
    }

    /// Notes, at the end of an image, what it holds: nothing when it holds no content (`shown`).
    pub(crate) fn note_content(&self, shown: bool) {
        let content = match (shown, self.drawn_by_a_pass()) {
            (false, _) => OutputContent::None,
            (true, false) => OutputContent::Copied,
            (true, true) => OutputContent::Drawn,
        }
        .byte();
        if self.final_pass.content.load(Ordering::Relaxed) != content {
            self.final_pass.content.store(content, Ordering::Relaxed);
        }
    }

    /// What its last image holds.
    pub fn content(&self) -> OutputContent {
        OutputContent::from_byte(self.final_pass.content.load(Ordering::Relaxed))
            .unwrap_or(OutputContent::None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output() -> OutputShared {
        OutputShared::new(t3dd_platform::WindowId::from_raw(
            t3dd_base::test_support::handle_at(0),
        ))
    }

    /// Fault seen failing: the curve written, the image not asked.
    #[test]
    fn a_curve_changed_asks_an_image_of_a_drawn_output_only() {
        let shared = output();
        let none = PresentFinalSettings {
            tone_curve: ToneCurve::None,
            ..PresentFinalSettings::default()
        };
        shared.apply_final(&none);
        assert_eq!(shared.tone_curve(), ToneCurve::None);
        assert!(
            !shared.take_image_asked_for_tests(),
            "a copied output does not read the curve"
        );
        shared.note_drawn(true);
        shared.apply_final(&none);
        assert!(
            !shared.take_image_asked_for_tests(),
            "nothing changed, nothing asked"
        );
        shared.apply_final(&PresentFinalSettings::default());
        assert!(shared.take_image_asked_for_tests());
        assert_eq!(shared.tone_curve(), ToneCurve::Neutral);
        let sharp = PresentFinalSettings {
            stretch_filter: StretchFilter::Sharp,
            ..PresentFinalSettings::default()
        };
        shared.apply_final(&sharp);
        assert!(shared.take_image_asked_for_tests(), "the filter too");
        assert_eq!(shared.stretch_filter(), StretchFilter::Sharp);
    }

    /// Fault seen failing: the content kept from the image before when this one holds none.
    #[test]
    fn the_content_follows_the_image() {
        let shared = output();
        assert_eq!(shared.content(), OutputContent::None);
        shared.note_content(true);
        assert_eq!(shared.content(), OutputContent::Copied);
        shared.note_drawn(true);
        shared.note_content(true);
        assert_eq!(shared.content(), OutputContent::Drawn);
        shared.note_content(false);
        assert_eq!(shared.content(), OutputContent::None);
    }
}
