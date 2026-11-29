//! The codes of the domain `module`: a closed list, and `ALL` holds it.

use t3dd_base::ErrorCode;

t3dd_base::error_code!(
    /// A module's load fingerprint differs from the one the host expects: the error names
    /// the field that differs.
    pub FINGERPRINT_MISMATCH = "module.fingerprint_mismatch"
);
t3dd_base::error_code!(
    /// A module present misses a fact it needs: it cannot be switched on until the fact
    /// appears; the error names the capability and why it is missing.
    pub BLOCKED = "module.blocked"
);
t3dd_base::error_code!(
    /// A module requires a module that is not present.
    pub REQUIRES_UNKNOWN = "module.requires_unknown"
);
t3dd_base::error_code!(
    /// The modules present require one another in a loop.
    pub REQUIRES_CYCLE = "module.requires_cycle"
);
t3dd_base::error_code!(
    /// Two modules declare the same name (a command, a set of settings, a journal channel,
    /// a family): the error names both.
    pub DECLARED_TWICE = "module.declared_twice"
);
t3dd_base::error_code!(
    /// A step of a module failed: the error names the module and the code of its failure.
    pub STEP_FAILED = "module.step_failed"
);
t3dd_base::error_code!(
    /// A module cannot be switched off while a module switched on requires it, unless the
    /// cascade is asked: the error names them.
    pub REQUIRED = "module.required"
);
t3dd_base::error_code!(
    /// The module named is not present in this program: the directory knows it, the game
    /// did not take it.
    pub ABSENT = "module.absent"
);
t3dd_base::error_code!(
    /// No module of the engine has this name.
    pub UNKNOWN = "module.unknown"
);
t3dd_base::error_code!(
    /// A preparation ended without giving its outcome — it panicked, was dropped, or its
    /// scheduler stopped: the module stays off, and what it opened is closed.
    pub PREPARE_INTERRUPTED = "module.prepare_interrupted"
);
t3dd_base::error_code!(
    /// A module declares it gives a fact the engine does not know (`KNOWN_FACTS`).
    pub FACT_UNKNOWN = "module.fact_unknown"
);
t3dd_base::error_code!(
    /// A module declares it gives a fact whose provider is another: the error names both.
    pub FACT_NOT_ITS_OWN = "module.fact_not_its_own"
);

t3dd_base::error_code!(
    /// A module publishes a fact it did not declare it gives.
    pub FACT_NOT_DECLARED = "module.fact_not_declared"
);
t3dd_base::error_code!(
    /// A handle of a life of a module that ended — stopped, or abandoned before its
    /// installation — is used: it opens and publishes nothing more.
    pub HANDLE_REVOKED = "module.handle_revoked"
);
t3dd_base::error_code!(
    /// A module names, as the time its threads may take to end, a setting that none of its
    /// sets declares.
    pub STOP_WAIT_UNKNOWN = "module.stop_wait_unknown"
);
t3dd_base::error_code!(
    /// An installation withholds a capability its module did not declare it gives.
    pub CAPABILITY_UNKNOWN = "module.capability_unknown"
);

/// Every code of the domain `module`.
pub static ALL: &[&ErrorCode] = &[
    &FINGERPRINT_MISMATCH,
    &BLOCKED,
    &REQUIRES_UNKNOWN,
    &REQUIRES_CYCLE,
    &DECLARED_TWICE,
    &STEP_FAILED,
    &REQUIRED,
    &ABSENT,
    &UNKNOWN,
    &PREPARE_INTERRUPTED,
    &FACT_UNKNOWN,
    &FACT_NOT_ITS_OWN,
    &FACT_NOT_DECLARED,
    &HANDLE_REVOKED,
    &STOP_WAIT_UNKNOWN,
    &CAPABILITY_UNKNOWN,
];
