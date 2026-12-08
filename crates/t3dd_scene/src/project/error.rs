//! The errors of the projection and of the loading, and their codes in the domain `scene`
//! (docs/design/scene.md §9, « Signalements »). A closed list: `codes::ALL` holds it.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_ecs::EcsError;

use crate::compose::ComposeError;
use crate::format::SceneError;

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

    /// Every code of the projection and of the loading.
    pub static ALL: &[&ErrorCode] = &[
        &MEMORY_INSUFFICIENT,
        &LOAD_FAILED,
        &REVEAL_DOWNGRADED,
        &IDENTITY_COLLISION,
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
            Self::Unidentified => crate::format::codes::PARSE_FAILED,
        }
    }
}

impl fmt::Display for ProjectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.code())?;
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
                 may take; free memory, or raise scene.load.memory_margin_fraction"
            ),
            Self::Unidentified => write!(
                f,
                "the header of the document gives no identity: write its key `id`"
            ),
            Self::LoadFailed { errors } => write!(
                f,
                "the loading met {errors} errors and scene.load.on_error is fail: nothing is \
                 applied; repair the document, or set scene.load.on_error to continue"
            ),
        }
    }
}

impl std::error::Error for ProjectionError {}
