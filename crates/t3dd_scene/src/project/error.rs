//! The errors of the projection and of the loading, and their codes in the domain `scene`
//! (docs/design/scene.md §9, « Signalements »). A closed list: `codes::ALL` holds it.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_ecs::EcsError;

use crate::compose::ComposeError;
use crate::format::SceneError;
use crate::settings::SceneLoadSettings;

/// The codes of the projection and of the loading.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// A loading whose peak, estimated before any decoding, does not hold in the share of
        /// the memory left that `scene.load.memory_margin_fraction` gives it.
        pub MEMORY_INSUFFICIENT = "scene.memory_insufficient"
    );
    t3dd_base::error_code!(
        /// A loading in play stopped on what it could not read (`scene.load.on_error = fail`):
        /// nothing is applied.
        pub LOAD_FAILED = "scene.load_failed"
    );
    t3dd_base::error_code!(
        /// `at_once` asked for a track that plays: the loading is shown group by group.
        pub REVEAL_DOWNGRADED = "scene.reveal_downgraded"
    );
    t3dd_base::error_code!(
        /// A projection met an identity the world already holds: that entity is not made.
        pub IDENTITY_COLLISION = "scene.identity_collision"
    );

    t3dd_base::error_code!(
        /// A whole projection of a document already projected into this world: refused, the
        /// projection in place stays (unload it first).
        pub ALREADY_PROJECTED = "scene.already_projected"
    );
    t3dd_base::error_code!(
        /// A work on a document that is not edited in the world of this track (a partial
        /// projection, a removal): refused, nothing changed.
        pub WRONG_TRACK = "scene.wrong_track"
    );
    t3dd_base::error_code!(
        /// A partial projection that names no object: refused, nothing asked of the background.
        pub NOTHING_ASKED = "scene.nothing_asked"
    );
    t3dd_base::error_code!(
        /// A component the projection leaves out, counted and said: of a type without a
        /// starting value, or of a type of link.
        pub COMPONENT_NOT_PROJECTED = "scene.component_not_projected"
    );

    /// Every code of the projection and of the loading.
    pub static ALL: &[&ErrorCode] = &[
        &MEMORY_INSUFFICIENT,
        &LOAD_FAILED,
        &REVEAL_DOWNGRADED,
        &IDENTITY_COLLISION,
        &ALREADY_PROJECTED,
        &WRONG_TRACK,
        &COMPONENT_NOT_PROJECTED,
        &NOTHING_ASKED,
    ];
}

/// Why a projection or a loading is refused.
#[derive(Clone, Copy, Debug)]
pub enum ProjectionError {
    /// The resolution of the document, or the writing of a value through it.
    Compose(ComposeError),
    /// The world refused.
    Ecs(EcsError),
    /// The reading of the document.
    Scene(SceneError),
    /// The plan was made for another freeze of the types than the world's it is applied to.
    TypesChanged,
    /// The handles given are not one per object of the plan.
    HandlesMismatch {
        /// The objects of the plan.
        expected: usize,
        /// The handles given.
        given: usize,
    },
    /// The peak a loading would reach does not hold in the room it may take.
    MemoryInsufficient {
        /// The peak estimated, in bytes.
        estimate: u64,
        /// The room the loading may take, in bytes.
        room: u64,
    },
    /// A whole projection of a document already projected into this world.
    AlreadyProjected,
    /// A partial projection that names no object.
    NothingAsked,
    /// The job of the background stopped before its end (cancelled, dropped).
    Stopped,
    /// The batch of a projection could not be filled off the frame: its handles given back.
    Unfilled,
    /// The document is not edited in the world of this track.
    WrongTrack,
    /// The header of the document gives no identity (`id`): it cannot be projected nor found.
    Unidentified,
    /// A loading in play met errors and `scene.load.on_error` is `fail`.
    LoadFailed {
        /// The errors met.
        errors: u32,
    },
}

impl From<ComposeError> for ProjectionError {
    fn from(error: ComposeError) -> Self {
        Self::Compose(error)
    }
}

impl From<EcsError> for ProjectionError {
    fn from(error: EcsError) -> Self {
        Self::Ecs(error)
    }
}

impl From<SceneError> for ProjectionError {
    fn from(error: SceneError) -> Self {
        Self::Scene(error)
    }
}

impl HasErrorCode for ProjectionError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Compose(error) => error.code(),
            Self::Ecs(error) => error.code(),
            Self::Scene(error) => error.code(),
            Self::TypesChanged => t3dd_ecs::codes::TYPES_CHANGED,
            Self::HandlesMismatch { .. } => t3dd_ecs::codes::WRONG_TYPE,
            Self::MemoryInsufficient { .. } => codes::MEMORY_INSUFFICIENT,
            Self::LoadFailed { .. } => codes::LOAD_FAILED,
            Self::AlreadyProjected => codes::ALREADY_PROJECTED,
            Self::NothingAsked => codes::NOTHING_ASKED,
            Self::Stopped => codes::LOAD_FAILED,
            Self::Unfilled => codes::LOAD_FAILED,
            Self::WrongTrack => codes::WRONG_TRACK,
            Self::Unidentified => crate::format::codes::PARSE_FAILED,
        }
    }
}

impl fmt::Display for ProjectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code().as_str())?;
        f.write_str(t3dd_base::CODE_SEPARATOR)?;
        match self {
            Self::Compose(error) => write!(f, "{error}"),
            Self::Ecs(error) => write!(f, "{error}"),
            Self::Scene(error) => write!(f, "{error}"),
            Self::TypesChanged => write!(
                f,
                "the projection was prepared for other types than the world's: prepare it again"
            ),
            Self::HandlesMismatch { expected, given } => write!(
                f,
                "{given} handles given for a projection of {expected} objects"
            ),
            Self::MemoryInsufficient { estimate, room } => write!(
                f,
                "the loading would reach {estimate} bytes at its peak, past the {room} bytes it \
                 may take; free memory, or raise {setting}",
                setting = SceneLoadSettings::MEMORY_MARGIN_FRACTION_NAME,
            ),
            Self::AlreadyProjected => write!(
                f,
                "the document is already projected into this world: unload it before projecting \
                 it whole again"
            ),
            Self::NothingAsked => write!(
                f,
                "the partial projection names no object: name the deferred objects to project"
            ),
            Self::Stopped => write!(
                f,
                "the job of the background stopped before its end: nothing is applied"
            ),
            Self::Unfilled => write!(
                f,
                "the batch of the projection could not be filled off the frame: its handles are \
                 given back, nothing is applied"
            ),
            Self::WrongTrack => write!(
                f,
                "the document is not edited in the world of this track: send the work to its \
                 edit track"
            ),
            Self::Unidentified => write!(
                f,
                "the header of the document gives no identity: write its key `id`"
            ),
            Self::LoadFailed { errors } => write!(
                f,
                "the loading met {errors} errors and {setting} is fail: nothing is \
                 applied; repair the document, or set {setting} to continue",
                setting = SceneLoadSettings::ON_ERROR_NAME,
            ),
        }
    }
}

impl std::error::Error for ProjectionError {}
