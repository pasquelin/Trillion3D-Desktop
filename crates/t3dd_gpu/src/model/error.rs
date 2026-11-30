//! The refusals of the layer: one code each, one meaning each, the Rust variant named alike.
//!
//! An error is small and `Copy`: it carries only static texts and numbers, so that giving it
//! back allocates nothing. Each code says what to do in its documentation; the commands carry
//! the same text to whoever called them.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_collections::NameError;

use crate::model::handles::{AdapterAsked, AdapterId};
use crate::settings::base::BackendChoice;

/// The codes of the domain `gpu` that the device and its adapters give.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// An adapter under the floor of its API: listed with what it misses, never chosen.
        /// What to do: choose an adapter whose verdict is `meets` (`gpu.adapter.list`).
        pub ADAPTER_BELOW_FLOOR = "gpu.adapter_below_floor"
    );
    t3dd_base::error_code!(
        /// The adapter asked for is not in the list (an identifier absent, a rank past its
        /// end). What to do: read the adapters again (`gpu.adapter.reread`) and choose one of
        /// the list.
        pub ADAPTER_NOT_FOUND = "gpu.adapter_not_found"
    );
    t3dd_base::error_code!(
        /// No adapter of the list meets the floor, or the only ones run on the processor and
        /// `gpu.adapter.allow_software` refuses them. What to do: read the verdict of each
        /// adapter in the journal, channel gpu (`journal.read`), written as the module blocks;
        /// on a machine of tests, allow the adapters that run on the processor; once an adapter
        /// is there, turn the module off and on.
        pub NO_USABLE_ADAPTER = "gpu.no_usable_adapter"
    );
    t3dd_base::error_code!(
        /// A path the device does not carry, or that a setting turned off. What to do: read
        /// its reason (`gpu.capability.get`), and change the setting that forces it.
        pub PATH_BLOCKED = "gpu.path_blocked"
    );
    t3dd_base::error_code!(
        /// The API refused to make an object. What to do: read the journal of the device.
        pub NATIVE_REFUSED = "gpu.native_refused"
    );
    t3dd_base::error_code!(
        /// The realization `gpu.backend` names is not in this binary, or the binary holds no
        /// realization of its platform for `auto`. What to do: choose a realization the binary
        /// holds, as the refusal lists them (`gpu.backend`), or a binary that holds the one
        /// asked; `auto` takes only the realizations of the platform, never `reference`.
        pub BACKEND_ABSENT = "gpu.backend_absent"
    );
    t3dd_base::error_code!(
        /// A name of the layer (an adapter's, an extension's) the table of interned names
        /// refused; the API refused nothing. What to do: read the code of the table it carries
        /// (`name.table_full`, `name.too_long`); for a name too long, raise `name.max_bytes`.
        pub NAME_REFUSED = "gpu.name_refused"
    );

    /// Every code of this list, in the order above.
    pub static ALL: &[&ErrorCode] = &[
        &ADAPTER_BELOW_FLOOR,
        &ADAPTER_NOT_FOUND,
        &NO_USABLE_ADAPTER,
        &PATH_BLOCKED,
        &NATIVE_REFUSED,
        &BACKEND_ABSENT,
        &NAME_REFUSED,
    ];
}

/// A refusal of the layer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuError {
    /// `gpu.adapter_below_floor`: the adapter misses what the floor asks.
    AdapterBelowFloor {
        /// The adapter refused.
        adapter: AdapterId,
        /// What it misses: a dotted path of the published fact and the value asked
        /// (`gpu.family.apple7`, `system.version`).
        missing: &'static str,
        /// Why, in words.
        reason: &'static str,
    },
    /// `gpu.adapter_not_found`: the list has no adapter of this rank or identifier.
    AdapterNotFound {
        /// The adapter asked for.
        asked: AdapterAsked,
    },
    /// `gpu.no_usable_adapter`: no adapter meets the floor and may be taken.
    NoUsableAdapter {
        /// The adapters listed.
        listed: u32,
        /// The adapters listed under the floor.
        below_floor: u32,
        /// The adapters at the floor that run on the processor, refused by
        /// `gpu.adapter.allow_software`.
        software_refused: u32,
    },
    /// `gpu.path_blocked`: a path the device does not carry or a setting turned off.
    PathBlocked {
        /// The capability, as the table of paths names it.
        capability: &'static str,
        /// Why (`BlockReason::text`).
        reason: &'static str,
    },
    /// `gpu.native_refused`: the API refused to make an object.
    NativeRefused {
        /// What the API was asked to make.
        object: &'static str,
    },
    /// `gpu.backend_absent`: the realization asked is not in this binary.
    BackendAbsent {
        /// The value of `gpu.backend` that named it.
        asked: &'static str,
    },
    /// `gpu.name_refused`: the table of interned names refused a name of the layer.
    NameRefused {
        /// What could not be named.
        what: &'static str,
        /// Why the table refused it.
        error: NameError,
    },
}

impl HasErrorCode for GpuError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::AdapterBelowFloor { .. } => codes::ADAPTER_BELOW_FLOOR,
            Self::AdapterNotFound { .. } => codes::ADAPTER_NOT_FOUND,
            Self::NoUsableAdapter { .. } => codes::NO_USABLE_ADAPTER,
            Self::PathBlocked { .. } => codes::PATH_BLOCKED,
            Self::NativeRefused { .. } => codes::NATIVE_REFUSED,
            Self::BackendAbsent { .. } => codes::BACKEND_ABSENT,
            Self::NameRefused { .. } => codes::NAME_REFUSED,
        }
    }
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::AdapterBelowFloor {
                adapter,
                missing,
                reason,
            } => write!(
                f,
                "{code}: adapter {adapter} misses {missing} ({reason}); choose an adapter that meets the floor"
            ),
            Self::AdapterNotFound { asked } => write!(
                f,
                "{code}: no adapter {asked}; read the adapters again and choose one of the list"
            ),
            Self::NoUsableAdapter {
                listed,
                below_floor,
                software_refused,
            } => write!(
                f,
                "{code}: {listed} listed, {below_floor} under the floor, {software_refused} refused as software"
            ),
            Self::PathBlocked { capability, reason } => {
                write!(f, "{code}: {capability} is blocked: {reason}")
            }
            Self::NativeRefused { object } => {
                write!(f, "{code}: the API refused to make {object}")
            }
            Self::BackendAbsent { asked } if *asked == BackendChoice::Auto.as_str() => write!(
                f,
                "{code}: no realization of its platform is in this binary, and auto takes only those"
            ),
            Self::BackendAbsent { asked } => {
                write!(f, "{code}: the realization {asked} is not in this binary")
            }
            Self::NameRefused { what, error } => write!(
                f,
                "{code}: {what} could not be named ({}: {error})",
                error.code()
            ),
        }
    }
}

impl std::error::Error for GpuError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_gives_its_own_code() {
        let refusals = [
            GpuError::AdapterBelowFloor {
                adapter: AdapterId(1),
                missing: "gpu.family.apple7",
                reason: "Mac with an Intel processor (family Mac2)",
            },
            GpuError::AdapterNotFound {
                asked: AdapterAsked::Id(AdapterId(1)),
            },
            GpuError::NoUsableAdapter {
                listed: 3,
                below_floor: 2,
                software_refused: 1,
            },
            GpuError::PathBlocked {
                capability: "alias",
                reason: "not_carried",
            },
            GpuError::NativeRefused { object: "device" },
            GpuError::BackendAbsent { asked: "metal" },
            GpuError::NameRefused {
                what: "the name of an adapter",
                error: NameError::TableFull,
            },
        ];
        assert_eq!(refusals.len(), codes::ALL.len());
        for (refusal, code) in refusals.iter().zip(codes::ALL) {
            assert_eq!(refusal.code(), **code);
            assert!(refusal.to_string().starts_with(code.as_str()));
        }
        let rank = GpuError::AdapterNotFound {
            asked: AdapterAsked::Rank(4),
        };
        assert_eq!(
            rank.to_string(),
            "gpu.adapter_not_found: no adapter rank:4; read the adapters again and choose one of the list"
        );
        assert_eq!(
            refusals[2].to_string(),
            "gpu.no_usable_adapter: 3 listed, 2 under the floor, 1 refused as software"
        );
    }
}
