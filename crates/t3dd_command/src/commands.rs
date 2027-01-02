//! The commands of the foundation that this crate owns (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md §9.1):
//! the domains `command`, `session`, `script`, `job`, `event`, `confirmation`, `history`,
//! `gesture`, `backup`, `persist` and `play`. Declared with the macros of
//! `t3dd_command_macros`, as any module declares its own (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md, §4 and §3.3); the facade adds `CORE_SET` to the registry at its step
//! `declare`.

/// The result the tests of the federation read.
#[cfg(all(test, feature = "federation"))]
pub(crate) use declared::CatalogResult;
/// The commands and topics of the foundation this crate owns.
pub use declared::SET as CORE_SET;
/// The result the aids of the tests read.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub(crate) use declared::SearchResult;
pub(crate) use declared::played_here;
pub use declared::{
    AccordArgs, AccordEntry, AccordList, ApproveArgs, ConfirmationEntry, ConfirmationList,
    JobReport, NoArgs, NoResult, TokenArgs,
};
pub(crate) use declared::{
    COUNTER_MAX, GestureArgs, HistoryArgs, NAME_ARG_MAX_BYTES, NODE1_READS, PATH_ARG_MAX_BYTES,
    ScriptArgs, TRACK_ARG_MAX, event_page, job_named, track_of,
};
/// The results the tests of the crate read.
#[cfg(test)]
pub(crate) use declared::{
    CallList, EventPage, GestureList, HistoryPage, JobList, ListResult, PlayerList, ScriptErrors,
    SubscriptionResult,
};
/// The commands that change the players of a world, and their arguments, as the boundary
/// reads them.
pub(crate) use declared::{PLAYER_ADD, PLAYER_REMOVE, PlayArgs as PlayerArgs};
/// The event of a change of players dated for a group, emitted in each world, and the player it
/// writes in the result of its call, at the boundary that ends it.
#[cfg(feature = "paired-tracks")]
pub(crate) use declared::{emit_player_change, write_player};

/// The name of `session.info`, which the surfaces pin.
pub const SESSION_INFO: &str = "session.info";

/// The name of `command.list`, which the surfaces pin.
pub const COMMAND_LIST: &str = "command.list";

/// The name of `command.search`, a meta-tool of MCP.
pub const COMMAND_SEARCH: &str = "command.search";

/// The name of `command.describe`, a meta-tool of MCP.
pub const COMMAND_DESCRIBE: &str = "command.describe";

/// The name of `command.provider.list`, which a refusal of a line of a provider names: written
/// here, in a module every build holds, and checked against its declaration under the option
/// `federation`.
pub(crate) const PROVIDER_LIST: &str = "command.provider.list";

/// The name of `job.wait`, which the surfaces pin.
pub const JOB_WAIT: &str = "job.wait";

/// The name of `job.cancel`, which a cancellation of MCP calls.
pub const JOB_CANCEL: &str = "job.cancel";

/// The command that puts back a copy kept, or a whole group of them.
pub const BACKUP_RESTORE: &str = "backup.restore";

/// The command that binds the calling source to a player, which another call of it undoes.
const PLAY_BINDING_SET: &str = "play.binding.set";

/// The name of `event.read`: the command whose answer is a stream.
pub const EVENT_READ: &str = "event.read";

/// The name of `event.list_topics`, which MCP reads for the resources of the topics.
pub const EVENT_LIST_TOPICS: &str = "event.list_topics";

/// The name of `event.subscribe`, which MCP calls for a topic its clients follow.
pub const EVENT_SUBSCRIBE: &str = "event.subscribe";

/// The name of `event.unsubscribe`, which MCP calls once no client follows a topic.
pub const EVENT_UNSUBSCRIBE: &str = "event.unsubscribe";

/// The name of `confirmation.list`, which a surface names to a person who must confirm.
pub const CONFIRMATION_LIST: &str = "confirmation.list";
/// The command by which a person approves a call that waits.
pub const CONFIRMATION_APPROVE: &str = "confirmation.approve";
/// The command by which a person refuses a call that waits.
pub const CONFIRMATION_REJECT: &str = "confirmation.reject";
/// The command that lists the clients approved for the session.
pub const CONFIRMATION_SESSION_LIST: &str = "confirmation.session.list";
/// The command by which a person takes back the approval of a session.
pub const CONFIRMATION_SESSION_REMOVE: &str = "confirmation.session.remove";

pub(crate) use declared::{LocalSourceStatus, page_limit};

#[crate::command_set]
mod declared {
    use core::sync::atomic::AtomicU32;

    use t3dd_base::{PlayerId, TickIndex, TrackId};
    use t3dd_reflect::Reflect;

    use crate::codes;
    use crate::context::{ControlCtx, EditCtx, JobCtx, ObserveCtx, PersistCtx, published};
    use crate::copies::{self, CopyGroup};
    use crate::decl::{Applied, CommandDecl, Effect, HandlerResult, JobStep, Plan, Prepared};
    use crate::envelope::Status;
    use crate::error::{CommandError, built};
    use crate::history::{
        HistoryFailed, OpenDocuments, UndoCall, UndoRequest, selective_blocked, unknown_document,
    };
    use crate::ids::{DocumentId, JobId, StepGroup, StepNumber};
    use crate::persist::{self, FileWrite, StoragePath};
    use crate::play::{PlayerKnown, PlayerTable};
    use crate::put_back::{PutBackRead, PutBackReader, PutBackRefused};
    use crate::registry::Registry;
    use crate::settings::LiveSettings;

    use super::{BACKUP_RESTORE, PLAY_BINDING_SET};

    /// The greatest counter given in arguments or in results (an event, a step, a batch, a
    /// gesture, a subscription): the greatest integer a JSON number holds exactly, the one
    /// limit the schema and the reader know, so that a counter is a JSON number. The one bound
    /// of every such field, `#[reflect(range(0..=COUNTER_MAX))]`.
    pub(crate) const COUNTER_MAX: i64 = t3dd_reflect::EXACT_JSON_INTEGER;

    /// Fixed (format): the longest name given in an argument (a command, the label of a
    /// gesture), `grammar::NAME_MAX_BYTES` in the width of a bound of length; the assertion
    /// makes the cast exact, at compile time.
    pub(crate) const NAME_ARG_MAX_BYTES: u32 = {
        assert!(crate::grammar::NAME_MAX_BYTES <= u32::MAX as usize);
        crate::grammar::NAME_MAX_BYTES as u32
    };

    /// Fixed (format): the greatest number of a track given in an argument, that of a
    /// `TrackId` (16 bits).
    pub(crate) const TRACK_ARG_MAX: u32 = u16::MAX as u32;

    /// Fixed (format): the longest logical path `root:relative` given in an argument, a limit
    /// of the protocol.
    pub(crate) const PATH_ARG_MAX_BYTES: u32 = 4096;

    /// Fixed (format): the longest query of `command.search`, in common words, a limit of the
    /// protocol.
    const QUERY_ARG_MAX_BYTES: u32 = 1024;

    /// Fixed (format): the longest job given in an argument: `<index>v<generation>`, or the
    /// path of a checkpoint (`<token>/<command>/<name>.ckpt`).
    const JOB_ARG_MAX_BYTES: u32 = 256;

    /// Fixed (format): the longest name of a state of a job, `cancelled` and `resumable`
    /// with room.
    const JOB_STATE_ARG_MAX_BYTES: u32 = 16;

    /// Fixed (format): the longest token of a confirmation, the 16 hexadecimal digits of a
    /// token of 64 bits, with room.
    const TOKEN_ARG_MAX_BYTES: u32 = 32;

    /// Fixed (format): the longest session handle of a document, `<index>v<generation>`,
    /// with room.
    const HANDLE_ARG_MAX_BYTES: u32 = 32;

    /// The track named by a number, or the main one.
    pub(crate) fn track_of(track: Option<u32>) -> TrackId {
        track
            .and_then(|track| u16::try_from(track).ok())
            .map_or(TrackId::MAIN, TrackId::from_raw)
    }

    /// Where an entry `command.list` keeps falls.
    enum ListSlot {
        /// Before the cursor asked: skipped.
        BeforeCursor,
        /// Past a page already full: the page ends, its next cursor set.
        PageFull,
        /// On the page.
        OnPage,
    }

    /// Counts one more entry `command.list` keeps, the commands of the host first, then those
    /// inscribed by providers outside it, and says where it falls; past a full page, the next
    /// cursor of the page is the rank before it.
    #[inline]
    fn list_slot(rank: &mut u32, cursor: u32, page: &mut ListResult, limit: u32) -> ListSlot {
        *rank += 1;
        if *rank <= cursor {
            return ListSlot::BeforeCursor;
        }
        if t3dd_base::noise::saturated_u32(page.commands.len()) >= limit {
            page.next_cursor = *rank - 1;
            return ListSlot::PageFull;
        }
        ListSlot::OnPage
    }

    /// The size of a page asked: `default` when 0, at most `max`.
    pub(crate) fn page_limit(asked: u32, default: &AtomicU32, max: &AtomicU32) -> u32 {
        match asked {
            0 => LiveSettings::get(default),
            asked => asked.min(LiveSettings::get(max)),
        }
    }

    /// No argument.
    #[crate::command_args]
    #[reflect(name = "command.no_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct NoArgs {}

    /// No result beyond the status.
    #[crate::command_result]
    #[reflect(name = "command.no_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct NoResult {}

    /// The arguments of `command.list`.
    #[crate::command_args]
    #[reflect(name = "command.list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ListArgs {
        /// Only the commands of this domain.
        pub domain: Option<String>,
        /// Only the commands of this module.
        pub module: Option<String>,
        /// Only the commands of this class of effect.
        pub effect: Option<String>,
        /// Only the commands available now.
        pub available_only: bool,
        /// The rank to start at, from a previous page.
        pub cursor: u32,
        /// The size of the page; `command.list_limit` when 0, at most `command.list_limit_max`.
        pub limit: u32,
    }

    /// One entry of the index.
    #[crate::command_result]
    #[reflect(name = "command.index_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct IndexEntry {
        /// The name.
        #[reflect(trusted)]
        pub name: String,
        /// One line.
        #[reflect(trusted)]
        pub summary: String,
        /// The class of effect.
        #[reflect(trusted)]
        pub effect: String,
        /// When it is applied.
        #[reflect(trusted)]
        pub phase: String,
        /// Its module; empty for the foundation.
        #[reflect(trusted)]
        pub module: String,
        /// Whether it is available now.
        pub available: bool,
        /// Why it is not: the code and the message its call would answer.
        #[reflect(trusted)]
        pub reason: String,
    }

    /// A page of the index.
    #[crate::command_result]
    #[reflect(name = "command.list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ListResult {
        /// The entries.
        pub commands: Vec<IndexEntry>,
        /// The cursor of the next page; 0 at the end.
        pub next_cursor: u32,
    }

    /// List the commands, a page of the index: name, summary, class, phase, module, availability.
    #[command(
        name = "command.list",
        effect = observe,
        phase = immediate,
        example(args = "{\"domain\":\"job\"}"),
        idempotent,
    )]
    fn command_list(args: &ListArgs, out: &mut ListResult, ctx: &ObserveCtx<'_>) -> HandlerResult {
        let registry = ctx.registry();
        let limit = page_limit(
            args.limit,
            &registry.live.list_limit,
            &registry.live.list_limit_max,
        );
        // The greying reads the availability the gate reads: the same function, the same code,
        // the same reason. The filter asks whether, nothing built; the reason is built for a
        // line kept that says it.
        let available = |decl: &CommandDecl, id: crate::decl::CommandId| {
            registry.refusal_of(id, decl).is_none()
                && decl
                    .available
                    .is_none_or(|available| available(ctx).is_ok())
        };
        let unavailable = |decl: &CommandDecl, id: crate::decl::CommandId| {
            registry
                .refusal_of(id, decl)
                .map(|refusal| refusal.error(decl))
                .or_else(|| decl.available.and_then(|available| available(ctx).err()))
                .map(|error| format!("{}: {}", error.code().as_str(), error.0))
        };
        let mut page = ListResult::default();
        let mut rank = 0_u32;
        for (id, command) in registry.commands.iter().enumerate() {
            let decl = command.decl;
            let id = crate::decl::CommandId(t3dd_base::noise::saturated_u32(id));
            let module = registry.module_of(id).unwrap_or_default();
            let keep = args
                .domain
                .as_deref()
                .is_none_or(|domain| crate::grammar::domain_of(decl.name) == domain)
                && args.module.as_deref().is_none_or(|wanted| wanted == module)
                && args
                    .effect
                    .as_deref()
                    .is_none_or(|effect| effect == decl.effect().as_str());
            if !keep || (args.available_only && !available(decl, id)) {
                continue;
            }
            match list_slot(&mut rank, args.cursor, &mut page, limit) {
                ListSlot::BeforeCursor => continue,
                ListSlot::PageFull => break,
                ListSlot::OnPage => {}
            }
            let unavailable = if args.available_only {
                None
            } else {
                unavailable(decl, id)
            };
            page.commands.push(IndexEntry {
                name: decl.name.to_owned(),
                summary: if registry.catalog.texts {
                    decl.summary.to_owned()
                } else {
                    String::new()
                },
                effect: decl.effect().as_str().to_owned(),
                phase: decl.phase.as_str().to_owned(),
                module: module.to_owned(),
                available: unavailable.is_none(),
                reason: unavailable.unwrap_or_default(),
            });
        }
        // The commands the providers outside the host inscribed, after those of the host, in
        // the order of their names: of no module, available while inscribed (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md
        // , §3.14.1).
        #[cfg(feature = "federation")]
        if page.next_cursor == 0
            && args.module.as_deref().is_none_or(str::is_empty)
            && let Some(today) = registry.today()
        {
            // Filtered on the borrowed entry: only a command the page keeps is copied.
            for command in today.federated() {
                let keep = args
                    .domain
                    .as_deref()
                    .is_none_or(|domain| crate::grammar::domain_of(command.name()) == domain)
                    && args
                        .effect
                        .as_deref()
                        .is_none_or(|wanted| wanted == command.effect().as_str());
                if !keep {
                    continue;
                }
                match list_slot(&mut rank, args.cursor, &mut page, limit) {
                    ListSlot::BeforeCursor => continue,
                    ListSlot::PageFull => break,
                    ListSlot::OnPage => {}
                }
                page.commands.push(IndexEntry {
                    name: command.name().to_owned(),
                    summary: if registry.catalog.texts {
                        command.summary().to_owned()
                    } else {
                        String::new()
                    },
                    effect: command.effect().as_str().to_owned(),
                    phase: command.phase().to_owned(),
                    module: String::new(),
                    available: true,
                    reason: String::new(),
                });
            }
        }
        *out = page;
        Ok(Applied::Done)
    }

    /// The arguments of `command.search`.
    #[crate::command_args]
    #[reflect(name = "command.search_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SearchArgs {
        /// What the command does, in common words.
        #[reflect(length(1..=QUERY_ARG_MAX_BYTES))]
        pub query: String,
        /// The hits at most; `command.list_limit` when 0.
        pub limit: u32,
    }

    /// One hit.
    #[crate::command_result]
    #[reflect(name = "command.search_hit", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SearchHit {
        /// The name.
        #[reflect(trusted)]
        pub name: String,
        /// One line.
        #[reflect(trusted)]
        pub summary: String,
        /// Its score.
        pub score: f64,
    }

    /// The hits, best first.
    #[crate::command_result]
    #[reflect(name = "command.search_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SearchResult {
        /// The hits.
        pub hits: Vec<SearchHit>,
    }

    /// Find commands by what they do, in common English words; best first.
    #[command(
        name = "command.search",
        effect = observe,
        phase = immediate,
        example(args = "{\"query\":\"undo the last edit\"}"),
    )]
    fn command_search(
        args: &SearchArgs,
        page: &mut SearchResult,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        let limit = page_limit(
            args.limit,
            &registry.live.list_limit,
            &registry.live.list_limit_max,
        );
        let most = usize::try_from(limit).unwrap_or(usize::MAX);
        // The catalogue of today, once a provider inscribed commands: its index holds them too.
        #[cfg(feature = "federation")]
        if let Some(hits) = registry.search_today(&args.query, most) {
            page.hits = hits
                .into_iter()
                .map(|(name, summary, score)| SearchHit {
                    name,
                    summary,
                    score,
                })
                .collect();
            return Ok(Applied::Done);
        }
        let hits = registry.search.search(&args.query, most);
        for hit in hits {
            if let Some((name, summary)) = registry.hit_of_the_host(hit.rank) {
                page.hits.push(SearchHit {
                    name: name.to_owned(),
                    summary: summary.to_owned(),
                    score: hit.score,
                });
            }
        }
        Ok(Applied::Done)
    }

    /// A name of a command.
    #[crate::command_args]
    #[reflect(name = "command.name_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct NameArgs {
        /// The name.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub name: String,
    }

    /// A text in JSON made by the registry: a description, a catalogue, a script.
    #[crate::command_result]
    #[reflect(name = "command.json_text", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct JsonText {
        /// The JSON.
        #[reflect(trusted)]
        pub json: String,
    }

    /// Describe a command: schemas, details, examples, errors, class, phase, undo.
    #[command(
        name = "command.describe",
        effect = observe,
        phase = immediate,
        example(args = "{\"name\":\"command.list\"}"),
    )]
    fn command_describe(
        args: &NameArgs,
        out: &mut JsonText,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let bytes = ctx.registry().describe(&args.name)?;
        out.json = String::from_utf8_lossy(&bytes).into_owned();
        Ok(Applied::Done)
    }

    /// The form of the catalogue.
    #[crate::command_args]
    #[reflect(name = "command.catalog_format", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub enum CatalogFormat {
        /// The compact index.
        #[default]
        Index,
        /// Every description.
        Full,
    }

    /// The arguments of `command.get_catalog`.
    #[crate::command_args]
    #[reflect(name = "command.catalog_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CatalogArgs {
        /// The form.
        pub format: CatalogFormat,
        /// Only the fingerprint.
        pub fingerprint_only: bool,
    }

    /// The catalogue and what it is.
    #[crate::command_result]
    #[reflect(name = "command.catalog_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CatalogResult {
        /// The fingerprint.
        #[reflect(trusted)]
        pub fingerprint: String,
        /// The level of API.
        pub api_level: u32,
        /// `present` or `absent`.
        #[reflect(trusted)]
        pub texts: String,
        /// The modules present.
        #[reflect(trusted)]
        pub modules: Vec<String>,
        /// The catalogue, JSON; empty when only the fingerprint was asked.
        #[reflect(trusted)]
        pub catalog: String,
    }

    /// Give the catalogue, index or full, with its fingerprint and its level of texts.
    #[command(
        name = "command.get_catalog",
        effect = observe,
        phase = immediate,
        example(args = "{\"format\":\"index\",\"fingerprint_only\":true}"),
    )]
    fn command_get_catalog(
        args: &CatalogArgs,
        page: &mut CatalogResult,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        let catalog = registry.catalog();
        page.fingerprint = catalog.fingerprint.to_string();
        page.api_level = crate::catalog::API_LEVEL;
        page.texts = if catalog.texts { "present" } else { "absent" }.to_owned();
        page.modules = registry.modules().map(str::to_owned).collect();
        if !args.fingerprint_only {
            let bytes = match args.format {
                CatalogFormat::Index => &catalog.index,
                CatalogFormat::Full => &catalog.full,
            };
            page.catalog = String::from_utf8_lossy(bytes).into_owned();
        }
        Ok(Applied::Done)
    }

    /// What `command.status` counts.
    #[crate::command_result]
    #[reflect(name = "command.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct StatusResult {
        /// How many times the catalogue was built: once.
        pub catalog_builds: u64,
        /// Waits of calls left for a later boundary or pass by the budget. The boundary of a
        /// track counts a call once, however many boundaries it waits, its end applied in
        /// slices included. Node S2 counts each wait once, at the end of the first pass that
        /// leaves it, under the reason of that pass; a call that waits again (prepared again,
        /// an end applied in one more slice) counts once more. A global call left by the
        /// boundary of its track, then by node S2, counts once for each.
        pub deferred_by_budget: u64,
        /// Waits of global calls left for a later pass for want of a place for their answers:
        /// each wait counted once, at the end of the first pass that leaves it, under the
        /// reason of that pass. A start still held at the end of a pass waits for a place,
        /// counted here unless node S2 left it by the budget.
        pub deferred_by_room: u64,
        /// Commands that passed the budget alone.
        pub slow_commands: u64,
        /// Calls refused with `busy`.
        pub busy_refusals: u64,
        /// Envelopes waiting in the outbound queue.
        pub outbound: u64,
        /// Confirmations waiting.
        pub confirmations: u64,
        /// The answers local sources never read, let go at their close, or once a source let go
        /// without its close.
        pub local_answers_unread: u64,
        /// The answers to a local source let go because its generation had ended: they came after
        /// its close.
        pub local_answers_late: u64,
        /// The answers to a local source let go because the overflow of its place was full.
        pub local_answers_dropped: u64,
        /// Each local source open, with its counts (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
        pub local_sources: Vec<LocalSourceStatus>,
    }

    /// What `command.status` says of one local source open.
    #[crate::command_result]
    #[reflect(name = "command.local_source_status", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct LocalSourceStatus {
        /// Its number.
        pub source: u32,
        /// Its origin.
        #[reflect(trusted)]
        pub origin: String,
        /// The envelopes its reserve keeps.
        pub reserve_kept: u64,
        /// The calls that took an envelope of their own command.
        pub reserve_hits: u64,
        /// The calls that took none of their command.
        pub reserve_misses: u64,
        /// The envelopes given back and let go.
        pub reserve_dropped: u64,
        /// The places of answers it holds: answers promised, and answers waiting to be read.
        pub answers_in_flight: u64,
        /// The answers that came to it without a place, kept in its overflow.
        pub answers_unplaced: u64,
    }

    /// Count the queues, the deferred and slow commands, the builds of the catalogue.
    #[command(name = "command.status", effect = observe, phase = immediate, example(args = "{}"))]
    fn command_status(
        _args: &NoArgs,
        page: &mut StatusResult,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        use core::sync::atomic::Ordering;
        let registry = ctx.registry();
        let now = registry.clock.now().0;
        page.catalog_builds = registry.catalog_builds();
        page.deferred_by_budget = registry.counters.deferred_by_budget.load(Ordering::Relaxed);
        page.deferred_by_room = registry.counters.deferred_by_room.load(Ordering::Relaxed);
        page.slow_commands = registry.counters.slow_commands.load(Ordering::Relaxed);
        page.busy_refusals = registry.counters.busy_refusals.load(Ordering::Relaxed);
        page.outbound = u64::try_from(registry.outbound.len()).unwrap_or(u64::MAX);
        page.confirmations = u64::try_from(registry.confirmations.count(now)).unwrap_or(u64::MAX);
        page.local_answers_unread = registry
            .counters
            .local_answers_unread
            .load(Ordering::Relaxed);
        page.local_answers_late = registry.counters.local_answers_late.load(Ordering::Relaxed);
        page.local_answers_dropped = registry
            .counters
            .local_answers_dropped
            .load(Ordering::Relaxed);
        page.local_sources = registry.local_source_statuses();
        Ok(Applied::Done)
    }

    /// One time base.
    #[crate::command_result]
    #[reflect(name = "command.time_base_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TimeBaseEntry {
        /// Its name.
        #[reflect(trusted)]
        pub name: String,
        /// The rate of its instants.
        #[reflect(trusted)]
        pub rate: String,
        /// Whether it is a source of time codes.
        pub timecode: bool,
    }

    /// The time bases registered.
    #[crate::command_result]
    #[reflect(name = "command.time_base_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TimeBaseList {
        /// The bases.
        pub bases: Vec<TimeBaseEntry>,
    }

    /// List the time bases registered: sequences, audio clocks, sources of time codes.
    #[command(
        name = "command.time_base.list",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
    )]
    fn command_time_base_list(
        _args: &NoArgs,
        page: &mut TimeBaseList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        for base in registry.time_bases() {
            page.bases.push(TimeBaseEntry {
                name: base.name().0.as_str().to_owned(),
                rate: base.rate().to_string(),
                timecode: base.timecode_format().is_some(),
            });
        }
        Ok(Applied::Done)
    }

    /// What the host says of itself.
    #[crate::command_result]
    #[reflect(name = "session.info_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SessionInfo {
        /// The kind of host.
        #[reflect(trusted)]
        pub host: String,
        /// The name of the project it runs; empty when none was given. A name of a folder that
        /// anyone may choose, not a text of the code.
        #[reflect(untrusted)]
        pub project: String,
        /// Its profile.
        #[reflect(trusted)]
        pub profile: String,
        /// The output of its preparation: `development`, `test` or `production`.
        #[reflect(trusted)]
        pub output: String,
        /// Its capabilities.
        #[reflect(trusted)]
        pub capabilities: Vec<String>,
        /// The level of API.
        pub api_level: u32,
        /// The fingerprint of the catalogue.
        #[reflect(trusted)]
        pub catalog: String,
        /// The generation of the catalogue.
        pub generation: u64,
        /// The conventions of the arguments.
        #[reflect(trusted)]
        pub conventions: Vec<String>,
    }

    /// The conventions of the data of the arguments, as `session.info` gives them.
    const CONVENTIONS: &[&str] = &[
        "lengths in meters",
        "durations in seconds, or milliseconds when the name ends in _ms",
        "angles in degrees",
        "64-bit integers past 2^53 as decimal texts",
    ];

    /// Say what the host is: kind, output, capabilities, level of API, catalogue.
    #[command(name = "session.info", effect = observe, phase = immediate, example(args = "{}"))]
    fn session_info(
        _args: &NoArgs,
        page: &mut SessionInfo,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        let host = registry.host();
        page.host = host.kind.as_str().to_owned();
        registry.project().clone_into(&mut page.project);
        page.profile = host.profile.as_str().to_owned();
        page.output = host.output.as_str().to_owned();
        // The capabilities in force, as node S3 last set them.
        page.capabilities = registry.capabilities().words().map(str::to_owned).collect();
        page.api_level = crate::catalog::API_LEVEL;
        page.catalog = registry.fingerprint().to_string();
        page.generation = registry.generation();
        page.conventions = CONVENTIONS.iter().map(|text| (*text).to_owned()).collect();
        Ok(Applied::Done)
    }

    /// Which record of the calls `session.list_calls` reads.
    #[crate::command_args]
    #[reflect(name = "session.calls_scope", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub enum CallsScope {
        /// The calls applied at the boundary of a track (`track`).
        #[default]
        Track,
        /// The global commands applied by the service lot of the main track, in the order of
        /// its passes.
        Global,
        /// The jobs the source of the caller started at the gate, in the order they started:
        /// each with its job; `track` keeps those of one track.
        Started,
    }

    /// The arguments of `session.list_calls`.
    #[crate::command_args]
    #[reflect(name = "session.calls_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CallsArgs {
        /// The record read: a track's, the global commands', or the starts of the caller's
        /// source.
        pub scope: CallsScope,
        /// The track; the main one when absent, every track for the starts. Refused with the
        /// global record (`scope = global`).
        #[reflect(range(0..=TRACK_ARG_MAX))]
        pub track: Option<u32>,
        /// The calls after this number of the record (`next` of a previous page).
        #[reflect(range(0..=COUNTER_MAX))]
        pub from: Option<u64>,
        /// The size of the page; `command.list_limit` when 0, at most `command.list_limit_max`.
        pub limit: u32,
    }

    /// One applied call.
    #[crate::command_result]
    #[reflect(name = "session.call_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CallEntry {
        /// Its number.
        #[reflect(trusted)]
        pub invocation: String,
        /// The command.
        #[reflect(trusted)]
        pub name: String,
        /// The step.
        pub tick: u64,
        /// Its rank at that step; for a global command, in its pass of the service lot.
        pub rank: u32,
        /// Its status.
        #[reflect(trusted)]
        pub status: String,
        /// For a global command, the number of the pass of the service lot that applied it:
        /// passes may share a step. At the boundary of a track, the last pass begun before it.
        /// 0 for a start.
        #[reflect(range(0..=COUNTER_MAX))]
        pub pass: u64,
        /// For a start (`scope = started`), the job it started; empty otherwise.
        #[reflect(trusted)]
        pub job: String,
        /// Whether it is the end of a job, applied at a boundary or by the service lot: a
        /// continuation of the call that started it, not a call.
        pub job_end: bool,
    }

    /// The calls applied.
    #[crate::command_result]
    #[reflect(name = "session.call_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CallList {
        /// The calls.
        pub calls: Vec<CallEntry>,
        /// The number to read after for the next page: `from` of the next call.
        #[reflect(range(0..=COUNTER_MAX))]
        pub next: u64,
        /// The calls the ring of the record lost before this page could read them.
        #[reflect(range(0..=COUNTER_MAX))]
        pub missed: u64,
    }

    /// List the calls applied on a track, or the global commands, in their total order.
    #[command(
        name = "session.list_calls",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
        example(args = "{\"scope\":\"global\"}"),
    )]
    fn session_list_calls(
        args: &CallsArgs,
        page: &mut CallList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        // The global record belongs to no track: a track given with it would be ignored.
        if args.scope == CallsScope::Global && args.track.is_some() {
            return Err(built(
                codes::INVALID_ARGUMENTS,
                "`track` names the record of a track; remove it to read the global commands (`scope = global`)".to_owned(),
            ));
        }
        let track = track_of(args.track);
        let registry = ctx.registry();
        let limit = page_limit(
            args.limit,
            &registry.live.list_limit,
            &registry.live.list_limit_max,
        );
        // Read in place in the ring of the record, one page: never a copy of the ring.
        let (from, limit) = (
            args.from.unwrap_or(0),
            usize::try_from(limit).unwrap_or(usize::MAX),
        );
        let read = match args.scope {
            CallsScope::Track => registry.calls_page(track, from, limit),
            CallsScope::Global => registry.global_calls_page(from, limit),
            CallsScope::Started => {
                let source = ctx.site.source.as_deref().ok_or_else(|| {
                    built(
                        codes::UNAVAILABLE,
                        "the starts are read from the caller's own source".to_owned(),
                    )
                })?;
                list_starts(
                    registry,
                    source,
                    args.track.map(|_| track),
                    (from, limit),
                    page,
                );
                return Ok(Applied::Done);
            }
        };
        page.next = read.next;
        page.missed = read.missed;
        for call in read.calls {
            page.calls.push(CallEntry {
                invocation: call.invocation().to_string(),
                name: registry
                    .command_name(crate::decl::CommandId(call.command))
                    .map_or_else(String::new, str::to_owned),
                tick: call.tick,
                rank: call.rank,
                pass: call.pass,
                // The record keeps the status by its rank in `Status`.
                status: [Status::Done, Status::Unchanged, Status::Failed]
                    .get(usize::from(call.status))
                    .map_or(Status::Pending, |status| *status)
                    .as_str()
                    .to_owned(),
                job: String::new(),
                job_end: call.job_end,
            });
        }
        Ok(Applied::Done)
    }

    /// The starts of `source` after the number `from` of its ring, at most `limit`, of `track`
    /// when given, read in place into `page`: each `pending`, its state at its start (`job.status`
    /// says it now), with its job.
    fn list_starts(
        registry: &Registry,
        source: &crate::endpoint::CallSource,
        track: Option<TrackId>,
        (from, limit): (u64, usize),
        page: &mut CallList,
    ) {
        let mut end = crate::record::PageEnd::after(from);
        let read = source.starts.read_after_while(from, |number, start| {
            if page.calls.len() >= limit {
                return end.stop();
            }
            end.read(number);
            if track.is_none_or(|track| track.to_raw() == start.track) {
                page.calls.push(CallEntry {
                    invocation: start.invocation(source.id()).to_string(),
                    name: registry
                        .command_name(crate::decl::CommandId(start.command))
                        .map_or_else(String::new, str::to_owned),
                    tick: start.tick,
                    rank: 0,
                    status: Status::Pending.as_str().to_owned(),
                    pass: 0,
                    job: t3dd_base::RawHandle::from_word(start.job)
                        .map(|raw| crate::ids::JobId::from_raw(raw).to_string())
                        .unwrap_or_default(),
                    job_end: false,
                });
            }
            core::ops::ControlFlow::Continue(())
        });
        (page.next, page.missed) = end.end(&read);
    }

    /// A script, given whole or named by its path, as `script.run` takes it.
    #[crate::command_args]
    #[reflect(name = "script.args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ScriptArgs {
        /// The script, `t3dd.script.v1`; or empty, and `path` names it.
        pub script: String,
        /// A logical path `root:relative` of the script, when `script` is empty: read in a
        /// job, with the class `persist`, as `script.run` reads one.
        #[reflect(length(0..=PATH_ARG_MAX_BYTES), path)]
        pub path: String,
    }

    /// The errors of a script, by line.
    #[crate::command_result]
    #[reflect(name = "script.errors", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ScriptErrors {
        /// One line per error: its number, its code, its message.
        #[reflect(untrusted)]
        pub errors: Vec<String>,
    }

    /// Check a script before running it: names, modules, arguments, by line.
    #[command(
        name = "script.validate",
        effect = observe,
        phase = immediate,
        example(args = "{\"script\":\"\"}"),
        checked_by = crate::scripts::check_validate,
    )]
    fn script_validate(
        args: &ScriptArgs,
        out: &mut ScriptErrors,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let read;
        let text = if args.script.is_empty() {
            if args.path.is_empty() {
                return Err(built(
                    codes::INVALID_ARGUMENTS,
                    "script.validate takes a script or a path".to_owned(),
                ));
            }
            let path = crate::scripts::script_path(&args.path)?;
            // On the caller's thread there are no files: the call goes on as a job, which
            // reads the script.
            read = crate::scripts::read_script(ctx.site.files()?, &path)?;
            read.as_str()
        } else {
            args.script.as_str()
        };
        let script = crate::record::Script::parse(text)?;
        let errors = ctx.registry().validate_script(&script);
        out.errors = errors
            .into_iter()
            .map(|(line, error)| format!("{line}: {error}"))
            .collect();
        Ok(Applied::Done)
    }

    /// A job.
    #[crate::command_args]
    #[reflect(name = "job.args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct JobArgs {
        /// The job, `<index>v<generation>`, or a checkpoint `<command>/<file>` to resume.
        #[reflect(length(1..=JOB_ARG_MAX_BYTES))]
        pub id: String,
        /// How long to wait, in milliseconds, at most `job.wait_max_ms`.
        pub wait_ms: u32,
    }

    /// What a job is.
    #[crate::command_result]
    #[reflect(name = "job.report", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct JobReport {
        /// The job.
        #[reflect(trusted)]
        pub id: String,
        /// Its command.
        #[reflect(trusted)]
        pub command: String,
        /// `running`, `paused`, `finished`, `failed`, `cancelled`.
        #[reflect(trusted)]
        pub state: String,
        /// Its progress, in thousandths.
        pub progress_permille: u32,
        /// Its stage.
        pub stage: u32,
        /// The code of its error, when failed.
        #[reflect(trusted)]
        pub error: String,
        /// Its final envelope, JSON, when over; empty while it is on its way: wait for it.
        #[reflect(untrusted)]
        pub result: String,
        /// For `job.cancel`: whether the job stopped (`false`: it had ended, or its end
        /// was already posted).
        pub stopped: bool,
        /// For a replay of `script.run` paused on a line that waits for a person: the token of
        /// that request, hexadecimal (`confirmation.list`); empty otherwise.
        #[reflect(trusted)]
        pub waits_for_person: String,
    }

    /// The job the arguments `args` of a command on a job name.
    pub(crate) fn job_named(args: &dyn Reflect) -> Option<JobId> {
        JobId::parse(&t3dd_reflect::value_as::<JobArgs>(args)?.id).ok()
    }

    fn job_id(text: &str) -> Result<JobId, CommandError> {
        JobId::parse(text).map_err(|_| crate::jobs::unknown_job())
    }

    /// Read the state, the progress and, once over, the result of a job.
    #[command(
        name = "job.status",
        effect = observe,
        phase = immediate,
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn job_status(args: &JobArgs, out: &mut JobReport, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
        let id = job_id(&args.id)?;
        let registry = ctx.registry();
        registry.job_info(id).ok_or_else(crate::jobs::unknown_job)?;
        *out = registry.job_report(id);
        Ok(Applied::Done)
    }

    /// Wait a bounded time for a job; answers running with its progress, never blocks.
    #[command(
        name = "job.wait",
        effect = observe,
        phase = immediate,
        example(args = "{\"id\":\"0v1\",\"wait_ms\":500}"),
    )]
    fn job_wait(args: &JobArgs, out: &mut JobReport, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
        let id = job_id(&args.id)?;
        let registry = ctx.site.registry;
        let info = registry.job_info(id).ok_or_else(crate::jobs::unknown_job)?;
        // Over, its result may still be on its way: a report never says the end without it.
        let kept = info.state.is_over() && registry.has_job_outcome(id);
        *out = registry.job_report(id);
        if !kept
            && let (Some(deadline), Some(source)) = (
                registry.wait_deadline(args.wait_ms),
                ctx.site.source.as_deref_mut(),
            )
        {
            // One answer, under this call's invocation: the report once the job ends or at the
            // deadline.
            let invocation = ctx.site.invocation;
            let on = crate::jobs::WaitOn::Job {
                job: id,
                report: true,
            };
            if !registry.register_wait(source, invocation, deadline, on) {
                return Err(registry.busy(ctx.site.track));
            }
            return Ok(Applied::Pending);
        }
        Ok(Applied::Done)
    }

    /// Stop a job; says whether it stopped or had already ended.
    #[command(
        name = "job.cancel",
        effect = control,
        undone_by = result,
        phase = immediate,
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn job_cancel(args: &JobArgs, out: &mut JobReport, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        let id = job_id(&args.id)?;
        let registry = ctx.registry();
        let stopped = registry.cancel_job(id)?;
        *out = JobReport {
            stopped,
            ..registry.job_report(id)
        };
        Ok(if stopped {
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }
    /// What `job.cancel` would change.
    #[plan]
    fn job_cancel_plan(args: &JobArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Pause a resumable job: it keeps its progress.
    #[command(
        name = "job.pause",
        effect = control,
        phase = immediate,
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn job_pause(args: &JobArgs, out: &mut JobReport, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        let id = job_id(&args.id)?;
        let registry = ctx.registry();
        registry.pause_job(id)?;
        *out = registry.job_report(id);
        Ok(Applied::Done)
    }
    /// What `job.pause` would change.
    #[plan]
    fn job_pause_plan(args: &JobArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Resume a paused job, or a job from its checkpoint after a relaunch.
    #[command(
        name = "job.resume",
        effect = control,
        phase = immediate,
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn job_resume(args: &JobArgs, out: &mut JobReport, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        let text = &args.id;
        let crate::context::CallSite {
            registry,
            source,
            spawned,
            files,
            ..
        } = &mut ctx.site;
        let registry = *registry;
        if let Ok(id) = JobId::parse(text) {
            registry.resume_job(id)?;
            *out = registry.job_report(id);
            return Ok(Applied::Done);
        }
        // `<token>/<command>/<name>.ckpt`, refused before any file otherwise; the command it
        // names with it.
        let (path, asked) = registry.checkpoint_asked(text)?;
        // The job resumed is the caller's (its origin, its author, its scopes) under an
        // invocation of its own, drawn on the caller's thread before the files are reached and
        // kept when this call goes on as a job: the job of this call becomes the job resumed,
        // on the band of its command from its first step, and its end answers the caller.
        // Where the resume stands lives in the case lent by whoever runs this call (the job's
        // own envelope, in a job), never here: a panic leaves it there, for the end of the job
        // to give back. Without a case lent (a batch, a boundary: no source and no files
        // there), the call is refused `no_source` before anything is taken.
        let case = spawned.as_deref_mut().ok_or_else(no_source)?;
        let caller = match case {
            Some(caller) => caller,
            None => {
                let source = source.as_deref_mut().ok_or_else(no_source)?;
                let (origin, author, grants) = (source.origin, source.author, source.grants);
                case.insert(crate::envelope::SpawnedCall {
                    invocation: registry.job_invocation(Some(source)),
                    origin,
                    author,
                    grants,
                    asked,
                    resume: crate::envelope::ResumeStep::Start,
                    marked: None,
                    giving_back: None,
                })
            }
        };
        let mut files = crate::context::storage_calls(registry, files.as_deref_mut())?;
        registry.resume_checkpoint(&mut files, path, caller)?;
        Ok(Applied::Pending)
    }
    /// What `job.resume` would change.
    #[plan]
    fn job_resume_plan(args: &JobArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// The arguments of `job.list`.
    #[crate::command_args]
    #[reflect(name = "job.list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct JobListArgs {
        /// The checkpoints found on the disk instead of the jobs of the process.
        pub resumable: bool,
        /// Only the jobs in this state (`running`, `paused`, `finishing`, `finished`,
        /// `failed`, `cancelled`; for checkpoints, `resumable` or `stale`).
        #[reflect(length(1..=JOB_STATE_ARG_MAX_BYTES))]
        pub state: Option<String>,
        /// The rank to start at, from a previous page.
        pub cursor: u32,
    }

    /// The jobs, or the checkpoints.
    #[crate::command_result]
    #[reflect(name = "job.list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct JobList {
        /// One line per job or checkpoint; a page of at most `command.list_limit`.
        pub jobs: Vec<JobReport>,
        /// The cursor of the next page; 0 at the end.
        pub next_cursor: u32,
    }

    /// List the jobs of the process, by state and page; or the checkpoints found on the disk.
    #[command(
        name = "job.list",
        effect = observe,
        phase = immediate,
        example(args = "{\"resumable\":true}"),
    )]
    fn job_list(args: &JobListArgs, page: &mut JobList, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
        let resumable = args.resumable;
        let registry = ctx.site.registry;
        // The files first: on a thread of a frame, the call goes on as a job.
        let checkpoints = if resumable {
            registry.checkpoints(&mut ctx.site().files()?)?
        } else {
            Vec::new()
        };
        let reports = registry
            .jobs
            .listed()
            .filter(|_| !resumable)
            .map(|id| registry.job_report(id))
            .chain(checkpoints.into_iter().map(|checkpoint| {
                JobReport {
                    id: checkpoint.path.relative.clone(),
                    command: checkpoint.command,
                    state: if checkpoint.stale {
                        "stale"
                    } else {
                        "resumable"
                    }
                    .to_owned(),
                    stage: checkpoint.stage,
                    ..JobReport::default()
                }
            }))
            .filter(|report| {
                args.state
                    .as_deref()
                    .is_none_or(|state| report.state == state)
            });
        let limit = usize::try_from(LiveSettings::get(&registry.live.list_limit)).unwrap_or(0);
        let start = usize::try_from(args.cursor).unwrap_or(usize::MAX);
        for (rank, report) in reports.enumerate().skip(start) {
            if page.jobs.len() >= limit {
                page.next_cursor = t3dd_base::noise::saturated_u32(rank);
                break;
            }
            page.jobs.push(report);
        }
        Ok(Applied::Done)
    }

    /// One topic.
    #[crate::command_result]
    #[reflect(name = "event.topic_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicEntry {
        /// Its name.
        #[reflect(trusted)]
        pub name: String,
        /// One line.
        #[reflect(trusted)]
        pub summary: String,
        /// Its subscribers.
        pub subscribers: u32,
    }

    /// The topics.
    #[crate::command_result]
    #[reflect(name = "event.topic_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicList {
        /// The topics.
        pub topics: Vec<TopicEntry>,
    }

    /// List the topics of events, their payloads and their subscribers.
    #[command(
        name = "event.list_topics",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
    )]
    fn event_list_topics(
        _args: &NoArgs,
        page: &mut TopicList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        for (decl, subscribers) in ctx.registry().topic_decls() {
            page.topics.push(TopicEntry {
                name: decl.name.to_owned(),
                summary: decl.summary.to_owned(),
                subscribers,
            });
        }
        Ok(Applied::Done)
    }

    /// The arguments of `event.read`, `event.subscribe`, `event.unsubscribe`.
    #[crate::command_args]
    #[reflect(name = "event.args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct EventArgs {
        /// The topics.
        pub topics: Vec<String>,
        /// The number to read after.
        #[reflect(range(0..=COUNTER_MAX))]
        pub after: u64,
        /// The events at most; `event.read_limit` when 0.
        pub limit: u32,
        /// Read a subscription of this connection from where it read last, instead of
        /// `topics` after `after`.
        #[reflect(range(0..=COUNTER_MAX))]
        pub subscription: Option<u64>,
        /// How long to wait for an event, in milliseconds, at most `event.read_wait_max_ms`.
        pub wait_ms: u32,
        /// Read the `limit` newest events `topics` keep, in their order, instead of those
        /// after `after`; `last` is then the number of the newest. `after` and `wait_ms` are
        /// not read: it never waits. Refused with `subscription`.
        pub newest: bool,
    }

    /// One event.
    #[crate::command_result]
    #[reflect(name = "event.entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct EventEntry {
        /// Its global number.
        pub seq: u64,
        /// Its topic.
        #[reflect(trusted)]
        pub topic: String,
        /// Its track.
        pub track: u32,
        /// Its step.
        pub tick: u64,
        /// Its payload, as words.
        pub payload: Vec<u64>,
    }

    /// What a read found.
    #[crate::command_result]
    #[reflect(name = "event.page", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct EventPage {
        /// The events.
        pub events: Vec<EventEntry>,
        /// The number to read after next time.
        #[reflect(range(0..=COUNTER_MAX))]
        pub last: u64,
        /// One line per gap: `<topic>: <events lost>`, the name of the topic first, then
        /// `": "`. Read by the MCP server to know which topic a gap is of: change it with that
        /// reader.
        #[reflect(trusted)]
        pub gaps: Vec<String>,
    }

    /// The topics `names` name, each once, in the order of their first name: a topic named
    /// twice is checked and counted once.
    fn topics_of(
        registry: &Registry,
        names: &[String],
    ) -> Result<Vec<crate::events::TopicId>, CommandError> {
        let mut topics = Vec::with_capacity(names.len());
        for name in names {
            let topic = registry
                .topic(name)
                .ok_or_else(|| built(codes::NOT_FOUND, format!("no topic {name}")))?;
            // A few topics a call: a look along them costs less than a set.
            if !topics.contains(&topic) {
                topics.push(topic);
            }
        }
        Ok(topics)
    }

    /// Read the events of topics after a number; gaps are said, never silent.
    #[command(
        name = "event.read",
        effect = observe,
        phase = immediate,
        example(args = "{\"topics\":[\"job.finished\"]}"),
    )]
    fn event_read(
        args: &EventArgs,
        out: &mut EventPage,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.site.registry;
        let limit = usize::try_from(page_limit(
            args.limit,
            &registry.live.event_read_limit,
            &registry.live.event_read_limit_max,
        ))
        .unwrap_or(usize::MAX);
        if args.newest {
            // A subscription reads from where it read: it has no newest of its own.
            if args.subscription.is_some() {
                return Err(built(
                    codes::INVALID_ARGUMENTS,
                    "newest reads topics, never a subscription".to_owned(),
                ));
            }
            let topics = topics_of(registry, &args.topics)?;
            *out = event_page(registry, registry.read_newest(&topics, limit));
            return Ok(Applied::Done);
        }
        if let Some(subscription) = args.subscription {
            let source = ctx.site.source.as_deref().ok_or_else(no_source)?;
            let read = registry.read_subscription(
                source.id(),
                crate::events::SubscriptionId(subscription),
                limit,
            )?;
            *out = event_page(registry, read);
            return Ok(Applied::Done);
        }
        let topics = topics_of(registry, &args.topics)?;
        let read = registry.read_events(&topics, args.after, limit);
        // Nothing yet: a bounded wait (`event.read_wait_max_ms`), answered by the endpoint as
        // soon as an event comes, never a blocked thread.
        if read.events.is_empty()
            && read.gaps.is_empty()
            && let Some(deadline) = registry.event_wait_deadline(args.wait_ms)
            && let Some(source) = ctx.site.source.as_deref_mut()
        {
            let invocation = ctx.site.invocation;
            let on = crate::jobs::WaitOn::Events {
                topics,
                after: args.after,
                limit,
                looked: args.after.max(read.level),
            };
            if !registry.register_wait(source, invocation, deadline, on) {
                return Err(registry.busy(ctx.site.track));
            }
            return Ok(Applied::Pending);
        }
        *out = event_page(registry, read);
        Ok(Applied::Done)
    }

    /// A page of events, as `event.read` answers it.
    pub(crate) fn event_page(registry: &Registry, read: crate::events::EventsRead) -> EventPage {
        let name = |topic: u16| {
            registry
                .events
                .topics
                .get(usize::from(topic))
                .map_or("", |topic| topic.decl.name)
        };
        EventPage {
            last: read.last,
            events: read
                .events
                .into_iter()
                .map(|record| EventEntry {
                    seq: record.seq,
                    topic: name(record.topic).to_owned(),
                    track: u32::from(record.track),
                    tick: record.tick,
                    payload: record.payload.to_vec(),
                })
                .collect(),
            gaps: read
                .gaps
                .iter()
                .map(|(topic, lost)| format!("{}: {lost}", name(*topic)))
                .collect(),
        }
    }

    /// The refusal of a call that needs its connection and has none (a batch, a script, a
    /// system).
    fn no_source() -> CommandError {
        built(
            codes::UNAVAILABLE,
            "this command is bound to its connection; a batch, a script or a system has none"
                .to_owned(),
        )
    }

    /// A subscription.
    #[crate::command_result]
    #[reflect(name = "event.subscription", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SubscriptionResult {
        /// Its number, for `event.read` and `event.unsubscribe`.
        #[reflect(range(0..=COUNTER_MAX))]
        pub subscription: u64,
    }

    /// The arguments of `event.unsubscribe`.
    #[crate::command_args]
    #[reflect(name = "event.unsubscribe_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct UnsubscribeArgs {
        /// The subscription.
        #[reflect(range(0..=COUNTER_MAX))]
        pub subscription: u64,
    }

    /// Subscribe this connection to topics: their events are kept for its reading.
    ///
    /// Of the class `observe`: the subscription changes nothing of the game nor of the project,
    /// and is this connection's alone. It lasts until `event.unsubscribe` or the end of the
    /// connection, whichever comes first; what it keeps is bounded by `event.max_subscriptions`
    /// a topic, `event.max_source_subscriptions` a connection, and `event.ring_capacity`. It names
    /// one topic at least.
    #[command(
        name = "event.subscribe",
        effect = observe,
        connection_state,
        phase = immediate,
        example(args = "{\"topics\":[\"job.finished\"]}"),
    )]
    fn event_subscribe(
        args: &EventArgs,
        out: &mut SubscriptionResult,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.site.registry;
        some_topic(args)?;
        // Bound to its connection, which gives it back at its end.
        let source = ctx.site.source.as_deref_mut().ok_or_else(no_source)?;
        // The bound of a connection: at most `event.max_subscriptions`, checked by `event.*`; at
        // equality, one connection alone may take every place of a topic. Checked before the
        // topics are resolved, so a refusal costs one atomic read.
        let most = LiveSettings::get(&registry.live.event_max_source_subscriptions);
        if source.subscriptions.len() >= usize::try_from(most).unwrap_or(usize::MAX) {
            // One the host ended itself (`Registry::unsubscribe`) no longer counts.
            registry.keep_subscribed(&mut source.subscriptions);
        }
        let held = u64::try_from(source.subscriptions.len()).unwrap_or(u64::MAX);
        if held >= u64::from(most) {
            return Err(CommandError::new(
                codes::LIMIT_EXCEEDED,
                t3dd_base::message!("this connection holds {held} subscriptions; {setting} allows {most}", held = held, setting = "event.max_source_subscriptions", most = most; hint_command = "event.unsubscribe"),
            ));
        }
        let topics = topics_of(registry, &args.topics)?;
        let life = std::sync::Arc::clone(source.life.get_or_insert_default());
        let subscription = registry
            .subscribe_as(source.id(), Some(&life), &topics)
            .inspect_err(|_| {
                #[cfg(test)]
                crate::boundary::test_pause(&crate::boundary::AFTER_SUBSCRIPTION_REFUSED);
            })
            .map_err(|refusal| match refusal {
                crate::events::SubscribeRefusal::NoRing { capacity } => built(
                    codes::UNAVAILABLE,
                    crate::settings::out_of_range_text(
                        "event.ring_capacity",
                        capacity,
                        crate::settings::bounds::EVENT_RING_CAPACITY_LEAST,
                        crate::settings::bounds::EVENT_RING_CAPACITY_MOST,
                    ),
                ),
                crate::events::SubscribeRefusal::Full { topic, max } => {
                    topic_full(registry, topic, max)
                }
                crate::events::SubscribeRefusal::Unknown => crate::gate::internal(),
            })?;
        source.subscriptions.push(subscription);
        out.subscription = subscription.0;
        Ok(Applied::Done)
    }

    /// The refusal of a subscription to `topic`, found with `most` subscriptions already, the most
    /// the setting `event.max_subscriptions` allowed then: the topic, the setting and its value in
    /// the text and in the details, as the bound of a connection gives them, so that a surface
    /// names what refused (MCP, `-32602`). Built on the refusal only, off the frame.
    fn topic_full(registry: &Registry, topic: crate::events::TopicId, most: u32) -> CommandError {
        let Some((decl, _)) = registry.topic_decl(topic) else {
            return crate::gate::internal();
        };
        let setting = "event.max_subscriptions";
        CommandError::built(
            codes::LIMIT_EXCEEDED,
            &crate::error::BUILT,
            format!(
                "the topic {} holds {most} subscriptions, the most {setting} allows",
                decl.name
            ),
            vec![
                ("setting", t3dd_base::BuiltDetail::Text(setting.to_owned())),
                ("most", t3dd_base::BuiltDetail::Unsigned(u64::from(most))),
                ("topic", t3dd_base::BuiltDetail::Text(decl.name.to_owned())),
            ],
        )
    }

    /// What `event.subscribe` would change. The plan refuses a subscription of no topic, as the
    /// call does. It reads no bound: `event.max_source_subscriptions` counts the subscriptions of
    /// the connection, which a dry run does not lend its plan; `event.max_subscriptions`, the
    /// places of a topic, needs no connection, but is checked when the call subscribes: its
    /// value read first, then the count of each topic compared to it under the lock of the
    /// subscriptions, where a place counted is a place taken.
    #[plan]
    fn event_subscribe_plan(args: &EventArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        some_topic(args)?;
        plan_by_name(args)
    }

    /// The refusal of a subscription that names no topic: it would take the place of no topic,
    /// so no bound of a topic would count it. The call and its dry run refuse it alike.
    fn some_topic(args: &EventArgs) -> Result<(), CommandError> {
        if args.topics.is_empty() {
            return Err(built(
                codes::INVALID_ARGUMENTS,
                "a subscription names one topic at least".to_owned(),
            ));
        }
        Ok(())
    }

    /// End a subscription of this connection to topics.
    ///
    /// Of the class `observe`, as `event.subscribe`: the number of another connection's
    /// subscription is refused as an unknown one. It ends only a state its connection opened:
    /// never destructive, as no observation is.
    #[command(
        name = "event.unsubscribe",
        effect = observe,
        connection_state,
        idempotent,
        phase = immediate,
        example(args = "{\"subscription\":1}"),
    )]
    fn event_unsubscribe(
        args: &UnsubscribeArgs,
        _out: &mut NoResult,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.site.registry;
        let id = crate::events::SubscriptionId(args.subscription);
        let source = ctx.site.source.as_deref_mut().ok_or_else(no_source)?;
        // The table of the registry refuses another connection's number.
        registry.unsubscribe(source.id(), id)?;
        source.subscriptions.retain(|kept| *kept != id);
        Ok(Applied::Done)
    }
    /// What `event.unsubscribe` would change.
    #[plan]
    fn event_unsubscribe_plan(
        args: &UnsubscribeArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// A token of confirmation.
    #[crate::command_args]
    #[reflect(name = "confirmation.token_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TokenArgs {
        /// The token, hexadecimal.
        #[reflect(length(1..=TOKEN_ARG_MAX_BYTES))]
        pub token: String,
    }

    /// A confirmation to approve.
    #[crate::command_args]
    #[reflect(name = "confirmation.approve_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ApproveArgs {
        /// The token, hexadecimal.
        #[reflect(length(1..=TOKEN_ARG_MAX_BYTES))]
        pub token: String,
        /// Whether the calls of the same client that come after wait for no person until the host
        /// stops: its classes `control`, `edit` and `persist`, in the project. Refused for a
        /// call that asks a person each time.
        pub session: bool,
        /// The work not saved the person was told of (`work` of `confirmation.list`). When the call
        /// would lose another, nothing is approved: `command.conflict`, and she is asked again.
        /// Without it, the work when the call was made.
        #[reflect(range(0..=COUNTER_MAX))]
        pub work: Option<u64>,
    }

    /// The accords given for the session.
    #[crate::command_result]
    #[reflect(name = "confirmation.session_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct AccordList {
        /// The clients that have one.
        pub sessions: Vec<AccordEntry>,
    }

    /// The accord a client has for the session.
    #[crate::command_result]
    #[reflect(name = "confirmation.session_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct AccordEntry {
        /// Its number, for `confirmation.session.remove`.
        pub number: u32,
        /// The name the client gives itself.
        #[reflect(untrusted)]
        pub client: String,
    }

    /// The accord to take back; every one without a number.
    #[crate::command_args]
    #[reflect(name = "confirmation.session_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct AccordArgs {
        /// Its number, as `confirmation.session.list` gives it.
        pub number: Option<u32>,
    }

    /// The confirmations waiting.
    #[crate::command_result]
    #[reflect(name = "confirmation.list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ConfirmationList {
        /// The calls waiting.
        pub confirmations: Vec<ConfirmationEntry>,
    }

    /// A call waiting for a person.
    #[crate::command_result]
    #[reflect(name = "confirmation.entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ConfirmationEntry {
        /// Its token, hexadecimal.
        #[reflect(trusted)]
        pub token: String,
        /// Its command.
        #[reflect(trusted)]
        pub command: String,
        /// What it would do.
        #[reflect(untrusted)]
        pub plan: String,
        /// The job of the replay of `script.run` whose line made the call; empty for a call of
        /// another source.
        #[reflect(trusted)]
        pub job: String,
        /// The line of that script that waits for the person, from 1; 0 for a call of another
        /// source, or while the step of its replay that made the request has not ended (`job`
        /// is given already).
        pub line: u32,
        /// The name the client that calls gives itself; empty when it gave none.
        #[reflect(untrusted)]
        pub client: String,
        /// The arguments of the call, as JSON.
        #[reflect(untrusted)]
        pub args: String,
        /// Whether an accord for the session would cover it (`session` of
        /// `confirmation.approve`).
        pub session: bool,
        /// The state of the work not saved the call would lose now, a number that changes with it;
        /// 0 when it loses none.
        #[reflect(range(0..=COUNTER_MAX))]
        pub work: u64,
    }

    /// List the confirmations that wait for a person.
    #[command(
        name = "confirmation.list",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
    )]
    fn confirmation_list(
        _args: &NoArgs,
        out: &mut ConfirmationList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        out.confirmations = registry
            .confirmations
            .waiting(registry.clock.now().0)
            .into_iter()
            .filter_map(|parked| {
                let replay = registry.replay_request(parked.source, parked.token);
                // A replay whose stop was asked waits for no one: its request is refused.
                if replay.is_some_and(|(job, _)| registry.job_cancel_asked(job)) {
                    return None;
                }
                Some(ConfirmationEntry {
                    token: format!("{:x}", parked.token),
                    command: parked
                        .command
                        .and_then(|id| registry.command_name(id))
                        .map_or_else(String::new, str::to_owned),
                    plan: parked.plan,
                    job: replay.map_or_else(String::new, |(job, _)| job.to_string()),
                    line: replay.map_or(0, |(_, line)| t3dd_base::noise::saturated_u32(line)),
                    client: parked.client,
                    args: match parked.command {
                        Some(id) => registry.args_with_objects(id, parked.args),
                        None => parked.args,
                    },
                    session: parked.coverable,
                    work: match registry.unsaved_work() {
                        Some(work) if parked.forgets_work => work,
                        _ => 0,
                    },
                })
            })
            .collect();
        Ok(Applied::Done)
    }

    fn person_approves(ctx: &ControlCtx<'_>) -> Result<(), CommandError> {
        // A person approves, by the source of the call: no source (a batch, a script, a system)
        // never approves.
        let approve = ctx
            .site
            .source
            .as_deref()
            .is_some_and(|source| source.grants().approve());
        if !approve {
            return Err(crate::gate::not_a_person());
        }
        Ok(())
    }

    fn token_of(ctx: &ControlCtx<'_>, text: &str) -> Result<u64, CommandError> {
        person_approves(ctx)?;
        u64::from_str_radix(text, 16)
            .map_err(|_| built(codes::INVALID_ARGUMENTS, format!("not a token: {text}")))
    }

    /// Approve a command that waits for a person; needs the scope approve.
    #[command(
        name = "confirmation.approve",
        effect = control,
        phase = immediate,
        example(args = "{\"token\":\"100000001\"}"),
    )]
    fn confirmation_approve(
        args: &ApproveArgs,
        _out: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let token = token_of(ctx, &args.token)?;
        if args.session {
            ctx.registry().approve_for_session(token)?;
        } else {
            ctx.registry().approve_over(token, args.work)?;
        }
        Ok(Applied::Done)
    }
    /// What `confirmation.approve` would change.
    #[plan]
    fn confirmation_approve_plan(
        args: &ApproveArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Refuse a command that waits for a person; its caller gets cancelled.
    #[command(
        name = "confirmation.reject",
        effect = control,
        undone_by = result,
        phase = immediate,
        example(args = "{\"token\":\"100000001\"}"),
    )]
    fn confirmation_reject(
        args: &TokenArgs,
        _out: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let token = token_of(ctx, &args.token)?;
        let registry = ctx.site.registry;
        // What its caller calls again, read before the request goes.
        let call = registry
            .confirmations
            .waiting(registry.clock.now().0)
            .into_iter()
            .find(|parked| parked.token == token)
            .and_then(|parked| {
                let decl = registry.decl(parked.command?)?;
                Some((decl.name, serde_json::from_str(&parked.args).ok()?))
            });
        registry.reject(token)?;
        if let Some((command, args)) = call {
            ctx.site.warnings.undone_by(command, args);
        }
        Ok(Applied::Done)
    }
    /// What `confirmation.reject` would change.
    #[plan]
    fn confirmation_reject_plan(
        args: &TokenArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// List the clients whose calls a person approved for the session.
    #[command(
        name = "confirmation.session.list",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
    )]
    fn confirmation_session_list(
        _args: &NoArgs,
        out: &mut AccordList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        out.sessions = ctx.registry().accords.list();
        Ok(Applied::Done)
    }

    /// Take back the approval of a session: each change waits for a person again.
    ///
    /// Needs the scope `approve`. Without `number`, every approval of a session ends.
    #[command(
        name = "confirmation.session.remove",
        effect = control,
        phase = immediate,
        example(args = "{}"),
    )]
    fn confirmation_session_remove(
        args: &AccordArgs,
        _out: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        person_approves(ctx)?;
        let registry = ctx.registry();
        if registry.accords.take_back(args.number) == 0 {
            return Ok(Applied::Unchanged);
        }
        registry.ring_person();
        Ok(Applied::Done)
    }
    /// What `confirmation.session.remove` would change.
    #[plan]
    fn confirmation_session_remove_plan(
        args: &AccordArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// The arguments of `history.*`.
    #[crate::command_args]
    #[reflect(name = "history.args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryArgs {
        /// The document, by its session handle.
        #[reflect(length(1..=HANDLE_ARG_MAX_BYTES))]
        pub document: String,
        /// A step: with `cascade`, undo down to it; alone, the selective path (blocked).
        #[reflect(range(0..=COUNTER_MAX))]
        pub step: Option<u64>,
        /// Undo every step down to `step`.
        pub cascade: bool,
        /// Undo the steps of this author: blocked until the reading of the patents.
        pub author: Option<String>,
        /// Undo a group in every document: a batch (the `group` its result gave) or a
        /// gesture; its kind is read in the history.
        #[reflect(range(0..=COUNTER_MAX))]
        pub group: Option<u64>,
        /// `history.list`: the `next_cursor` of a previous page, the number of the last step
        /// it read; 0 for the first. A `history.restore` between two pages puts back at the
        /// head steps of smaller numbers, which the next page does not give: to see them,
        /// read the list again from 0.
        #[reflect(range(0..=COUNTER_MAX))]
        pub cursor: u64,
        /// `history.list`: the size of the page; `command.list_limit` when 0, at most
        /// `command.list_limit_max`.
        pub limit: u32,
    }

    /// One step of a history.
    #[crate::command_result]
    #[reflect(name = "history.step_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct StepEntry {
        /// Its number.
        #[reflect(range(0..=COUNTER_MAX))]
        pub step: u64,
        /// The outermost command.
        #[reflect(trusted)]
        pub command: String,
        /// Its revision.
        pub revision: u64,
        /// Its bytes.
        pub bytes: u64,
        /// Whether it is applied (undone otherwise, so redoable).
        pub applied: bool,
    }

    /// The steps of a document, or what an undo did.
    #[crate::command_result]
    #[reflect(name = "history.page", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryPage {
        /// The steps.
        pub steps: Vec<StepEntry>,
        /// The revision after.
        pub revision: u64,
        /// The bytes set aside or put back.
        pub bytes: u64,
        /// `history.list`: the cursor of the next page, the number of the last step of this
        /// one; 0 at the end.
        #[reflect(range(0..=COUNTER_MAX))]
        pub next_cursor: u64,
    }

    fn document_of(text: &str) -> Result<DocumentId, CommandError> {
        DocumentId::parse(text).map_err(|_| unknown_document())
    }

    /// Writes into `page` the steps of the document of `args`, every one or only `wanted`.
    fn history_steps(
        args: &HistoryArgs,
        page: &mut HistoryPage,
        ctx: &mut ObserveCtx<'_>,
        wanted: Option<u64>,
    ) -> Result<(), CommandError> {
        let document = document_of(&args.document)?;
        let registry = ctx.registry();
        let limit = usize::try_from(page_limit(
            args.limit,
            &registry.live.list_limit,
            &registry.live.list_limit_max,
        ))
        .unwrap_or(usize::MAX);
        let steps = ctx
            .site
            .steps
            .as_deref_mut()
            .and_then(|steps| steps.store())
            .ok_or_else(unknown_document)?;
        let (list, applied) = steps.steps(document).ok_or_else(unknown_document)?;
        let entry = |rank: usize, step: &crate::history::Step| StepEntry {
            step: step.number.0,
            command: step.label.to_owned(),
            revision: step.revision.0,
            bytes: u64::try_from(step.entry.bytes()).unwrap_or(u64::MAX),
            applied: rank < applied,
        };
        if let Some(wanted) = wanted {
            if let Some(rank) = list.rank_of(crate::ids::StepNumber(wanted)) {
                page.steps.push(entry(rank, &list[rank]));
            }
            return Ok(());
        }
        // The page starts after its cursor, the number of the last step read: the steps
        // before are neither read nor walked, and a step leaving between two pages makes
        // none skipped.
        let (start, from) = list.after(crate::ids::StepNumber(args.cursor));
        page.steps.extend(
            (start..)
                .zip(from)
                .take(limit)
                .map(|(rank, step)| entry(rank, step)),
        );
        if start.saturating_add(limit) < list.len() {
            page.next_cursor = page.steps.last().map_or(0, |last| last.step);
        }
        Ok(())
    }

    /// List the steps of the history of a document, applied or undone.
    #[command(name = "history.list", effect = observe, example(args = "{\"document\":\"0v1\"}"))]
    fn history_list(
        args: &HistoryArgs,
        out: &mut HistoryPage,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        history_steps(args, out, ctx, None)?;
        Ok(Applied::Done)
    }

    /// Give one step of the history of a document.
    #[command(
        name = "history.get",
        effect = observe,
        example(args = "{\"document\":\"0v1\",\"step\":1}"),
    )]
    fn history_get(
        args: &HistoryArgs,
        out: &mut HistoryPage,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let wanted = args.step.ok_or_else(crate::history::unknown_step)?;
        history_steps(args, out, ctx, Some(wanted))?;
        if out.steps.is_empty() {
            return Err(crate::history::unknown_step());
        }
        Ok(Applied::Done)
    }

    /// What a command of the history does to its document.
    type HistoryAct = fn(
        &mut crate::history::HistoryStore,
        DocumentId,
        &HistoryArgs,
        &mut OpenDocuments,
        UndoCall<'_>,
    ) -> Result<crate::history::HistoryOutcome, Box<HistoryFailed>>;

    fn history_edit(
        args: &HistoryArgs,
        page: &mut HistoryPage,
        ctx: &mut EditCtx<'_>,
        (nothing, back): (t3dd_base::ErrorCode, Option<&'static str>),
        act: HistoryAct,
    ) -> HandlerResult {
        let document = document_of(&args.document)?;
        let tick = ctx.site.tick;
        let mut call = UndoCall::at(tick).until(ctx.site.registry, ctx.site.deadline);
        if matches!(ctx.scope.group, StepGroup::Batch(_)) {
            call = call.in_batch();
        }
        let EditCtx { world, steps, .. } = ctx;
        let store = steps.store().ok_or_else(unknown_document)?;
        let invocation = ctx.scope.invocation;
        let (outcome, changed) =
            crate::context::with_resource_mut::<OpenDocuments, _>(&mut **world, |documents| {
                let outcome = act(store, document, args, documents, call)
                    .map_err(|failed| store.give_up(invocation, failed));
                if outcome.as_ref().is_ok_and(|done| done.unfinished) {
                    store.claim_cut(invocation);
                }
                // The documents it changed, each at its own revision; none while it goes on.
                let changed = match &outcome {
                    Ok(done) if done.unfinished => Vec::new(),
                    Ok(done) => documents.revisions_of(&done.steps),
                    Err(failed) => documents.revisions_of(&failed.changed()),
                };
                (outcome, changed)
            })?;
        ctx.site
            .registry
            .history_changed(ctx.site.track, tick, invocation, &changed);
        let outcome =
            outcome.map_err(|failed| failed.said(&crate::history::STOPPED_BEFORE_ITS_END))?;
        if outcome.unfinished {
            // An entry goes on over several boundaries: the call runs again at the next one,
            // still one step; its result is written by the run that ends it.
            ctx.again();
            return Ok(Applied::Done);
        }
        if let Some(trimmed) = &outcome.trimmed {
            ctx.site
                .registry
                .history_trimmed(ctx.site.track, tick, ctx.scope.invocation, trimmed);
        }
        page.revision = outcome.revision.0;
        page.bytes = outcome.bytes;
        page.steps = outcome
            .steps
            .iter()
            .map(|(_, step)| StepEntry {
                step: step.0,
                ..StepEntry::default()
            })
            .collect();
        if outcome.steps.is_empty() {
            ctx.site.warn(nothing);
            return Ok(Applied::Unchanged);
        }
        if let Some(back) = back {
            ctx.site.undone_by(
                back,
                &HistoryArgs {
                    document: args.document.clone(),
                    ..HistoryArgs::default()
                },
            );
        }
        Ok(Applied::Done)
    }

    fn undo_request(
        args: &HistoryArgs,
        store: &crate::history::HistoryStore,
    ) -> Result<UndoRequest, CommandError> {
        if args.author.is_some() {
            return Err(selective_blocked());
        }
        Ok(match (args.group, args.step, args.cascade) {
            (Some(group), _, _) => UndoRequest::Group(
                store
                    .group_numbered(group)
                    .ok_or_else(crate::history::unknown_step)?,
            ),
            (None, Some(step), true) => UndoRequest::Cascade(StepNumber(step)),
            (None, Some(step), false) => UndoRequest::Selective(StepNumber(step)),
            (None, None, _) => UndoRequest::Last,
        })
    }

    /// Undo the last step of a document, or down to a step with cascade.
    #[command(
        name = "history.undo",
        effect = edit,
        undone_by = "history.redo",
        // A long undo or redo is said by its entry (`UndoEntry::takes_several_boundaries`), which a
        // batch reads before any effect; the command stays a step of a batch for a short one.
        takes_several_boundaries = false,
        example(args = "{\"document\":\"0v1\"}"),
        errors(
            codes::SELECTIVE_UNDO_BLOCKED,
            codes::NOTHING_TO_UNDO,
            codes::UNKNOWN_STEP,
            codes::STEP_FAILED
        ),
    )]
    fn history_undo(
        args: &HistoryArgs,
        out: &mut HistoryPage,
        ctx: &mut EditCtx<'_>,
    ) -> HandlerResult {
        history_edit(
            args,
            out,
            ctx,
            (codes::NOTHING_TO_UNDO, Some("history.redo")),
            |store, document, args, documents, call| {
                let request = undo_request(args, store)?;
                store.undo(document, request, documents, call)
            },
        )
    }
    /// What `history.undo` would change.
    #[plan]
    fn history_undo_plan(args: &HistoryArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Redo the last undone step of a document.
    #[command(
        name = "history.redo",
        effect = edit,
        undone_by = "history.undo",
        takes_several_boundaries = false,
        example(args = "{\"document\":\"0v1\"}"),
        errors(codes::NOTHING_TO_REDO, codes::STEP_FAILED),
    )]
    fn history_redo(
        args: &HistoryArgs,
        out: &mut HistoryPage,
        ctx: &mut EditCtx<'_>,
    ) -> HandlerResult {
        history_edit(
            args,
            out,
            ctx,
            (codes::NOTHING_TO_REDO, Some("history.undo")),
            |store, document, _, documents, call| store.redo(document, documents, call),
        )
    }
    /// What `history.redo` would change.
    #[plan]
    fn history_redo_plan(args: &HistoryArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Set the steps of a document aside; history.restore puts them back.
    #[command(
        name = "history.clear",
        effect = edit,
        undone_by = "history.restore",
        takes_several_boundaries = false,
        example(args = "{\"document\":\"0v1\"}"),
        undo = recoverable,
        errors(codes::NOTHING_TO_CLEAR),
    )]
    fn history_clear(
        args: &HistoryArgs,
        out: &mut HistoryPage,
        ctx: &mut EditCtx<'_>,
    ) -> HandlerResult {
        history_edit(
            args,
            out,
            ctx,
            (codes::NOTHING_TO_CLEAR, Some("history.restore")),
            |store, document, _, _, _| Ok(store.clear(document)?),
        )
    }
    /// What `history.clear` would change.
    #[plan]
    fn history_clear_plan(args: &HistoryArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Put the steps set aside back under the steps done since.
    #[command(
        name = "history.restore",
        effect = edit,
        takes_several_boundaries = false,
        example(args = "{\"document\":\"0v1\"}"),
        errors(codes::NOTHING_TO_RESTORE),
    )]
    fn history_restore(
        args: &HistoryArgs,
        out: &mut HistoryPage,
        ctx: &mut EditCtx<'_>,
    ) -> HandlerResult {
        history_edit(
            args,
            out,
            ctx,
            (codes::NOTHING_TO_RESTORE, None),
            |store, document, _, _, _| Ok(store.restore(document)?),
        )
    }
    /// What `history.restore` would change.
    #[plan]
    fn history_restore_plan(
        args: &HistoryArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// The arguments of `gesture.open` and `gesture.close`.
    #[crate::command_args]
    #[reflect(name = "gesture.args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct GestureArgs {
        /// The label of the gesture (`gesture.open`).
        #[reflect(length(0..=NAME_ARG_MAX_BYTES))]
        pub label: String,
        /// The document (`gesture.open`).
        pub document: Option<String>,
        /// The gesture (`gesture.close`).
        #[reflect(range(0..=COUNTER_MAX))]
        pub id: u64,
    }

    /// The gestures open.
    #[crate::command_result]
    #[reflect(name = "gesture.list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct GestureList {
        /// One line per gesture: its number, its document, its label.
        #[reflect(untrusted)]
        pub gestures: Vec<String>,
        /// The gesture opened.
        pub opened: u64,
    }

    /// Open a gesture: the edits of its source until it closes make one step.
    #[command(name = "gesture.open", effect = control, example(args = "{\"label\":\"drag\"}"))]
    fn gesture_open(
        args: &GestureArgs,
        out: &mut GestureList,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let document = args.document.as_deref().map(document_of).transpose()?;
        let registry = ctx.site.registry;
        let now = registry.clock.now().0;
        let max_open = LiveSettings::get(&registry.live.gesture_max_open);
        // In the name of the caller: its edits join the gesture until it closes.
        let source = ctx.site.invocation.source;
        let gestures = ctx
            .site
            .gestures
            .as_deref_mut()
            .ok_or_else(crate::context::no_world)?;
        let id = gestures
            .open(
                document,
                source,
                std::borrow::Cow::Owned(args.label.clone()),
                (now, max_open),
                true,
                &registry.counters.groups,
            )
            .ok_or_else(|| {
                CommandError::new(
                    codes::LIMIT_EXCEEDED,
                    t3dd_base::message!("too many gestures are open on this track"),
                )
            })?;
        out.opened = id.0;
        Ok(Applied::Done)
    }
    /// What `gesture.open` would change.
    #[plan]
    fn gesture_open_plan(args: &GestureArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Close a gesture.
    #[command(name = "gesture.close", effect = control, example(args = "{\"id\":1}"))]
    fn gesture_close(
        args: &GestureArgs,
        _out: &mut GestureList,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let id = crate::ids::GestureId(args.id);
        let gestures = ctx
            .site
            .gestures
            .as_deref_mut()
            .ok_or_else(crate::context::no_world)?;
        if !gestures.close(id) {
            return Ok(Applied::Unchanged);
        }
        emit_at(
            &ctx.site,
            crate::events::CoreTopic::GestureClosed,
            [id.0, crate::boundary::GESTURE_CLOSED, 0],
        );
        Ok(Applied::Done)
    }
    /// What `gesture.close` would change.
    #[plan]
    fn gesture_close_plan(args: &GestureArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Fixed (format): the words of the payload of the topics a command of the foundation
    /// emits (`gesture.closed`, `play.player.added`, `play.player.removed`).
    const SITE_EVENT_WORDS: usize = 3;

    /// Emits a topic of the core at the track, step and invocation of the call.
    fn emit_at(
        site: &crate::context::CallSite<'_>,
        topic: crate::events::CoreTopic,
        words: [u64; SITE_EVENT_WORDS],
    ) {
        site.registry
            .emit_core(topic, site.track, site.tick, site.invocation, words);
    }

    /// Emits the event of a change of players, made alone (`play.player.add`,
    /// `play.player.remove`) or dated for a group: `play.player.added` or `play.player.removed`
    /// on `track` at `tick` under the invocation of its call; nothing for a change that changed
    /// nothing. The one emission of both paths.
    pub(crate) fn emit_player_change(
        registry: &Registry,
        (track, tick, call): (TrackId, TickIndex, crate::ids::InvocationId),
        outcome: &crate::play::PlayerChangeOutcome,
    ) {
        let topic = match outcome {
            crate::play::PlayerChangeOutcome::Added(_) => crate::events::CoreTopic::PlayerAdded,
            crate::play::PlayerChangeOutcome::Removed(_) => crate::events::CoreTopic::PlayerRemoved,
            crate::play::PlayerChangeOutcome::NotPlaying(_) => return,
        };
        let words: [u64; SITE_EVENT_WORDS] = [
            u64::from(track.to_raw()),
            u64::from(outcome.player().to_raw()),
            0,
        ];
        registry.emit_core(topic, track, tick, call, words);
    }

    /// What a change of players made alone answers: its result names the player, its event is
    /// emitted at the track, step and invocation of the call, and its status follows from
    /// `outcome`, as the boundary answers a change dated for a group (`write_player`).
    fn answer_player_change(
        site: &crate::context::CallSite<'_>,
        outcome: &crate::play::PlayerChangeOutcome,
        out: &mut PlayerList,
    ) -> Applied {
        out.player = outcome.player().to_raw();
        emit_player_change(
            site.registry,
            (site.track, site.tick, site.invocation),
            outcome,
        );
        outcome.applied()
    }

    /// Writes `player` in the result of a call of the commands of the players: what the boundary
    /// that ends a call whose change was dated for a group writes, as the handler writes it.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn write_player(
        result: &mut dyn Reflect,
        player: PlayerId,
    ) -> Result<(), CommandError> {
        let out =
            t3dd_reflect::value_as_mut::<PlayerList>(result).ok_or_else(crate::gate::internal)?;
        out.player = player.to_raw();
        Ok(())
    }

    /// The arguments of `gesture.list`.
    #[crate::command_args]
    #[reflect(name = "gesture.list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct GestureListArgs {
        /// Only the gestures on this document.
        #[reflect(length(1..=HANDLE_ARG_MAX_BYTES))]
        pub document: Option<String>,
        /// The track; the main one when absent.
        #[reflect(range(0..=TRACK_ARG_MAX))]
        pub track: Option<u32>,
    }

    /// List the gestures open on a track: number, document, source, age, command.
    #[command(name = "gesture.list", effect = observe, phase = immediate, example(args = "{}"))]
    fn gesture_list(
        args: &GestureListArgs,
        out: &mut GestureList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        // Read at once, from what node 1 of the track published.
        let document = args.document.as_deref().map(document_of).transpose()?;
        let track = track_of(args.track);
        let registry = ctx.registry();
        let inbound = registry
            .track(track)
            .ok_or_else(|| crate::gate::unknown_track(track))?;
        let now = registry.clock.now().0;
        out.gestures = inbound
            .gestures
            .read()
            .filter(|gesture| document.is_none_or(|wanted| gesture.document == Some(wanted)))
            .map(|gesture| {
                format!(
                    "{} {} {} {}ms {}",
                    gesture.id.0,
                    gesture
                        .document
                        .map_or_else(|| "-".to_owned(), |document| document.to_string()),
                    gesture.source,
                    now.saturating_sub(gesture.opened_ns) / t3dd_base::NS_PER_MS,
                    gesture
                        .command
                        .and_then(|id| registry.decl(id))
                        .map_or("gesture.open", |decl| decl.name),
                )
            })
            .collect();
        Ok(Applied::Done)
    }

    /// A kept copy of a file, or the copies one call kept together.
    #[crate::command_args]
    #[reflect(name = "backup.args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackupArgs {
        /// The path, `root:relative`. With a group, one of its files: it is found sooner.
        #[reflect(length(1..=PATH_ARG_MAX_BYTES), path)]
        pub path: Option<String>,
        /// The copy, 1 for the most recent; 0 for the most recent too. Not with a group.
        pub copy: u32,
        /// The group: every copy one call kept, put back together or not at all.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub group: Option<String>,
    }

    /// The copies to list.
    #[crate::command_args]
    #[reflect(name = "backup.list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackupListArgs {
        /// The path, `root:relative`; every file with a copy when absent.
        #[reflect(length(1..=PATH_ARG_MAX_BYTES), path)]
        pub path: Option<String>,
        /// The group: its copies alone.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub group: Option<String>,
        /// The `next_cursor` of the page before.
        pub cursor: u32,
    }

    /// A kept copy.
    #[crate::command_result]
    #[reflect(name = "backup.copy", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackupCopy {
        /// The file it is a copy of.
        #[reflect(untrusted)]
        pub path: String,
        /// Its rank among the copies of that file, 1 the most recent: `copy` of `backup.restore`.
        pub rank: u32,
        /// Where the copy is.
        #[reflect(untrusted)]
        pub copy: String,
        /// Its date, in milliseconds since 1970 (UTC); none on a storage that keeps no date.
        #[reflect(range(0..=COUNTER_MAX))]
        pub modified_ms: Option<u64>,
        /// Its bytes.
        #[reflect(range(0..=COUNTER_MAX))]
        pub bytes: u64,
        /// The fingerprint of what it holds.
        #[reflect(trusted)]
        pub hash: String,
        /// Why it was kept: `replaced`, `removed`, or `discarded` (given up, written nowhere else).
        #[reflect(trusted)]
        pub origin: String,
        /// The group of the call that kept it; empty for a copy of an older version of the engine.
        #[reflect(trusted)]
        pub group: String,
    }

    /// The kept copies, newest first for each file.
    #[crate::command_result]
    #[reflect(name = "backup.list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackupList {
        /// The copies; a page of at most `command.list_limit`.
        pub copies: Vec<BackupCopy>,
        /// With a group: its files whose copy is gone. It is incomplete then, and not put back.
        #[reflect(untrusted)]
        pub missing: Vec<String>,
        /// The cursor of the next page; 0 at the end.
        pub next_cursor: u32,
    }

    /// The files put back.
    #[crate::command_result]
    #[reflect(name = "backup.restored", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackupRestored {
        /// The copies put back, each in the place of its file.
        #[reflect(untrusted)]
        pub copies: Vec<String>,
        /// The files put back.
        #[reflect(untrusted)]
        pub files: Vec<String>,
        /// Those of them the engine holds and read again: what they say is in force.
        #[reflect(untrusted)]
        pub read_again: Vec<String>,
        /// The entries changed by that reading.
        pub changed: u32,
        /// What a file put back holds and is not in force, each with why.
        pub refused: Vec<PutBackRefused>,
    }

    fn path_of(text: &str) -> Result<StoragePath, CommandError> {
        StoragePath::parse(text).ok_or_else(|| {
            built(
                codes::INVALID_ARGUMENTS,
                format!("not a logical path `root:relative`: {text}"),
            )
        })
    }

    fn group_of(text: &str) -> Result<CopyGroup, CommandError> {
        CopyGroup::parse(text).ok_or_else(|| {
            built(
                codes::INVALID_ARGUMENTS,
                format!("not a group of copies, as `backup.list` gives it: {text}"),
            )
        })
    }

    /// The copies `path` or `group` names, newest first for each file, and the files of the group
    /// whose copy is gone; every copy when none is named.
    fn copies_named(
        storage: &mut persist::StorageReads<'_>,
        path: Option<&str>,
        group: Option<&str>,
    ) -> Result<copies::GroupCopies, CommandError> {
        let path = path.map(path_of).transpose()?;
        if let Some(group) = group {
            return copies::copies_of_group(storage, &group_of(group)?, path.as_ref());
        }
        let files = match path {
            Some(path) => vec![path],
            None => copies::files_with_copies(storage)?,
        };
        let mut found = copies::GroupCopies::default();
        for file in &files {
            found.copies.extend(copies::kept_copies(storage, file)?);
        }
        Ok(found)
    }

    /// List the kept copies of a file, of a group, or of every file, newest first.
    ///
    /// A group holds every copy one call kept: `backup.restore` with that group puts them back
    /// together.
    #[command(
        name = "backup.list",
        effect = observe,
        phase = immediate,
        example(args = "{\"path\":\"project:scenes/a.toml\"}"),
    )]
    fn backup_list(
        args: &BackupListArgs,
        out: &mut BackupList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let limit = LiveSettings::get(&ctx.site.registry.live.list_limit);
        let limit = usize::try_from(limit).unwrap_or(0);
        let start = usize::try_from(args.cursor).unwrap_or(usize::MAX);
        let mut storage = ctx.site().files()?;
        let found = copies_named(&mut storage, args.path.as_deref(), args.group.as_deref())?;
        out.missing = found.missing.iter().map(StoragePath::to_text).collect();
        for (rank, held) in found.copies.into_iter().enumerate().skip(start) {
            if out.copies.len() >= limit {
                out.next_cursor = t3dd_base::noise::saturated_u32(rank);
                break;
            }
            let facts = storage.facts(&held.copy).map_err(persist::io)?;
            let bytes = storage.read(&held.copy).map_err(persist::io)?;
            out.copies.push(BackupCopy {
                path: held.path.to_text(),
                rank: held.rank,
                copy: held.copy.to_text(),
                modified_ms: facts.modified,
                bytes: facts.len,
                hash: t3dd_collections::ContentHash::of(&bytes).to_string(),
                origin: held.origin.as_str().to_owned(),
                group: held
                    .group
                    .map_or_else(String::new, |group| group.to_string()),
            });
        }
        Ok(Applied::Done)
    }

    /// The scopes of `backup.restore`: its class; a file of settings by its path
    /// ([`crate::FilesGuard`]); and a group, whose files are not read here, waits
    /// for a person whoever calls without the scope `admin`.
    fn check_restore(
        registry: &Registry,
        args: &BackupArgs,
        grants: crate::endpoint::Grants,
    ) -> Result<bool, CommandError> {
        let confirm = match args.path.as_deref() {
            Some(path) => crate::write_waits_at(registry, Effect::Persist, path, grants)?,
            None => registry.admit_class(Effect::Persist, grants)?,
        };
        Ok(confirm || (args.group.is_some() && !grants.admin()))
    }

    /// The copies `args` names to put back: one of a file, or a whole group.
    fn copies_to_restore(
        storage: &mut persist::StorageReads<'_>,
        args: &BackupArgs,
    ) -> Result<Vec<copies::KeptCopy>, CommandError> {
        if args.path.is_none() && args.group.is_none() {
            return Err(built(
                codes::INVALID_ARGUMENTS,
                "name the file (`path`) or the group of copies (`group`) to put back".to_owned(),
            ));
        }
        let mut found = copies_named(storage, args.path.as_deref(), args.group.as_deref())?;
        if args.group.is_none() {
            let rank = args.copy.max(1);
            found.copies.retain(|copy| copy.rank == rank);
        }
        if let Some(missing) = found.missing.first() {
            return Err(built(
                codes::UNKNOWN_COPY,
                format!("the copy of {missing} is gone: nothing of its group is put back"),
            ));
        }
        if found.copies.is_empty() {
            return Err(CommandError::new(
                codes::UNKNOWN_COPY,
                t3dd_base::message!("no kept copy of that number or group"; hint_command = "backup.list"),
            ));
        }
        Ok(found.copies)
    }

    /// Put a kept copy back, or every copy of a group, all or none; the versions replaced are kept.
    ///
    /// The answer names, in `way_back`, the group of the versions replaced: this command puts them
    /// back in turn. A group, or a file that holds settings, waits for a person, unless the caller
    /// holds the scope `admin`. A file of settings put back is read again at once, as by
    /// `setting.file.reload`: `refused` says what of it is not in force. A host whose main track is
    /// not open puts the files back and reads none again.
    #[command(
        name = "backup.restore",
        effect = persist,
        undone_by = BACKUP_RESTORE,
        example(args = "{\"path\":\"project:scenes/a.toml\",\"copy\":1}"),
        undo = recoverable,
        phase = background,
        scope = global,
        priority = interactive,
        errors(codes::UNKNOWN_COPY),
        checked_by = check_restore,
        prepared_at_boundary = backup_restore_prepare,
        applied_at_boundary = backup_restore_apply,
    )]
    fn backup_restore(
        args: &BackupArgs,
        out: &mut BackupRestored,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let mut storage = ctx.files();
        let held = copies_to_restore(&mut storage, args)?;
        let mut bytes = Vec::with_capacity(held.len());
        for copy in &held {
            bytes.push(storage.read(&copy.copy).map_err(persist::io)?);
        }
        let files: Vec<FileWrite<'_>> = held
            .iter()
            .zip(&bytes)
            .map(|(copy, bytes)| FileWrite {
                path: &copy.path,
                bytes,
            })
            .collect();
        let written = ctx.replace_files(&files)?;
        out.copies = held.iter().map(|copy| copy.copy.to_text()).collect();
        out.files = held.iter().map(|copy| copy.path.to_text()).collect();
        // Without what its preparation hands on, nothing is read again (`played_here`).
        if !ctx.dry_run()
            && ctx.handed().is_some()
            && let Some(reader) = published::<PutBackReader>(ctx.registry())
        {
            let mut read = PutBackRead::default();
            (reader.read)(&written, &mut read, ctx)?;
            out.says(read);
        }
        Ok(JobStep::Done)
    }

    impl BackupRestored {
        /// Takes in what came of reading the files again.
        fn says(&mut self, read: PutBackRead) {
            self.read_again = read.files;
            self.changed = read.changed;
            self.refused = read.refused;
        }
    }

    /// `backup.restore` as a job alone, without its preparation nor its end applied at node S2.
    static RESTORE_ALONE: CommandDecl = CommandDecl {
        prepare: None,
        apply: None,
        scope: crate::decl::Scope::Track,
        ..*<BackupRestoreCommand as crate::decl::TypedCommand>::DECL
    };

    /// The declaration a call of `decl` runs under on this host. A host that reads no file again,
    /// or whose main track is not open, has no node S2 to wait for: `backup.restore` puts the files
    /// back there all the same, as a job alone.
    pub(crate) fn played_here(
        registry: &Registry,
        decl: &'static CommandDecl,
    ) -> &'static CommandDecl {
        let alone = decl.name == BACKUP_RESTORE
            && (published::<PutBackReader>(registry).is_none()
                || registry.track_open(TrackId::MAIN).is_none());
        if alone { &RESTORE_ALONE } else { decl }
    }

    /// What the reading of the files again needs, taken; nothing on a host that reads none.
    fn backup_restore_prepare(
        args: &BackupArgs,
        _out: &mut BackupRestored,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        let path = args.path.as_deref().map(path_of).transpose()?;
        // A group says its own files: the one named with it only finds it sooner.
        let named = path.as_ref().filter(|_| args.group.is_none());
        match published::<PutBackReader>(ctx.registry()) {
            Some(reader) => (reader.prepare)(named, ctx),
            None => Ok(Prepared::Job(Box::new(()))),
        }
    }

    /// What was read again put in force.
    fn backup_restore_apply(
        _args: &BackupArgs,
        out: &mut BackupRestored,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if let Some(reader) = published::<PutBackReader>(ctx.site().registry()) {
            let mut read = PutBackRead {
                files: core::mem::take(&mut out.read_again),
                changed: out.changed,
                refused: core::mem::take(&mut out.refused),
            };
            (reader.apply)(&mut read, ctx)?;
            out.says(read);
        }
        Ok(JobStep::Done)
    }

    /// What `backup.restore` would change.
    #[plan]
    fn backup_restore_plan(args: &BackupArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_persist(args)
    }

    /// The arguments of `persist.pending.resume`.
    #[crate::command_args]
    #[reflect(name = "persist.pending_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PendingArgs {
        /// The batch; every one when absent.
        pub batch: Option<String>,
        /// Keep the disk as it is and remove the record.
        pub accept: bool,
    }

    /// The interrupted writes, or what their resume did.
    #[crate::command_result]
    #[reflect(name = "persist.pending_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PendingList {
        /// One line per batch: its name, its files, and what was done; once resumed, `kept in` and
        /// the group of the copies of what it replaced, which `backup.restore` puts back.
        #[reflect(untrusted)]
        pub writes: Vec<String>,
    }

    /// List the interrupted writes and what their resume would do.
    #[command(
        name = "persist.pending.list",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
    )]
    fn pending_list(
        _args: &NoArgs,
        out: &mut PendingList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        out.writes = persist::pending_list(&mut ctx.site().files()?)?
            .into_iter()
            .map(|write| {
                let files: Vec<String> = write.files.iter().map(StoragePath::to_text).collect();
                format!("{} {}", write.batch, files.join(" "))
            })
            .collect();
        Ok(Applied::Done)
    }

    /// The scopes of `persist.pending.resume`: its class; the files of a write interrupted are not
    /// read here, so it waits for a person whoever calls without the scope `admin`.
    fn check_resume(
        registry: &Registry,
        _args: &PendingArgs,
        grants: crate::endpoint::Grants,
    ) -> Result<bool, CommandError> {
        let confirm = registry.admit_class(Effect::Persist, grants)?;
        Ok(confirm || !grants.admin())
    }

    /// Complete or roll back the interrupted writes, or keep the disk with accept.
    ///
    /// Waits for a person, unless the caller holds the scope `admin`: a write interrupted may be one
    /// of the settings.
    #[command(
        name = "persist.pending.resume",
        effect = persist,
        checked_by = check_resume,
        undone_by = result,
        example(args = "{}"),
        undo = recoverable,
        errors(codes::WRITE_TORN),
    )]
    fn pending_resume(
        args: &PendingArgs,
        out: &mut PendingList,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.site.registry;
        let outcomes = persist::resume(
            &mut ctx.site.storage()?,
            args.batch.as_deref(),
            args.accept,
            &registry.persist_options(),
        )?;
        // A report for every batch, the torn ones said by their line and a warning.
        if outcomes
            .iter()
            .any(|outcome| outcome.kind == persist::ResumeKind::Torn)
        {
            ctx.site.warn(codes::WRITE_TORN);
        }
        for outcome in &outcomes {
            ctx.site.registry.write_resumed(
                ctx.site.track,
                ctx.site.tick,
                ctx.site.invocation,
                outcome,
            );
        }
        out.writes = outcomes
            .iter()
            .map(|outcome| {
                let mut line = format!("{} {}", outcome.batch, outcome.kind.as_str());
                if let Some(group) = &outcome.group {
                    line.push_str(" kept in ");
                    line.push_str(&group.to_string());
                }
                line
            })
            .collect();
        // One write: the call that puts its files back. Several: the line of each says its group.
        if let [outcome] = outcomes.as_slice()
            && let Some(group) = &outcome.group
        {
            ctx.site.undone_by(
                BACKUP_RESTORE,
                &BackupArgs {
                    group: Some(group.to_string()),
                    ..BackupArgs::default()
                },
            );
        }
        Ok(if outcomes.is_empty() {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }
    /// What `persist.pending.resume` would change.
    #[plan]
    fn pending_resume_plan(
        args: &PendingArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_persist(args)
    }

    /// The arguments of `play.*`.
    #[crate::command_args]
    #[reflect(name = "play.args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PlayArgs {
        /// The player.
        pub player: u32,
        /// The track; the main one when absent.
        #[reflect(range(0..=TRACK_ARG_MAX))]
        pub track: Option<u32>,
    }

    /// One player.
    #[crate::command_result]
    #[reflect(name = "play.player_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PlayerEntry {
        /// Its identity.
        pub player: u32,
        /// Whether it plays on this machine.
        pub local: bool,
        /// Whether it was removed.
        pub removed: bool,
        /// Actions applied.
        pub accepted: u64,
        /// Duplicates refused.
        pub duplicates: u64,
        /// Numbers older than the window.
        pub stale: u64,
        /// Refusals by quota.
        pub rate_limited: u64,
        /// Late actions applied.
        pub late: u64,
        /// Late actions refused, under `command.play.late_policy` at `drop`.
        pub late_dropped: u64,
    }

    /// The players of a world, or the player bound.
    #[crate::command_result]
    #[reflect(name = "play.player_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PlayerList {
        /// The players.
        pub players: Vec<PlayerEntry>,
        /// The player added or bound.
        pub player: u32,
        /// Whether the player bound was removed.
        pub removed: bool,
    }

    /// List the players of the world of a track and their counters.
    #[command(name = "play.player.list", effect = observe, example(args = "{}"))]
    fn play_player_list(
        _args: &PlayArgs,
        out: &mut PlayerList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let players = ctx.with_module_state::<PlayerTable, _>(|table| {
            table
                .rows()
                .iter()
                .map(|row| PlayerEntry {
                    player: row.id.to_raw(),
                    local: row.local,
                    removed: row.removed,
                    accepted: row.accepted,
                    duplicates: row.duplicates,
                    stale: row.stale,
                    rate_limited: row.rate_limited,
                    late: row.late,
                    late_dropped: row.late_dropped,
                })
                .collect::<Vec<_>>()
        })?;
        out.players = players;
        Ok(Applied::Done)
    }

    /// Add a local player to the world of a track: the next number, never reused.
    ///
    /// A change of players passes alone, at the boundary of its track: it cannot be a step of
    /// `command.run_batch`. In a group of tracks, the answer is `pending`: the change waits for
    /// the step the group dates it at.
    #[command(
        name = "play.player.add",
        effect = control,
        example(args = "{}"),
        errors(codes::TOO_MANY_PLAYERS),
    )]
    fn play_player_add(
        _args: &PlayArgs,
        out: &mut PlayerList,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let outcome = ctx.with_module_state::<PlayerTable, _>(|table| {
            crate::play::change_players(table, crate::play::PlayerChange::Add)
        })??;
        Ok(answer_player_change(&ctx.site, &outcome, out))
    }
    /// What `play.player.add` would change.
    #[plan]
    fn play_player_add_plan(args: &PlayArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Remove a player; its actions still dated are refused.
    ///
    /// A change of players passes alone, at the boundary of its track: it cannot be a step of
    /// `command.run_batch`. In a group of tracks, the answer is `pending`: the change waits for
    /// the step the group dates it at.
    #[command(name = "play.player.remove", effect = control, no_way_back(reason = "its actions dated past this step, which are refused"), example(args = "{\"player\":1}"))]
    fn play_player_remove(
        args: &PlayArgs,
        out: &mut PlayerList,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let change = crate::play::PlayerChange::Remove(PlayerId::from_raw(args.player));
        let outcome = ctx.with_module_state::<PlayerTable, _>(|table| {
            crate::play::change_players(table, change)
        })??;
        Ok(answer_player_change(&ctx.site, &outcome, out))
    }
    /// What `play.player.remove` would change.
    #[plan]
    fn play_player_remove_plan(
        args: &PlayArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Bind the calling source to a player for its game actions on a track.
    #[command(
        name = "play.binding.set",
        effect = control,
        undone_by = PLAY_BINDING_SET,
        phase = immediate,
        example(args = "{\"player\":0}"),
        errors(codes::UNKNOWN_PLAYER),
    )]
    fn play_binding_set(
        args: &PlayArgs,
        out: &mut PlayerList,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let track = track_of(args.track);
        let player = PlayerId::from_raw(args.player);
        let registry = ctx.site.registry;
        let known = registry
            .track(track)
            .map_or(PlayerKnown::Unknown, |inbound| {
                inbound.players.knows(player)
            });
        if known != PlayerKnown::Known {
            return Err(CommandError::new(
                codes::UNKNOWN_PLAYER,
                t3dd_base::message!("the published list of players does not know that player"; hint_command = "play.player.list"),
            ));
        }
        let source = ctx.site.source.as_deref_mut().ok_or_else(|| {
            built(
                codes::UNAVAILABLE,
                "a binding belongs to the source that calls".to_owned(),
            )
        })?;
        out.player = player.to_raw();
        let before = source.bindings.player(track);
        if before == player {
            return Ok(Applied::Unchanged);
        }
        // The buttons it holds for the player it leaves: its releases go to the other from now on.
        if let Some(at) = source
            .played_on
            .iter()
            .position(|(played, _)| *played == track)
        {
            let played = source.played_on.swap_remove(at);
            registry.mark_live_left(source.leaving(), [played]);
        }
        source.bindings.set(track, player);
        ctx.site.undone_by(
            PLAY_BINDING_SET,
            &PlayArgs {
                player: before.to_raw(),
                track: args.track,
            },
        );
        Ok(Applied::Done)
    }
    /// What `play.binding.set` would change.
    #[plan]
    fn play_binding_set_plan(args: &PlayArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Say the player the calling source is bound to, and whether it was removed.
    #[command(name = "play.binding.get", effect = observe, phase = immediate, example(args = "{}"))]
    fn play_binding_get(
        args: &PlayArgs,
        page: &mut PlayerList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let track = track_of(args.track);
        let registry = ctx.site.registry;
        let player = ctx
            .site
            .source
            .as_deref()
            .map_or(PlayerId::FIRST_LOCAL, |source| {
                source.bindings.player(track)
            });
        let removed = registry
            .track(track)
            .is_some_and(|inbound| inbound.players.knows(player) == PlayerKnown::Removed);
        page.player = player.to_raw();
        page.removed = removed;
        Ok(Applied::Done)
    }

    /// The plan of a command whose effect is described by its name: what it would change.
    fn plan_by_name(raw: &dyn Reflect) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "the command would apply as asked".to_owned(),
            changes: vec![
                serde_json::to_string(&t3dd_reflect::ValueToSerde(raw)).unwrap_or_default(),
            ],
            ..Plan::default()
        })
    }

    /// The plan of a write of files: what would be written.
    fn plan_persist(raw: &dyn Reflect) -> Result<Plan, CommandError> {
        let mut plan = plan_by_name(raw)?;
        plan.summary = "files would be written, their previous versions kept".to_owned();
        Ok(plan)
    }

    /// A job moved forward: its ratio and its stage.
    #[event_topic(name = "job.progress")]
    type JobProgress;

    /// A job ended.
    #[event_topic(name = "job.finished")]
    type JobFinished;

    /// A job paused: it keeps its progress, and runs again at `job.resume`.
    #[event_topic(name = "job.paused")]
    type JobPaused;

    /// A paused job runs again, from the progress it kept.
    #[event_topic(name = "job.resumed")]
    type JobResumed;

    /// The history of a document changed.
    #[event_topic(name = "history.changed")]
    type HistoryChanged;

    /// Old steps left under the bound.
    #[event_topic(name = "history.trimmed")]
    type HistoryTrimmed;

    /// The catalogue changed: a reload.
    #[event_topic(name = "command.catalog_changed")]
    type CatalogChanged;

    /// A command was applied.
    #[event_topic(name = "command.applied")]
    type CommandApplied;

    /// A command waits for a person.
    #[event_topic(name = "confirmation.requested")]
    type ConfirmationRequested;

    /// A confirmation was resolved, `{token, outcome}`: only 1 approves; 0 refused, 2 expired.
    ///
    /// Outcome 3: withdrawn by the end or the stop of the replay that made the request.
    #[event_topic(name = "confirmation.resolved")]
    type ConfirmationResolved;

    /// A gesture closed, and why.
    #[event_topic(name = "gesture.closed")]
    type GestureClosed;

    /// An interrupted write was completed or rolled back.
    #[event_topic(name = "persist.write_resumed")]
    type WriteResumed;

    /// A player entered a world.
    #[event_topic(name = "play.player.added")]
    type PlayerAdded;

    /// A player left a world.
    #[event_topic(name = "play.player.removed")]
    type PlayerRemoved;

    /// Events were lost before they could be read.
    #[event_topic(name = "event.gap")]
    type EventGap;

    /// Export the calls of this source, and the game actions its player made on the track, as a script.
    #[command(
        name = "session.export_script",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
        checked_by = crate::scripts::check_export,
    )]
    fn export_session_script(
        args: &crate::scripts::ExportArgs,
        out: &mut crate::scripts::ExportResult,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        crate::scripts::export_script(args, out, ctx)
    }

    /// Replay a script in a job: its calls at their recorded step or as soon as possible; a report.
    #[command(
        name = "script.run",
        effect = edit,
        undone_by = result,
        phase = background,
        priority = background,
        example(args = "{\"script\":\"t3dd.script.v1\\n\",\"timing\":\"asap\"}"),
        errors(codes::CHECKPOINT_MISMATCH),
        checked_by = crate::scripts::check_script,
    )]
    fn replay_script(
        args: &crate::scripts::ScriptRunArgs,
        out: &mut crate::scripts::ScriptReport,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::scripts::script_run(args, out, ctx)
    }

    /// What `script.run` would change.
    #[plan]
    fn replay_script_plan(
        args: &crate::scripts::ScriptRunArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        plan_by_name(args)
    }

    /// Apply several calls at one boundary, in order, all or nothing when atomic; one result.
    ///
    /// A change of players (`play.player.add`, `play.player.remove`) cannot be one of its
    /// steps: it passes alone, at the boundary of its track, and in a group of tracks its answer
    /// is `pending`.
    #[command(
        name = "command.run_batch",
        effect = edit,
        undone_by = result,
        takes_several_boundaries = false,
        example(args = "{\"steps\":[{\"name\":\"command.list\",\"args\":{}}],\"atomic\":true}"),
        errors(codes::REF_DANGLING, codes::LIMIT_EXCEEDED),
        checked_by = crate::batch::check_batch,
    )]
    fn apply_batch(
        args: &crate::batch::BatchArgs,
        out: &mut crate::batch::BatchResult,
        ctx: &mut EditCtx<'_>,
    ) -> HandlerResult {
        crate::batch::run_batch(args, out, ctx)
    }

    /// What `command.run_batch` would change, and that a step may lose work not saved: a person
    /// agrees to the whole batch on this alone.
    #[plan]
    fn apply_batch_plan(
        args: &crate::batch::BatchArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let mut plan = plan_by_name(args)?;
        let registry = ctx.registry();
        if registry.holds_unsaved_work() && crate::batch::forgets_work(registry, args)? {
            let loss = "a step may lose the changes not saved: this cannot be undone";
            plan.summary = format!("{}; {loss}", plan.summary);
            plan.changes.push(loss.to_owned());
        }
        Ok(plan)
    }

    /// Call a command by its name, with its arguments: the envelope of that command.
    #[command(
        name = "command.call",
        effect = observe,
        phase = immediate,
        example(args = "{\"name\":\"command.list\",\"args\":{}}"),
        checked_by = check_call_by_name,
    )]
    fn call_by_name_unwrapped(
        _args: &crate::batch::CallByNameArgs,
        _out: &mut NoResult,
        _ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        // `command.call` never reaches a handler: the gate unwraps it.
        Err(crate::gate::internal())
    }

    /// `command.call` takes the scopes of the command it names, checked when the gate runs it.
    fn check_call_by_name(
        _registry: &Registry,
        _args: &crate::batch::CallByNameArgs,
        _grants: crate::endpoint::Grants,
    ) -> Result<bool, CommandError> {
        Ok(false)
    }

    // The gate and the batch know `command.call` and `command.run_batch` by the names of
    // `batch.rs`: the declarations above carry the same, or the crate does not build.
    const _: () = assert!(
        t3dd_base::same_text(
            CallByNameUnwrappedCommand::REF.name.as_bytes(),
            crate::batch::CALL_BY_NAME.as_bytes(),
        ) && t3dd_base::same_text(
            ApplyBatchCommand::REF.name.as_bytes(),
            crate::batch::RUN_BATCH.as_bytes(),
        ),
        "the names of command.call and command.run_batch differ from those of batch.rs",
    );

    /// Fixed (structure): the names of the reads that node 1 plays, not node 2: they read the
    /// history, which node 1 holds. Taken from their declarations, written once.
    pub(crate) const NODE1_READS: [&str; 2] =
        [HistoryListCommand::REF.name, HistoryGetCommand::REF.name];

    /// The declaration of `play.player.add`: found at the freeze by its address.
    pub(crate) const PLAYER_ADD: &CommandDecl =
        <PlayPlayerAddCommand as crate::decl::TypedCommand>::DECL;
    /// The declaration of `play.player.remove`: found at the freeze by its address.
    pub(crate) const PLAYER_REMOVE: &CommandDecl =
        <PlayPlayerRemoveCommand as crate::decl::TypedCommand>::DECL;

    /// Whether the command of `decl` is played at once, on the caller's thread.
    const fn played_at_once(decl: &CommandDecl) -> bool {
        matches!(decl.phase, crate::decl::Phase::Immediate)
    }

    // A batch never holds a confirmation, which a person answers one by one by its source, nor
    // `command.call`: they are played at once, which the batch refuses by their phase alone
    // (`batch::check_step`), or the crate does not build.
    const _: () = assert!(
        played_at_once(<ConfirmationApproveCommand as crate::decl::TypedCommand>::DECL)
            && played_at_once(<ConfirmationRejectCommand as crate::decl::TypedCommand>::DECL)
            && played_at_once(<CallByNameUnwrappedCommand as crate::decl::TypedCommand>::DECL),
        "the confirmations and command.call are played at once: phase immediate",
    );
}
