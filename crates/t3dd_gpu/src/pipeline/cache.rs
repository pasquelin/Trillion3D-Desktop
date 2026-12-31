//! The cache of pipelines the driver produces on the machine of the player, read again at the
//! next launch (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14 "Cache natif", F27, P102, P103, P117): what spares
//! compiling every pipeline at each launch. **The realization alone writes and reads it**, in a
//! file it names under the folder the device received at its opening, one per identity of card and
//! driver: no function gives it bytes of cache. It writes only what its API just gave, after a
//! header of its own; on reading, a file cut short, a size or a hash that differ, or another
//! identity give **an empty cache**, never a call with those bytes.
//!
//! What a cache read at the opening gave (`CacheLoad`), and why one is refused (`CacheRefusal`),
//! for every realization; the form of the file, which the reference backend reads and writes
//! (`file`), compiled with it alone.

#[cfg(any(test, feature = "reference-backend"))]
pub(crate) mod file;

/// Why a cache read was refused: the cache is then empty, never given to the API.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CacheRefusal {
    /// Shorter than its header or than the size it says.
    Truncated,
    /// Longer than the size it says, or than `gpu.pipeline_cache.max_bytes`.
    Oversized,
    /// Not a file of cache of the engine, or of another form.
    OtherForm,
    /// Of another card, driver, system, generation of API or width of pointer.
    Foreign,
    /// Its content is not the one its hash names.
    Corrupt,
    /// The system refused to read it.
    Unreadable,
    /// `gpu.pipeline_cache.max_bytes` is set outside its range: nothing is read.
    SettingOutOfRange,
}

impl CacheRefusal {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Truncated => "truncated",
            Self::Oversized => "oversized",
            Self::OtherForm => "other_form",
            Self::Foreign => "foreign",
            Self::Corrupt => "corrupt",
            Self::Unreadable => "unreadable",
            Self::SettingOutOfRange => "setting_out_of_range",
        }
    }
}

/// What reading the cache at the opening gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CacheLoad {
    /// The realization reads no cache yet (its lot is to come): every pipeline is compiled.
    #[default]
    Unsupported,
    /// No folder of cache, or the cache turned off (`gpu.pipeline_cache.enable`).
    Off,
    /// No file for this identity: a first launch, or a driver updated.
    Absent,
    /// Read, and given to the API.
    Loaded {
        /// Its bytes.
        bytes: u64,
    },
    /// Refused, and the cache is empty.
    Refused(CacheRefusal),
}

impl CacheLoad {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Off => "off",
            Self::Absent => "absent",
            Self::Loaded { .. } => "loaded",
            Self::Refused(refusal) => refusal.as_str(),
        }
    }
}
