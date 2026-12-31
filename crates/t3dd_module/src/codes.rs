//! The codes of the domain `module`: a closed list, and `ALL` holds it — but `module.blocked`
//! (`BLOCKED`) and `module.starting`, written by the commands, whose gate answers them
//! (`t3dd_command::codes::MODULE_CODES`), which lives outside `ALL` and `LIST`.

/// A module present misses what it needs to run — a fact, a device: it waits, blocked, until it
/// can be prepared again; the error says why. Written by the commands, whose gate refuses a
/// command of a module blocked with it (`t3dd_command::codes::MODULE_CODES`).
pub use t3dd_command::codes::MODULE_BLOCKED as BLOCKED;

t3dd_base::error_codes! {
    /// A module's load fingerprint differs from the one the host expects: the error names
    /// the field that differs.
    pub FINGERPRINT_MISMATCH = "module.fingerprint_mismatch";
    /// A module requires a module that is not present.
    pub REQUIRES_UNKNOWN = "module.requires_unknown";
    /// The modules present require one another in a loop.
    pub REQUIRES_CYCLE = "module.requires_cycle";
    /// A name declared twice — by two modules, by a module and the foundation or the program,
    /// by the program and the foundation, by two lists of the program, or twice by one module —,
    /// or a module given twice in the modules present: the error names each one that declares
    /// it.
    pub DECLARED_TWICE = "module.declared_twice";
    /// A step of a module failed: the error names the module and the code of its failure.
    pub STEP_FAILED = "module.step_failed";
    /// A module cannot be switched off while a module switched on requires it, unless the
    /// cascade is asked: the error names them.
    pub REQUIRED = "module.required";
    /// The module named is not present in this program: the directory knows it, the game
    /// did not take it.
    pub ABSENT = "module.absent";
    /// No module of the engine has this name.
    pub UNKNOWN = "module.unknown";
    /// A module present has an empty name: the empty name means no module. The host is not
    /// born.
    pub NAME_EMPTY = "module.name_empty";
    /// A preparation ended without giving its outcome — it panicked, was dropped, or its
    /// scheduler stopped: the module stays off, and what it opened is closed.
    pub PREPARE_INTERRUPTED = "module.prepare_interrupted";
    /// A module declares it gives a fact the engine does not know (`KNOWN_FACTS`).
    pub FACT_UNKNOWN = "module.fact_unknown";
    /// A module declares it gives a fact whose provider is another: the error names both.
    pub FACT_NOT_ITS_OWN = "module.fact_not_its_own";
    /// A module publishes a fact it did not declare it gives.
    pub FACT_NOT_DECLARED = "module.fact_not_declared";
    /// The outbox of a life of a module that ended — stopped, or abandoned before its
    /// installation — publishes: refused. An opening by the opener of such a life is refused
    /// by the scheduler (`task.owner_revoked`).
    pub HANDLE_REVOKED = "module.handle_revoked";
    /// A module names, as the time its threads may take to end, a setting that none of its
    /// sets declares.
    pub STOP_WAIT_UNKNOWN = "module.stop_wait_unknown";
    /// A module declares it gives a capability that no host has (`Capabilities::WORDS`), or
    /// an installation withholds a capability its module did not declare it gives.
    pub CAPABILITY_UNKNOWN = "module.capability_unknown";
    /// A module declares a set of components or of resources that carries the name of another
    /// module: the error names both.
    pub TYPES_NOT_ITS_OWN = "module.types_not_its_own";
    /// A module declares a journal channel whose name is no key of `journal.level.*`: the error
    /// names the module, the channel and why.
    pub CHANNEL_NAME_REFUSED = "module.channel_name_refused";
    /// A module takes an offer of a module it does not require.
    pub OFFER_NOT_REQUIRED = "module.offer_not_required";
    /// A module takes an offer the module it names never makes.
    pub OFFER_UNKNOWN = "module.offer_unknown";
    /// An offer taken twice: by two modules, the error naming both; or twice by one module,
    /// the error naming it.
    pub OFFER_TAKEN_TWICE = "module.offer_taken_twice";
    /// A preparation offers, or takes, an offer its module did not declare.
    pub OFFER_UNDECLARED = "module.offer_undeclared";
    /// A preparation makes the same offer twice in one life.
    pub OFFER_TWICE = "module.offer_twice";
    /// The life of the module that offers made no such offer: the module that takes it fails.
    pub OFFER_ABSENT = "module.offer_absent";
    /// The value of an offer is still held by a lease, which never came back: switch the module
    /// that offers off with the cascade, then on again.
    pub OFFER_HELD = "module.offer_held";
    /// A switch-on refused: the host gave every number a life of a module may have, and never
    /// gives one twice.
    pub LIVES_EXHAUSTED = "module.lives_exhausted";
    /// A lot of the main track came without the host of the modules: node S3 took the sets that
    /// changed so that no pass piles up, and tells them at the first lot that lends the host.
    pub HOST_NOT_LENT = "module.host_not_lent";
    /// The graphs of a generation of the modules were refused, at their compilation, their binding
    /// twice, or their installation: the switch-ons that waited for them fail; ask them again.
    pub GRAPHS_REFUSED = "module.graphs_refused";
    /// A compilation of the graphs failed with no switch-on waiting for it: the graphs in force
    /// stay; any change that builds a recipe tries again.
    pub GRAPHS_FAILED_WITHOUT_MODULE = "module.graphs_failed_without_module";
    /// A switch-on undone before its installation: a switch-off came first.
    pub START_CANCELLED = "module.start_cancelled";
    /// A switch-off undone before its stop: a switch-on came first, and the module runs on.
    pub STOP_CANCELLED = "module.stop_cancelled";
    /// A module required failed, or panicked: the modules that require it go off with it.
    pub REQUIREMENT_FAILED = "module.requirement_failed";
    /// One step of a module at node S3 lasted past the share of the lot: a fault of the module.
    pub SERVICE_OVERRAN = "module.service_overran";
    /// The code of a module panicked at node S3: that module goes off, the engine goes on.
    pub PANICKED = "module.panicked";
    /// The drop of a value a module made panicked as the host dropped it: caught and counted,
    /// the host goes on.
    pub DROP_PANICKED = "module.drop_panicked";
    /// A module switched on again, whose threads of an earlier life still run past the time its
    /// stop gives them: the switch-on fails.
    pub EARLIER_THREAD_ALIVE = "module.earlier_thread_alive";
    /// The recipe of the launch asked once the host was lent: every later recipe comes from node
    /// S3.
    pub LAUNCH_RECIPE_LATE = "module.launch_recipe_late";
    /// A node of the modules received an input that is not the lot of a track: a fault of the
    /// graph that holds it.
    pub NOT_A_TRACK_LOT = "module.not_a_track_lot";
    /// A recipe of the graphs was compiled on the template of service of a track that is not the
    /// main one: the nodes of the modules live in the graph of service of the main track only.
    pub RECIPE_NOT_MAIN = "module.recipe_not_main";
    /// A world other than the main one was refused by the host: the host builds no graph (no
    /// recipe of the launch) and holds no world either; or the track given is the track of the
    /// main world, or the target given is the main world's, held already.
    pub WORLD_NOT_HELD = "module.world_not_held";
    /// The graph of steps of a world other than the main one was refused: the values that wait
    /// for it, and the common values, keep waiting until the next wait that moves builds it
    /// again. Said in the journal.
    pub WORLD_GRAPHS_REFUSED = "module.world_graphs_refused";
    /// A value of a world the host of the modules does not hold waits for its graph of steps:
    /// it keeps waiting. Said in the journal.
    pub WORLD_GRAPH_NOT_HELD = "module.world_graph_not_held";
    /// A switch refused because too many wait already: no place is free in the reserve of the
    /// requests, or `module.switch_requests_per_module` requests of the same sense wait on the
    /// module. Asked again once the module has ended its switch, it goes.
    pub SWITCHES_BUSY = "module.switches_busy";
    /// A switch refused because the host of the modules stopped, or was dropped: nothing more
    /// is switched.
    pub HOST_STOPPED = "module.host_stopped";
    /// The host of the modules is not born: the reserve of the places of the switches, twice
    /// `module.switch_requests_per_module` per module present plus one per module, passes what
    /// the receipt of a request can name. The message gives the largest value admitted.
    pub RESERVE_TOO_LARGE = "module.reserve_too_large";
    /// A preparation asks an emitter of a topic that none of the sets of commands of its module
    /// declares: a module emits its own topics only.
    pub TOPIC_NOT_ITS_OWN = "module.topic_not_its_own";
    /// A loop was given the main thread already: one passes its door per engine.
    pub MAIN_THREAD_GIVEN = "module.main_thread_given";
    /// The main thread no longer waits for a loop: the engine stops.
    pub MAIN_THREAD_GONE = "module.main_thread_gone";
    /// A work of the background refused: the module holds as many works as
    /// `module.background_per_module` allows, posted and not taken back yet. Its ends come at its
    /// next service; or raise the setting. The work is dropped.
    pub BACKGROUND_BUSY = "module.background_busy";
    /// A module asks a side of a depot of loading it did not declare
    /// (`ModuleDeclarations::loading_depot_posts`, `loading_depot_takes`): the error names the
    /// depot and the module.
    pub LOADING_DEPOT_UNDECLARED = "module.loading_depot_undeclared";
    /// A depot of loading gave a value back: its taker holds as many values as
    /// `module.loading_depot_slots` allows, or no taker runs. The poster keeps the value and posts
    /// it again at its next service point: it is never lost.
    pub LOADING_DEPOT_FULL = "module.loading_depot_full";
    /// The taker of a depot of loading took a value of another type than the one it waits for:
    /// the value is dropped and counted, the journal names the depot.
    pub LOADING_PAYLOAD_FOREIGN = "module.loading_payload_foreign";
    /// A life of a module asks a second hold of the window of loading while it keeps the first:
    /// one hold per module.
    pub LOADING_HOLD_TWICE = "module.loading_hold_twice";
    /// The depots of loading the modules declare close a loop: a module posts in a depot it
    /// takes from, or modules each post in a depot the next one takes from, back to the first.
    /// Each taker says the window done after its posters, so the window would never close: the
    /// host is not born. The error names the modules of the loop.
    pub LOADING_DEPOT_LOOP = "module.loading_depot_loop";
}

/// The codes of the window of loading in the domain `engine`, written by the board of the
/// modules, which opens the window for the facade and for the modules.
pub mod loading {
    t3dd_base::error_codes! {
        /// A window of loading is asked open while one is open: the window ends first, when
        /// every hold said it done (`engine.loading.status` names who holds).
        pub LOADING_ALREADY_OPEN = "engine.loading_already_open";
        /// The first window of loading is still shut past `engine.loading.warn_after_ms`: a
        /// module asked on does not run yet — it prepares, waits to start, or waits blocked —,
        /// and keeps it shut until it runs or fails. Said once per module in the journal.
        pub LOADING_FIRST_WAITS = "engine.loading_first_waits";
    }
}

#[cfg(test)]
mod tests {
    /// Each code of the list is in the domain `module`, and none is there twice.
    #[test]
    fn codes_are_distinct_and_in_the_domain_module() {
        t3dd_base::test_support::codes_are_distinct_in(super::ALL, "module");
    }

    /// Each code of the window of loading is in the domain `engine`, and none is there twice.
    #[test]
    fn codes_of_the_loading_are_in_the_domain_engine() {
        t3dd_base::test_support::codes_are_distinct_in(super::loading::ALL, "engine");
    }
}
