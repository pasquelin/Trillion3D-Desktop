//! The settings of the pairs of tracks, in a build of the option `paired-tracks`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` §10).

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `frame.pairing.*`: what helps to develop a game whose two worlds stay equal. Read by
/// node 1 of both tracks of a pair when a version is applied.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.pairing_settings", version = 1, default)]
#[settings(domain = "frame.pairing", group = none)]
pub struct FramePairingSettings {
    /// Whether the two worlds of a pair are compared at each step both have begun, so that
    /// `frame.pairing.status` names what parts them as soon as it does. A walk of both worlds per
    /// step; off, nothing is taken nor kept.
    #[setting(default = false, machine = none,
              origin = "reasoning: the compare of two worlds at each step serves development; off, it costs nothing",
              sources = "session", writer = author,
              takes_effect = next_boundary)]
    pub compare: bool,
}
