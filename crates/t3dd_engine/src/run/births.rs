//! The worlds the facade makes born and lets go on tracks of their own (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! A46.2): the births and the removals the commands `world.track.open` and
//! `world.track.close` deposit, carried by the lot of the main track.
//!
//! A birth asked is prepared in the background, one at a time: its world's identity reserved,
//! the target of its graphs taken from the host (`ModuleHost::birth_target`: the types and the
//! counts of the main world), its graph of steps and its graph of service compiled. The next lot
//! of the main track carries it to node S2, which makes the track; at the return of that lot, the
//! host holds the world (`ModuleHost::hold_world_graph`), so that its graph of steps follows its
//! waits as the main world's does. A lot refused before it ran gives its births back untouched:
//! they travel in the next one. A removal asked travels in the same lot; once the conductor says
//! the track removed (`ServiceSource::track_removed`), the host lets the world go
//! (`ModuleHost::release_world_graph`) as soon as it is home, so that the world holds back no
//! `Reloaded`. The events `world.track.opened` and `world.track.closed` say each end, once.
//!
//! The authority of a pair is born by the same circuit, asked by `frame.pairing.create` or by the
//! role `local_pair`: its graph of steps runs the systems of simulation of the modules
//! (`ModuleHost::twin_recipe`), its graph of service checks the group, and the conductor makes the
//! main track its mirror (`PairBirth`). The events `frame.pairing.created` and
//! `frame.pairing.destroyed` say each end.

use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, NameKey, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, NameId, NewNameError, NewNames, name_head};
use t3dd_command::{InvocationId, Registry};
use t3dd_ecs::{EcsRules, WorldId};
use t3dd_frame::conductor::{ServiceBundle, TrackRemoval};
use t3dd_frame::service::{PairBirth, TrackBirth};
use t3dd_frame::step::OwnedStepTarget;
use t3dd_frame::track::TrackSpec;
use t3dd_module::{GraphRecipe, ModuleBoard, ModuleDemand, ModuleHost};

use super::source::RecipeCompiler;
use super::world::world_seed;
use crate::engine_commands::pairing::{CREATED, DESTROYED};
use crate::engine_commands::tracks::codes::{TRACK_NAME_TAKEN, TRACK_NAMES_FULL};
use crate::engine_commands::tracks::{CLOSED, OPENED, OpenAsk, TrackAsks};
use crate::settings::foundation::EngineSettings;

/// Fixed (structure): one preparation of a birth in flight, its end in one place.
const ONE_PREPARATION: core::num::NonZeroUsize = core::num::NonZeroUsize::MIN;

/// Fixed (format): the word of the track of `world.track.opened` for a birth refused.
const NO_TRACK: u64 = u64::MAX;

/// How a preparation ended without a birth.
enum Unmade {
    /// Refused, by the compilation or a panic of the job (`task.job_panicked`).
    Refused(ErrorCode),
    /// Never run: the job was dropped before it began — its post refused, or the scheduler that
    /// stops —; the birth asked waits for another preparation.
    NotRun,
}

/// What the graphs of a birth are compiled for: what the host holds the world with.
enum BirthTarget {
    /// A world of its own, without a system of a module.
    Alone(OwnedStepTarget),
    /// The authority of a pair: the twin of the main world.
    Twin(GraphRecipe),
}

impl BirthTarget {
    /// The target of the graphs.
    fn target(&self) -> &OwnedStepTarget {
        match self {
            Self::Alone(target) => target,
            Self::Twin(recipe) => recipe.target(),
        }
    }
}

/// A birth prepared in the background: the birth asked, and the birth with the target its
/// graphs were compiled for, or why there is none.
pub(crate) struct Prepared {
    ask: OpenAsk,
    made: Result<(TrackBirth, BirthTarget), Unmade>,
}

/// What a preparation holds from its making to its end: at whatever end — its end, a panic that
/// unwinds, or the job dropped before it ran — an end is posted, once. An end of a job that ran
/// raises the board; one of a job never run is taken by whoever dropped it.
struct PrepareHold {
    ask: OpenAsk,
    ran: bool,
    out: Arc<BoundedQueue<Prepared>>,
    board: Arc<ModuleBoard>,
    made: Option<Result<(TrackBirth, BirthTarget), ErrorCode>>,
}

impl Drop for PrepareHold {
    fn drop(&mut self) {
        let made = match self.made.take() {
            Some(made) => made.map_err(Unmade::Refused),
            None if self.ran => Err(Unmade::Refused(t3dd_tasks::codes::JOB_PANICKED)),
            None => Err(Unmade::NotRun),
        };
        super::put_last(
            &self.out,
            Prepared {
                ask: self.ask,
                made,
            },
        );
        if self.ran {
            self.board.raise(ModuleDemand::TRACKS);
        }
    }
}

/// The preparation of one birth, posted as a job of the background. It holds its end from its
/// making: dropped without having run, it posts it all the same.
pub(crate) struct PrepareJob {
    hold: PrepareHold,
    reserved: t3dd_ecs::ReservedWorldId,
    target: BirthTarget,
    rules: EcsRules,
    spec: TrackSpec,
    recipes: Arc<RecipeCompiler>,
}

impl PrepareJob {
    /// Compiles the two graphs of the birth for the identity reserved, and makes the birth.
    pub(crate) fn run(self) {
        let Self {
            mut hold,
            reserved,
            target,
            rules,
            spec,
            recipes,
        } = self;
        hold.ran = true;
        let OpenAsk { name, pair, .. } = hold.ask;
        let compiled = match &target {
            BirthTarget::Alone(target) => recipes.compile_birth(target),
            BirthTarget::Twin(recipe) => recipes.compile_twin(recipe),
        };
        let made = compiled
            .map(|graphs| {
                let types = (*target.target().types).clone();
                let mut birth = TrackBirth::new(reserved, types, rules, spec, graphs);
                birth.name = name;
                birth.pair = pair.map(|pair| PairBirth {
                    mirror: TrackId::MAIN,
                    registry: Arc::clone(&recipes.commands),
                    resume: pair.resume,
                });
                (birth, target)
            })
            .map_err(|refused| {
                // The event carries a code alone: what a system of the modules broke is said here.
                if pair.is_some() {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the graphs of the authority of a pair are refused: {}",
                        refused.to_string().as_str()
                    );
                }
                refused.code
            });
        hold.made = Some(made);
    }
}

/// A birth in the lot of the main track: its number and the target of its graphs, in the order
/// of `ServiceBundle::births`.
struct Carried {
    ask: OpenAsk,
    target: BirthTarget,
}

/// The births and the removals of the tracks of the facade.
pub(crate) struct WorldBirths {
    /// The births the commands ask.
    asks: Arc<TrackAsks>,
    /// The rules every world born is made with: those of the main world.
    rules: EcsRules,
    /// The description of every track born: the step mode of the main track, and its rate
    /// unless the birth asks another.
    spec: TrackSpec,
    /// The name of the main track, which no track born takes.
    main_name: NameKey,
    /// The name a track born without one shows in the table of the tracks.
    unnamed: NameId,
    /// The names new to the process the births may still give (`engine.track_names`): the table
    /// of names keeps each for the process.
    new_names: NewNames,
    /// Whether the journal said that a new name was refused for want of one left: once in the life
    /// of a host.
    names_full_said: bool,
    /// The worlds made ready to be born, the rank of the last one among those of the session
    /// (`world_seed`); the main world is of rank 0.
    made: u64,
    /// The birth taken from the asks whose preparation was not posted: a post refused for a
    /// while keeps it for the next.
    waiting: Option<OpenAsk>,
    /// The preparation in flight, with the name it asked.
    preparing: Option<Option<NameKey>>,
    /// The names of the tracks born that live.
    names: Vec<(TrackId, NameKey)>,
    /// The end of the preparation in flight.
    out: Arc<BoundedQueue<Prepared>>,
    /// The births the lot of the main track out carries.
    carried: Vec<Carried>,
    /// The births a lot refused before it ran gave back, with what they carried: they go with
    /// the next lot of the main track, first.
    again: Vec<(TrackBirth, Carried)>,
    /// The tracks the conductor removed whose world the host has not let go yet: it was lent.
    removed: Vec<TrackId>,
    /// The authorities of the pairs born here that live.
    twins: Vec<TrackId>,
    /// The removals asked behind a call that waits for the world of their track
    /// (`Registry::world_awaited`): handed again once that call ended, never before it.
    behind: Vec<TrackId>,
}

impl WorldBirths {
    /// The births `asks` asks, of worlds of `rules`, on tracks described by `spec`, beside the
    /// main track named `main_name`; `unnamed` the name a track born without one shows;
    /// `names_limit` names new to the process given at most.
    pub(crate) fn new(
        asks: Arc<TrackAsks>,
        (rules, spec): (EcsRules, TrackSpec),
        main_name: NameKey,
        unnamed: NameId,
        names_limit: u32,
    ) -> Self {
        Self {
            asks,
            rules,
            spec,
            main_name,
            unnamed,
            new_names: NewNames::at_most(names_limit),
            names_full_said: false,
            made: 0,
            waiting: None,
            preparing: None,
            names: Vec::new(),
            out: Arc::new(BoundedQueue::new(ONE_PREPARATION)),
            carried: Vec::new(),
            again: Vec::new(),
            removed: Vec::new(),
            twins: Vec::new(),
            behind: Vec::new(),
        }
    }

    /// `frame.tracks.limit` reloaded while the loop runs: the asks of the births take it. Atomic
    /// writes, nothing allocated.
    pub(crate) fn tracks_limit(&self, limit: core::num::NonZeroUsize) {
        self.asks.set_limit(limit);
    }

    /// The lot of the main track takes what waits: the births a lot refused gave back, the birth
    /// prepared, the removals asked since (read only when `ModuleDemand::TRACKS` was raised, and
    /// a removal asked twice handed once), but those of a track whose world a call waits for, which
    /// that call goes before. Off a step: the lists grow only with births and
    /// removals asked.
    pub(crate) fn take(
        &mut self,
        board: &ModuleBoard,
        commands: &Registry,
        bundle: &mut ServiceBundle,
    ) {
        if board.take(ModuleDemand::TRACKS) {
            let (removals, behind) = (&mut bundle.removals, &mut self.behind);
            board.take_track_closes(&mut |track| {
                if commands.world_awaited(track) {
                    behind.push(track);
                } else {
                    removals.push(TrackRemoval::new(track));
                }
            });
        }
        for (birth, carried) in self.again.drain(..) {
            bundle.births.push(birth);
            self.carried.push(carried);
        }
        if let Some(prepared) = self.out.pop() {
            self.preparing = None;
            match prepared.made {
                Ok((mut birth, target)) => {
                    self.made += 1;
                    birth.seed = Some(world_seed(commands.host().session_seed, self.made));
                    bundle.births.push(birth);
                    self.carried.push(Carried {
                        ask: prepared.ask,
                        target,
                    });
                }
                Err(Unmade::Refused(code)) => {
                    opened(commands, prepared.ask, NO_TRACK, Some(code));
                }
                Err(Unmade::NotRun) => self.waiting = Some(prepared.ask),
            }
        }
    }

    /// The lot of the main track is back with `bundle`, the host home: the worlds of the tracks
    /// removed meanwhile let go first; each world born held; each birth a lot refused before it
    /// ran kept for the next lot; each birth refused said; each removal refused said.
    pub(crate) fn back(
        &mut self,
        host: &mut ModuleHost,
        commands: &Registry,
        bundle: &mut ServiceBundle,
    ) {
        self.let_go(host, commands);
        for (birth, carried) in bundle.births.drain(..).zip(self.carried.drain(..)) {
            match (&birth.refused, birth.place) {
                (None, Some(place)) => {
                    // A world held at this place before is replaced in place: the host keeps one
                    // world per track. Its track removed lets it go first (`let_go`): one still
                    // held is said.
                    if host.holds_world_graph(place) {
                        t3dd_journal::journal!(
                            warn,
                            crate::CHANNEL,
                            "a world was still held on the track {} at the birth of another there: it is replaced",
                            place
                        );
                    }
                    let held = match carried.target {
                        BirthTarget::Alone(target) => host.hold_world_graph(place, target),
                        BirthTarget::Twin(recipe) => host.hold_twin_graph(place, recipe),
                    }
                    .err();
                    if carried.ask.pair.is_some() {
                        self.twins.push(place);
                    }
                    if let Some(name) = carried.ask.name {
                        self.names.push((place, name));
                    }
                    if let Some(refused) = &held {
                        t3dd_journal::journal!(
                            warn,
                            crate::CHANNEL,
                            "the world born on the track {} is not held by the host ({}): its graph of steps does not follow its waits",
                            place,
                            refused.code.as_str()
                        );
                    }
                    opened(
                        commands,
                        carried.ask,
                        u64::from(place.to_raw()),
                        held.map(|refused| refused.code),
                    );
                }
                // Neither made nor refused: the lot was refused before it ran (the conductor
                // freed its place), the birth untouched. It goes with the next lot.
                (None, None) => self.again.push((birth, carried)),
                (Some(refused), _) => {
                    let_unpaired_go(&self.asks, carried.ask, &birth);
                    opened(commands, carried.ask, NO_TRACK, Some(refused.code));
                }
            }
        }
        self.follow_removals(commands, bundle);
    }

    /// The lot of the main track is back without the host, which another lot keeps: the births
    /// it made cannot be held. Each made is said born, the host not holding its world, its name
    /// held by the track; each the lot never reached is kept for the next lot; each other is
    /// said refused. None is left without its answer.
    pub(crate) fn back_without_host(&mut self, commands: &Registry, bundle: &mut ServiceBundle) {
        for (birth, carried) in bundle.births.drain(..).zip(self.carried.drain(..)) {
            match (&birth.refused, birth.place) {
                (None, Some(place)) => {
                    if carried.ask.pair.is_some() {
                        self.twins.push(place);
                    }
                    if let Some(name) = carried.ask.name {
                        self.names.push((place, name));
                    }
                    opened(
                        commands,
                        carried.ask,
                        u64::from(place.to_raw()),
                        Some(t3dd_module::codes::WORLD_NOT_HELD),
                    );
                }
                // Neither made nor refused: it goes with the next lot, as in `back`.
                (None, None) => self.again.push((birth, carried)),
                (Some(refused), _) => {
                    let_unpaired_go(&self.asks, carried.ask, &birth);
                    opened(commands, carried.ask, NO_TRACK, Some(refused.code));
                }
            }
        }
        self.follow_removals(commands, bundle);
    }

    /// The conductor removed `track`: its world is let go now if the host is home, else at the
    /// return of the lot of the main track.
    pub(crate) fn removed(
        &mut self,
        host: Option<&mut ModuleHost>,
        commands: &Registry,
        track: TrackId,
    ) {
        self.removed.push(track);
        if let Some(host) = host {
            self.let_go(host, commands);
        }
    }

    /// Lets go of the worlds of the tracks removed, the host home, in the order they were
    /// removed; the list keeps its room.
    fn let_go(&mut self, host: &mut ModuleHost, commands: &Registry) {
        let mut removed = core::mem::take(&mut self.removed);
        for track in removed.drain(..) {
            host.release_world_graph(track);
            self.names.retain(|(named, _)| *named != track);
            self.close_ended(track, commands, None);
        }
        self.removed = removed;
    }

    /// Each removal the lot of `bundle` refused is said, and may be asked again; each it
    /// brought back neither accepted nor refused is handed again to the next lot, and so is each
    /// that waited behind a call this lot ended.
    fn follow_removals(&mut self, commands: &Registry, bundle: &ServiceBundle) {
        let board = self.asks.board();
        self.behind.retain(|&track| {
            let waits = commands.world_awaited(track);
            if !waits {
                board.track_close_again(track);
            }
            waits
        });
        for removal in &bundle.removals {
            match &removal.refused {
                Some(refused) => self.close_ended(removal.track, commands, Some(refused.code)),
                None if !removal.accepted => self.asks.board().track_close_again(removal.track),
                None => {}
            }
        }
    }

    /// The removal of `track` ended, removed or refused with `refused`: said once, and the track
    /// may be asked again.
    fn close_ended(&mut self, track: TrackId, commands: &Registry, refused: Option<ErrorCode>) {
        self.asks.board().track_close_ended(track);
        closed(commands, track, refused);
        if let Some(at) = self.twins.iter().position(|twin| *twin == track) {
            let words = [
                u64::from(track.to_raw()),
                u64::from(TrackId::MAIN.to_raw()),
                code_head(refused),
                0,
                0,
                0,
            ];
            tell(commands, DESTROYED.name, words);
            if refused.is_none() {
                self.twins.swap_remove(at);
            }
        }
    }

    /// Whether a track that lives, or a birth on its way, holds `name`.
    fn name_taken(&self, name: NameKey) -> bool {
        name == self.main_name
            || self.names.iter().any(|(_, held)| *held == name)
            || self.preparing == Some(Some(name))
            || self
                .carried
                .iter()
                .chain(self.again.iter().map(|(_, carried)| carried))
                .any(|carried| carried.ask.name == Some(name))
    }

    /// The name a track born under `name` shows. A name the process does not know yet is written
    /// in the table of names for good, even if its birth is refused later, and counts among those
    /// the births may give; one it knows does not. The first one refused is said in the journal,
    /// with the setting that bounds them.
    fn shown(&mut self, name: Option<NameKey>) -> Result<NameId, ErrorCode> {
        let Some(name) = name else {
            return Ok(self.unnamed);
        };
        match self.new_names.name(name.as_str()) {
            Ok(shown) => Ok(shown),
            Err(NewNameError::Refused(refused)) => Err(refused.code()),
            Err(NewNameError::NoneLeft) => {
                if !std::mem::replace(&mut self.names_full_said, true) {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the track asked under the new name {} is refused: the births gave every new name {} allows, and the next ones are refused without a word here",
                        name.as_str(),
                        EngineSettings::TRACK_NAMES_NAME
                    );
                }
                Err(TRACK_NAMES_FULL)
            }
        }
    }

    /// The preparation of the next birth asked that may be prepared, when none is in flight, the
    /// host home: its identity reserved and the target of its graphs taken now, the preparation
    /// in flight from here. `None` when nothing waits. A birth refused — its name held by a
    /// living track, a host that builds no graph, a name past `engine.track_names` or that the
    /// table of names refuses — is said,
    /// and the next one taken: no birth waits behind a refusal.
    pub(crate) fn next_job(
        &mut self,
        host: &ModuleHost,
        board: &Arc<ModuleBoard>,
        recipes: &Arc<RecipeCompiler>,
    ) -> Option<PrepareJob> {
        if self.preparing.is_some() {
            return None;
        }
        loop {
            let ask = self.waiting.take().or_else(|| self.asks.next())?;
            if let Some(name) = ask.name
                && self.name_taken(name)
            {
                opened(&recipes.commands, ask, NO_TRACK, Some(TRACK_NAME_TAKEN));
                continue;
            }
            // A pair forms once the modules of the start are on: switched on between two steps of
            // its tracks, a module would part them.
            if ask.pair.is_some() && host.modules_starting() {
                self.waiting = Some(ask);
                return None;
            }
            let reserved = WorldId::reserve();
            let (world, authority) = (reserved.id(), self.rules.authority_check);
            let target = if ask.pair.is_some() {
                host.twin_recipe(world, authority).map(BirthTarget::Twin)
            } else {
                host.birth_target(world, authority).map(BirthTarget::Alone)
            };
            let Some(target) = target else {
                opened(
                    &recipes.commands,
                    ask,
                    NO_TRACK,
                    Some(t3dd_module::codes::WORLD_NOT_HELD),
                );
                continue;
            };
            // Last: a birth refused before writes no name.
            let full_said = self.names_full_said;
            let shown = match self.shown(ask.name) {
                Ok(shown) => shown,
                Err(code) => {
                    // Said once in the journal, where these refusals may come without end; the
                    // event tells each.
                    if !(full_said && code == TRACK_NAMES_FULL) {
                        birth_refused(ask, code);
                    }
                    tell_opened(&recipes.commands, ask, NO_TRACK, Some(code));
                    continue;
                }
            };
            self.preparing = Some(ask.name);
            return Some(PrepareJob {
                hold: PrepareHold {
                    ask,
                    ran: false,
                    out: Arc::clone(&self.out),
                    board: Arc::clone(board),
                    made: None,
                },
                reserved,
                target,
                rules: self.rules,
                spec: TrackSpec {
                    name: shown,
                    rate: ask.rate.unwrap_or(self.spec.rate),
                    ..self.spec
                },
                recipes: Arc::clone(recipes),
            });
        }
    }

    /// The post of the preparation `next_job` gave was refused, the job dropped without having
    /// run, its end posted: refused for good (`code`), the birth is said refused; otherwise it
    /// waits for the next post. Either way no preparation is in flight.
    pub(crate) fn unposted(&mut self, commands: &Registry, code: Option<ErrorCode>) {
        self.preparing = None;
        let Some(prepared) = self.out.pop() else {
            return;
        };
        if !matches!(prepared.made, Err(Unmade::NotRun)) {
            // An end of a job that ran is not this one's: taken by the next lot.
            super::put_last(&self.out, prepared);
            return;
        }
        match code {
            None => self.waiting = Some(prepared.ask),
            Some(code) => opened(commands, prepared.ask, NO_TRACK, Some(code)),
        }
    }
}

/// A track born whose pair was refused — the main track played meanwhile — is removed: alone, it is
/// of no use. Node S2 took the pair of a birth it made.
fn let_unpaired_go(asks: &TrackAsks, ask: OpenAsk, birth: &TrackBirth) {
    if ask.pair.is_some()
        && birth.pair.is_none()
        && let Some(place) = birth.place
    {
        asks.board().ask_track_close(place);
    }
}

/// The head of the hash of `code`: how a code travels in an event; 0 for none.
pub(super) fn code_head(code: Option<ErrorCode>) -> u64 {
    code.map_or(0, |code| name_head(code.as_str()))
}

/// Says the end of the birth `ask`, in the journal when it is refused and by its event: the
/// track born, or `NO_TRACK`, and the code of a refusal.
fn opened(commands: &Registry, ask: OpenAsk, track: u64, refused: Option<ErrorCode>) {
    if let Some(code) = refused {
        birth_refused(ask, code);
    }
    tell_opened(commands, ask, track, refused);
}

/// Says in the journal that the birth `ask` was refused, with its code.
fn birth_refused(ask: OpenAsk, code: ErrorCode) {
    let asked_by = if ask.pair.is_some() {
        "frame.pairing.create or the role local_pair"
    } else {
        "world.track.open"
    };
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the birth {} asked by {} was refused: {}",
        ask.ticket,
        asked_by,
        code.as_str()
    );
}

/// Tells by its event the end of the birth `ask`, as `opened` says it.
fn tell_opened(commands: &Registry, ask: OpenAsk, track: u64, refused: Option<ErrorCode>) {
    let code = code_head(refused);
    let (topic, words) = if ask.pair.is_some() {
        let mirror = u64::from(TrackId::MAIN.to_raw());
        (CREATED.name, [ask.ticket, track, mirror, code, 0, 0])
    } else {
        (OPENED.name, [ask.ticket, track, code, 0, 0, 0])
    };
    tell(commands, topic, words);
}

/// Says the end of the removal of `track`: removed, or refused with its code.
fn closed(commands: &Registry, track: TrackId, refused: Option<ErrorCode>) {
    if let Some(code) = refused {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the removal of the track {} asked by world.track.close was refused: {}",
            track,
            code.as_str()
        );
    }
    tell(
        commands,
        CLOSED.name,
        [
            u64::from(track.to_raw()),
            u64::from(refused.is_none()),
            code_head(refused),
            0,
            0,
            0,
        ],
    );
}

/// Emits `words` on the topic `name` of the main track, when the registry declares it.
pub(super) fn tell(commands: &Registry, name: &str, words: t3dd_command::EventPayload) {
    if let Some(topic) = commands.topic(name) {
        let _told = commands.emit(
            topic,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            words,
        );
    }
}
