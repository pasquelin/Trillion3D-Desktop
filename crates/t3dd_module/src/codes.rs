//! The codes of the domain `module`: a closed list, and `ALL` holds it.

use t3dd_base::ErrorCode;

t3dd_base::error_code!(
    /// A module's load fingerprint differs from the one the host expects: the error names
    /// the field that differs.
    pub FINGERPRINT_MISMATCH = "module.fingerprint_mismatch"
);
t3dd_base::error_code!(
    /// A module present misses what it needs to run — a fact, a device: it waits, blocked,
    /// until it can be prepared again; the error says why.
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
    /// The outbox of a life of a module that ended — stopped, or abandoned before its
    /// installation — publishes: refused. An opening by the opener of such a life is refused
    /// by the scheduler (`task.owner_revoked`).
    pub HANDLE_REVOKED = "module.handle_revoked"
);
t3dd_base::error_code!(
    /// A module names, as the time its threads may take to end, a setting that none of its
    /// sets declares.
    pub STOP_WAIT_UNKNOWN = "module.stop_wait_unknown"
);
t3dd_base::error_code!(
    /// A module declares it gives a capability that no host has (`Capabilities::NAMES`), or
    /// an installation withholds a capability its module did not declare it gives.
    pub CAPABILITY_UNKNOWN = "module.capability_unknown"
);
t3dd_base::error_code!(
    /// A module takes an offer of a module it does not require.
    pub OFFER_NOT_REQUIRED = "module.offer_not_required"
);
t3dd_base::error_code!(
    /// A module takes an offer the module it names never makes.
    pub OFFER_UNKNOWN = "module.offer_unknown"
);
t3dd_base::error_code!(
    /// Two modules take the same offer: the error names both.
    pub OFFER_TAKEN_TWICE = "module.offer_taken_twice"
);
t3dd_base::error_code!(
    /// A preparation offers, or takes, an offer its module did not declare.
    pub OFFER_UNDECLARED = "module.offer_undeclared"
);
t3dd_base::error_code!(
    /// A preparation makes the same offer twice in one life.
    pub OFFER_TWICE = "module.offer_twice"
);
t3dd_base::error_code!(
    /// The life of the module that offers made no such offer: the module that takes it fails.
    pub OFFER_ABSENT = "module.offer_absent"
);
t3dd_base::error_code!(
    /// The value of an offer is still held by a lease, which never came back: switch the module
    /// that offers off with the cascade, then on again.
    pub OFFER_HELD = "module.offer_held"
);

t3dd_base::error_code!(
    /// A switch-on refused: the host gave every number a life of a module may have, and never
    /// gives one twice.
    pub LIVES_EXHAUSTED = "module.lives_exhausted"
);

t3dd_base::error_code!(
    /// A lot of the main track came without the host of the modules: node S3 took the sets that
    /// changed so that no pass piles up, and tells them at the first lot that lends the host.
    pub HOST_NOT_LENT = "module.host_not_lent"
);
t3dd_base::error_code!(
    /// The graphs of a generation of the modules were refused, at their compilation, their binding
    /// twice, or their installation: the switch-ons that waited for them fail; ask them again.
    pub GRAPHS_REFUSED = "module.graphs_refused"
);
t3dd_base::error_code!(
    /// A compilation of the graphs failed with no switch-on waiting for it: the graphs in force
    /// stay; any change that builds a recipe tries again.
    pub GRAPHS_FAILED_WITHOUT_MODULE = "module.graphs_failed_without_module"
);
t3dd_base::error_code!(
    /// A switch-on undone before its installation: a switch-off came first.
    pub START_CANCELLED = "module.start_cancelled"
);
t3dd_base::error_code!(
    /// A switch-off undone before its stop: a switch-on came first, and the module runs on.
    pub STOP_CANCELLED = "module.stop_cancelled"
);
t3dd_base::error_code!(
    /// A module required failed, or panicked: the modules that require it go off with it.
    pub REQUIREMENT_FAILED = "module.requirement_failed"
);
t3dd_base::error_code!(
    /// One step of a module at node S3 lasted past the share of the lot: a fault of the module.
    pub SERVICE_OVERRAN = "module.service_overran"
);
t3dd_base::error_code!(
    /// The code of a module panicked at node S3: that module goes off, the engine goes on.
    pub PANICKED = "module.panicked"
);
t3dd_base::error_code!(
    /// The drop of a value a module made panicked as the host dropped it: caught and counted,
    /// the host goes on.
    pub DROP_PANICKED = "module.drop_panicked"
);
t3dd_base::error_code!(
    /// A module switched on again, whose threads of an earlier life still run past the time its
    /// stop gives them: the switch-on fails.
    pub EARLIER_THREAD_ALIVE = "module.earlier_thread_alive"
);
t3dd_base::error_code!(
    /// The recipe of the launch asked once the host was lent: every later recipe comes from node
    /// S3.
    pub LAUNCH_RECIPE_LATE = "module.launch_recipe_late"
);
t3dd_base::error_code!(
    /// A node of the modules received an input that is not the lot of a track: a fault of the
    /// graph that holds it.
    pub NOT_A_TRACK_LOT = "module.not_a_track_lot"
);
t3dd_base::error_code!(
    /// A recipe of the graphs was compiled on the template of service of a track that is not the
    /// main one: the nodes of the modules live in the graph of service of the main track only.
    pub RECIPE_NOT_MAIN = "module.recipe_not_main"
);
t3dd_base::error_code!(
    /// A switch refused because too many wait already: no place is free in the reserve of the
    /// requests, or `module.switch_requests_per_module` requests of the same sense wait on the
    /// module. Asked again once the module has ended its switch, it goes.
    pub SWITCHES_BUSY = "module.switches_busy"
);
t3dd_base::error_code!(
    /// A switch refused because the host of the modules stopped, or was dropped: nothing more
    /// is switched.
    pub HOST_STOPPED = "module.host_stopped"
);
t3dd_base::error_code!(
    /// The host of the modules is not born: the reserve of the places of the switches, twice
    /// `module.switch_requests_per_module` per module present plus one per module, passes what
    /// the receipt of a request can name. The message gives the largest value admitted.
    pub RESERVE_TOO_LARGE = "module.reserve_too_large"
);
t3dd_base::error_code!(
    /// A preparation asks an emitter of a topic that none of the sets of commands of its module
    /// declares: a module emits its own topics only.
    pub TOPIC_NOT_ITS_OWN = "module.topic_not_its_own"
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
    &OFFER_NOT_REQUIRED,
    &OFFER_UNKNOWN,
    &OFFER_TAKEN_TWICE,
    &OFFER_UNDECLARED,
    &OFFER_TWICE,
    &OFFER_ABSENT,
    &OFFER_HELD,
    &LIVES_EXHAUSTED,
    &HOST_NOT_LENT,
    &GRAPHS_REFUSED,
    &GRAPHS_FAILED_WITHOUT_MODULE,
    &START_CANCELLED,
    &STOP_CANCELLED,
    &REQUIREMENT_FAILED,
    &SERVICE_OVERRAN,
    &PANICKED,
    &DROP_PANICKED,
    &EARLIER_THREAD_ALIVE,
    &LAUNCH_RECIPE_LATE,
    &NOT_A_TRACK_LOT,
    &RECIPE_NOT_MAIN,
    &SWITCHES_BUSY,
    &HOST_STOPPED,
    &RESERVE_TOO_LARGE,
    &TOPIC_NOT_ITS_OWN,
];

#[cfg(test)]
mod tests {
    /// Each code of the list is in the domain `module`, and none is there twice.
    #[test]
    fn codes_are_distinct_and_in_the_domain_module() {
        for (at, code) in super::ALL.iter().enumerate() {
            assert_eq!(code.domain(), "module", "{}", code.as_str());
            assert!(super::ALL[at + 1..].iter().all(|other| other != code));
        }
    }
}
