//! What switches the passes of a view off: facts the processor holds, compared in the head of each
//! image (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.17). A view whose last image that left was drawn from the same facts submits none of its
//! passes: the texture of that image stays its image.
//!
//! No count of the card enters here: it arrives images later, and an object that comes back in the
//! field of the view would be missing one image.

use core::sync::atomic::{AtomicU64, Ordering};

/// Fixed (format): the version that no image drew.
const NEVER: u64 = 0;

/// The facts of a view that are not in the blocks its passes read (`ViewValues`): each is a word
/// that changes with what it stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ViewFactWords {
    /// What the scene shows: a step that moved, added or removed an instance, a mesh that arrived.
    pub(crate) scene: u64,
    /// What the aids of the view are.
    pub(crate) helpers: u64,
}

/// Whether a view has an image to draw. Written in the head of the image and by the last of its
/// passes, read by the plan of the image: relaxed, the nodes of the image order them.
#[derive(Debug)]
pub(crate) struct ViewSwitch {
    /// Raised when a fact changes: the version of what the view is to show.
    wanted: AtomicU64,
    /// The version the passes of the image under way drew, and the form of the graph that drew it.
    drawn: AtomicU64,
    drawn_form: AtomicU64,
    /// The same of the last image that left.
    shown: AtomicU64,
    shown_form: AtomicU64,
    scene: AtomicU64,
    helpers: AtomicU64,
}

impl Default for ViewSwitch {
    fn default() -> Self {
        let never = || AtomicU64::new(NEVER);
        Self {
            wanted: AtomicU64::new(NEVER + 1),
            drawn: never(),
            drawn_form: never(),
            shown: never(),
            shown_form: never(),
            scene: never(),
            helpers: never(),
        }
    }
}

impl ViewSwitch {
    /// The head of an image: the one before left with everything, or was lost. What a lost image
    /// drew is drawn again.
    pub(crate) fn settle(&self, arrived: bool) {
        let drawn = self.drawn.swap(NEVER, Ordering::Relaxed);
        if arrived && drawn != NEVER {
            self.shown.store(drawn, Ordering::Relaxed);
            let form = self.drawn_form.load(Ordering::Relaxed);
            self.shown_form.store(form, Ordering::Relaxed);
        }
    }

    /// Compares `facts` with those of the image before; `changed` says whether another fact of the
    /// view did.
    pub(crate) fn follow(&self, facts: ViewFactWords, changed: bool) {
        let scene = self.scene.swap(facts.scene, Ordering::Relaxed) != facts.scene;
        let helpers = self.helpers.swap(facts.helpers, Ordering::Relaxed) != facts.helpers;
        if changed || scene || helpers {
            self.wanted.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Whether the view has an image to draw: a fact changed since the last one that left, or the
    /// graph took another form, `form`, which kept none of its textures. The same answer through an
    /// image.
    pub(crate) fn is_due(&self, form: u64) -> bool {
        self.wanted.load(Ordering::Relaxed) != self.shown.load(Ordering::Relaxed)
            || self.shown_form.load(Ordering::Relaxed) != form
    }

    /// The last pass of the view is recorded, in the form `form`.
    pub(crate) fn note_drawn(&self, form: u64) {
        self.drawn_form.store(form, Ordering::Relaxed);
        self.drawn
            .store(self.wanted.load(Ordering::Relaxed), Ordering::Relaxed);
    }
}
