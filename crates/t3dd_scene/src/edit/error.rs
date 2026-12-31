//! What an edit refuses, and its codes.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode, StableId};
use t3dd_command::CommandError;
use t3dd_ecs::EcsError;
use t3dd_reflect::ReflectError;

use crate::document::DocumentError;
use crate::format::KeptReason;

/// The codes of the edits (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.14, §9; `004-point-de-service-et-publication.md` A21.12).
pub mod codes {
    use t3dd_base::ErrorCode;

    /// An edit names an object the document does not hold: the code of a lookup that finds no
    /// object, declared once with the lookups.
    pub use crate::identity::codes::OBJECT_NOT_FOUND;

    t3dd_base::error_code!(
        /// An edit names a component the object does not have.
        pub COMPONENT_NOT_FOUND = "scene.component_not_found"
    );
    t3dd_base::error_code!(
        /// An edit of a component whose block the document keeps read only (more recent than
        /// the code, or older without a step of migration): writing it would leave two versions
        /// of one component on the object, and the next save would lose the newer one.
        pub COMPONENT_READ_ONLY = "scene.component_read_only"
    );
    t3dd_base::error_code!(
        /// A value of a field or of a component the type of its place does not take.
        pub VALUE_REFUSED = "scene.value_refused"
    );
    t3dd_base::error_code!(
        /// A step of the history this document does not know any more, or whose values for a
        /// redo were not kept: an internal fault, said, never a value made up.
        pub STEP_LOST = "scene.step_lost"
    );

    t3dd_base::error_code!(
        /// A copy asks more identities than the source of its call has left: nothing copied.
        pub IDENTITIES_USED_UP = "scene.identities_used_up"
    );

    t3dd_base::error_code!(
        /// An edit, an undo or a redo refused midway whose giving back was refused too: the
        /// document is as far as it got, its revision moved. Said apart so that the history
        /// can drop the step (its reading of this code comes with its own lot).
        pub HALF_DONE = "scene.edit_half_done"
    );

    /// Every code the edits declare; `OBJECT_NOT_FOUND` is in the list of the lookups.
    pub static ALL: &[&ErrorCode] = &[
        &COMPONENT_NOT_FOUND,
        &COMPONENT_READ_ONLY,
        &VALUE_REFUSED,
        &STEP_LOST,
        &IDENTITIES_USED_UP,
        &HALF_DONE,
    ];
}

/// What an edit refuses. Small and `Copy`. Every refusal leaves the document as it was, but
/// `HalfDone`: a change refused midway whose giving back was refused too leaves the document as
/// far as it went, said so to the caller.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EditError {
    /// `scene.object_not_found`.
    ObjectNotFound(StableId),
    /// `scene.component_not_found`.
    ComponentNotFound(StableId),
    /// `scene.component_read_only`: the block kept, why, and the object.
    ComponentReadOnly(StableId, KeptReason),
    /// `scene.value_refused`, with the refusal of the reflection.
    ValueRefused(ReflectError),
    /// `scene.step_lost`.
    StepLost,
    /// `scene.identities_used_up`.
    IdentitiesUsedUp,
    /// `scene.wrong_track`: the document is not edited in the world of this track (closed, or
    /// open in another track).
    WrongTrack,
    /// `scene.not_an_instance`: an override edit names an object that is no instance.
    NotAnInstance(StableId),
    /// `scene.composition_cycle`: the object would be an instance of its own document.
    CompositionCycle(StableId),
    /// `scene.composition_cycle`: the document would include itself.
    IncludesItself(StableId),
    /// `scene.object_not_found`: the document holds no such occurrence of an identity held
    /// more than once.
    NoSuchOccurrence(StableId, u32),
    /// `scene.edit_half_done`: a change refused midway, then its giving back refused too.
    HalfDone,
    /// A refusal of the document, with its own code.
    Document(DocumentError),
}

impl From<DocumentError> for EditError {
    fn from(error: DocumentError) -> Self {
        Self::Document(error)
    }
}

impl From<EcsError> for EditError {
    fn from(error: EcsError) -> Self {
        Self::Document(DocumentError::Ecs(error))
    }
}

impl From<ReflectError> for EditError {
    fn from(error: ReflectError) -> Self {
        Self::ValueRefused(error)
    }
}

impl HasErrorCode for EditError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::ObjectNotFound(_) | Self::NoSuchOccurrence(..) => codes::OBJECT_NOT_FOUND,
            Self::ComponentNotFound(_) => codes::COMPONENT_NOT_FOUND,
            Self::ComponentReadOnly(..) => codes::COMPONENT_READ_ONLY,
            Self::ValueRefused(_) => codes::VALUE_REFUSED,
            Self::StepLost => codes::STEP_LOST,
            Self::IdentitiesUsedUp => codes::IDENTITIES_USED_UP,
            Self::HalfDone => codes::HALF_DONE,
            Self::WrongTrack => crate::project::codes::WRONG_TRACK,
            Self::NotAnInstance(_) => crate::compose::codes::NOT_AN_INSTANCE,
            Self::CompositionCycle(_) | Self::IncludesItself(_) => {
                crate::compose::codes::COMPOSITION_CYCLE
            }
            Self::Document(error) => error.code(),
        }
    }
}

impl EditError {
    /// The error a command answers, its code kept.
    pub fn to_command(self) -> CommandError {
        let code = self.code();
        let message = match self {
            Self::ObjectNotFound(id) => {
                t3dd_base::message!("the document holds no object {id}", id = id; hint_command = "scene.object.list")
            }
            Self::ComponentNotFound(id) => {
                t3dd_base::message!("the object {id} has no component of that type", id = id; hint_command = "scene.object.get")
            }
            Self::ComponentReadOnly(id, _) => t3dd_base::message!(
                "the object {id} keeps a block of that type read only; the edit would lose it",
                id = id; hint_command = "scene.object.destroy"
            ),
            Self::ValueRefused(_) => {
                t3dd_base::message!("the value does not fit the type of its place")
            }
            Self::StepLost => {
                t3dd_base::message!("the step is no longer known to the document"; hint_command = "history.list")
            }
            Self::IdentitiesUsedUp => {
                t3dd_base::message!("the source of identities of the call has not that many left")
            }
            Self::WrongTrack => t3dd_base::message!(
                "the document is not edited in this track: send the command to its edit track";
                hint_command = "scene.list"
            ),
            Self::NotAnInstance(id) => t3dd_base::message!(
                "the object {id} is no instance: it takes no override", id = id;
                hint_command = "scene.object.get"
            ),
            Self::CompositionCycle(id) => t3dd_base::message!(
                "the object {id} would be an instance of its own document", id = id;
                hint_command = "scene.instance.get"
            ),
            Self::IncludesItself(id) => t3dd_base::message!(
                "the document {id} would include itself", id = id;
                hint_command = "scene.include.list"
            ),
            Self::NoSuchOccurrence(id, occurrence) => t3dd_base::message!(
                "the document holds no occurrence {occurrence} of the identity {id} held more than once",
                id = id, occurrence = occurrence;
                hint_command = "scene.object.list"
            ),
            Self::HalfDone => t3dd_base::message!(
                "the change was refused midway and could not be given back: the document is as far as it got";
                hint_command = "history.list"
            ),
            Self::Document(_) => t3dd_base::message!("the document refused the change"),
        };
        CommandError::new(code, message)
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        t3dd_base::write_code_head(f, self.code())?;
        match self {
            Self::ObjectNotFound(id) => write!(f, "the document holds no object {id}"),
            Self::ComponentNotFound(id) => {
                write!(f, "the object {id} has no component of that type")
            }
            Self::ComponentReadOnly(id, reason) => write!(
                f,
                "the object {id} keeps a block of that type read only ({}); the edit would lose it",
                reason.code()
            ),
            Self::ValueRefused(error) => write!(f, "the value does not fit its place: {error}"),
            Self::StepLost => f.write_str("the step is no longer known to the document"),
            Self::IdentitiesUsedUp => {
                f.write_str("the source of identities of the call has not that many left")
            }
            Self::WrongTrack => f.write_str("the document is not edited in this track"),
            Self::NotAnInstance(id) => write!(f, "the object {id} is no instance"),
            Self::CompositionCycle(id) => {
                write!(
                    f,
                    "the object {id} would be an instance of its own document"
                )
            }
            Self::IncludesItself(id) => write!(f, "the document {id} would include itself"),
            Self::NoSuchOccurrence(id, occurrence) => write!(
                f,
                "the document holds no occurrence {occurrence} of the identity {id} held more than once"
            ),
            Self::HalfDone => f.write_str(
                "the change was refused midway and could not be given back: the document is as far as it got",
            ),
            Self::Document(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for EditError {}
