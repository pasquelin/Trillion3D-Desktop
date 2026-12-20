//! How the frame workers are placed (`task.pin_workers`): a closed choice of the topology,
//! held here, in the foundation, so that the reflection and the settings, which name it, do
//! not wait for the detection of the processor to build (`001-socle-du-moteur-et-reglages/amendements/076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate.md`).
//! The topology gives it its rule (`placement_rule`) and applies it.

crate::define_choice_table! {
    /// How the frame workers are placed (`task.pin_workers`). Its `Default` is `off`, what the
    /// rule of the topology gives where it knows nothing: the value a set of settings holds
    /// before the rule is read.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
    pub enum Placement {
        /// Not placed: the class alone steers them.
        #[default]
        Off,
        /// Each frame worker's mask is the units of the fast levels.
        Level,
        /// The same preference, soft: the system may move the thread under contention; the only
        /// placement that crosses the groups of 64 processors of Windows.
        LevelSoft,
        /// One core per worker, along the domains: on a measure only, never a default.
        Core,
    }
    read byte docs
}

impl Placement {
    /// The name of the choice.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Level => "level",
            Self::LevelSoft => "level_soft",
            Self::Core => "core",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Placement;

    #[test]
    fn each_placement_is_named_and_starts_off() {
        assert_eq!(Placement::default(), Placement::Off);
        assert_eq!(Placement::LevelSoft.name(), "level_soft");
    }
}
