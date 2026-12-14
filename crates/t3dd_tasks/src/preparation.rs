//! The window of preparation (`docs/design/ordonnanceur.md` amendment 72): what kind of window
//! is open, as the one who opens it says. The window itself comes with the lot that writes it;
//! its kind is shared from now on with the window of loading of the modules
//! (`docs/design/core.md` amendment 90 point 2 (a)), which names it when it opens.

use t3dd_reflect::Reflect;

/// The kind of a window of preparation, as the one who opens it says it: one enumeration for
/// the window of loading of the modules and for the window of preparation of the scheduler.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "task.window_kind")]
pub enum WindowKind {
    /// No track of simulation plays: the screen of loading.
    #[default]
    LoadingScreen,
    /// A window opened while the game plays: a progressive loading.
    InPlay,
}

t3dd_base::define_choice_table!(WindowKind { LoadingScreen, InPlay } read byte);

impl WindowKind {
    /// Its word in an event and in an atomic word: its rank in `ALL`, the one numbering.
    pub const fn word(self) -> u64 {
        self.byte() as u64
    }

    /// Its name, as the arguments of the commands write it: the name its reflection gives,
    /// read of the one description of the type.
    pub fn name(self) -> &'static str {
        use t3dd_reflect::Reflect as _;
        self.type_desc()
            .variants
            .get(self.rank())
            .map_or("", |variant| variant.name)
    }
}

#[cfg(test)]
mod tests {
    use super::WindowKind;

    /// Each kind has its own word and its own name, read back from its byte, the names as the
    /// arguments of the commands write them.
    #[test]
    fn each_kind_has_one_word_and_one_name() {
        for kind in WindowKind::ALL {
            assert_eq!(WindowKind::from_byte(kind.byte()), Some(kind));
        }
        assert_eq!(WindowKind::LoadingScreen.word(), 0);
        assert_eq!(WindowKind::InPlay.word(), 1);
        assert_eq!(WindowKind::LoadingScreen.name(), "loading_screen");
        assert_eq!(WindowKind::InPlay.name(), "in_play");
    }
}
