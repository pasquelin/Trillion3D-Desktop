//! The settings of the input, each declared once with its default, its bounds, its sources
//! and when it takes effect (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md` §9; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3). Each part
//! of the module declares, in its own file, the settings its code reads.

mod base;

pub(crate) use base::INJECT_MAX_EVENTS_MOST;
pub use base::{
    Background, InputBaseSettings, InputDevicesSettings, InputFocusLossSettings,
    InputInjectSettings, InputTimestampSettings, InputTouchSettings, OsTimestamp,
    RING_RECORDS_LEAST, RING_RECORDS_MOST, ring_records,
};
