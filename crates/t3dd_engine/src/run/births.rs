//! The worlds the facade makes born and lets go on tracks of their own (`docs/design/core.md`
//! amendment 59, `docs/design/frame.md` amendment 45): the births and the removals the commands
//! `world.track.open` and `world.track.close` deposit on the board of the modules, carried by the
//! lot of the main track.
//!
//! A birth asked is prepared in the background, one at a time: its world's identity reserved,
//! the target of its graphs taken from the host (`ModuleHost::birth_target`: the types and the
//! counts of the main world), its graph of steps and its graph of service compiled. The next lot
//! of the main track carries it to node S2, which makes the track; at the return of that lot, the
//! host holds the world (`ModuleHost::hold_world_graph`), so that its graph of steps follows its
//! waits as the main world's does. A removal asked travels in the same lot; once the conductor
//! says the track removed (`ServiceSource::track_removed`), the host lets the world go
//! (`ModuleHost::release_world_graph`) as soon as it is home, so that the world holds back no
//! `Reloaded`. The events `world.track.opened` and `world.track.closed` say each end.

use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, NameKey, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, ContentHash, NameId};
use t3dd_command::{InvocationId, MAIN_TRACK, Registry};
use t3dd_ecs::{EcsRules, WorldId};
use t3dd_frame::conductor::{ServiceBundle, TrackRemoval};
use t3dd_frame::service::TrackBirth;
use t3dd_frame::step::OwnedStepTarget;
use t3dd_frame::track::TrackSpec;
use t3dd_module::{ModuleBoard, ModuleDemand, ModuleHost};

use super::source::RecipeCompiler;
use crate::engine_commands::tracks::codes::TRACK_NAME_TAKEN;
use crate::engine_commands::tracks::{CLOSED, OPENED, OpenAsk, TrackAsks};

/// Fixed (structure): one preparation of a birth in flight, its end in one place.
const ONE_PREPARATION: core::num::NonZeroUsize = core::num::NonZeroUsize::MIN;

/// Fixed (format): the word of the track of `world.track.opened` for a birth refused.
const NO_TRACK: u64 = u64::MAX;

/// A birth prepared in the background: the number `world.track.open` gave it, and the birth
/// with the target its graphs were compiled for, or the code of its refusal.
pub(crate) struct Prepared {
    ticket: u64,
    name: Option<NameKey>,
    made: Result<(TrackBirth, OwnedStepTarget), ErrorCode>,
}

/// What a preparation holds while it runs: at whatever end — its end, or a panic that unwinds —
/// an end is posted (none written: `task.job_panicked`), and the board told.
struct PrepareHold {
    ticket: u64,
    name: Option<NameKey>,
    out: Arc<BoundedQueue<Prepared>>,
    board: Arc<ModuleBoard>,
    made: Option<Result<(TrackBirth, OwnedStepTarget), ErrorCode>>,
}

impl Drop for PrepareHold {
    fn drop(&mut self) {
        let made = self
            .made
            .take()
            .unwrap_or(Err(t3dd_tasks::codes::JOB_PANICKED));
        super::put_last(
            &self.out,
            Prepared {
                ticket: self.ticket,
                name: self.name,
                made,
            },
        );
        self.board.raise(ModuleDemand::TRACKS);
    }
}

/// The preparation of one birth, posted as a job of the background.
pub(crate) struct PrepareJob {
    ticket: u64,
    name: Option<NameKey>,
    reserved: t3dd_ecs::ReservedWorldId,
    target: OwnedStepTarget,
    rules: EcsRules,
    spec: TrackSpec,
    recipes: Arc<RecipeCompiler>,
    out: Arc<BoundedQueue<Prepared>>,
    board: Arc<ModuleBoard>,
}

impl PrepareJob {
    /// Compiles the two graphs of the birth for the identity reserved, and makes the birth.
    pub(crate) fn run(self) {
        let Self {
            ticket,
            name,
            reserved,
            target,
            rules,
            spec,
            recipes,
            out,
            board,
        } = self;
        let mut hold = PrepareHold {
            ticket,
            name,
            out,
            board,
            made: None,
        };
        let made = recipes
            .compile_birth(&target)
            .map(|graphs| {
                let mut birth =
                    TrackBirth::new(reserved, (*target.types).clone(), rules, spec, graphs);
                birth.name = name;
                (birth, target)
            })
            .map_err(|refused| refused.code);
        hold.made = Some(made);
    }
}

/// A birth in the lot of the main track: its number and the target of its graphs, in the order
/// of `ServiceBundle::births`.
struct Carried {
    ticket: u64,
    name: Option<NameKey>,
    target: OwnedStepTarget,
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
    /// The birth taken from the asks whose preparation is not posted yet: a post refused for a
    /// while keeps it for the next.
    waiting: Option<OpenAsk>,
    /// The preparation in flight, with the name it asked.
    preparing: Option<Option<NameKey>>,
    /// The names of the tracks born that live.
    names: Vec<(TrackId, NameKey)>,
    /// The end of the preparation in flight.
    out: Arc<BoundedQueue<Prepared>>,
    /// The births prepared, waiting for the lot of the main track.
    ready: Vec<Prepared>,
    /// The births the lot of the main track out carries.
    carried: Vec<Carried>,
    /// The removals asked, waiting for the lot of the main track.
    closes: Vec<TrackId>,
    /// The tracks the conductor removed whose world the host has not let go yet: it was lent.
    removed: Vec<TrackId>,
}

impl WorldBirths {
    /// The births `asks` asks, of worlds of `rules`, on tracks described by `spec`, beside the
    /// main track named `main_name`; `unnamed` the name a track born without one shows.
    pub(crate) fn new(
        asks: Arc<TrackAsks>,
        (rules, spec): (EcsRules, TrackSpec),
        main_name: NameKey,
        unnamed: NameId,
    ) -> Self {
        Self {
            asks,
            rules,
            spec,
            main_name,
            unnamed,
            waiting: None,
            preparing: None,
            names: Vec::new(),
            out: Arc::new(BoundedQueue::new(ONE_PREPARATION)),
            ready: Vec::new(),
            carried: Vec::new(),
            closes: Vec::new(),
            removed: Vec::new(),
        }
    }

    /// The lot of the main track takes what waits: the requests of the commands (read only when
    /// `ModuleDemand::TRACKS` was raised), the birth prepared, the removals asked. Off a step:
    /// the lists grow only with births and removals asked.
    pub(crate) fn take(
        &mut self,
        board: &ModuleBoard,
        commands: &Registry,
        bundle: &mut ServiceBundle,
    ) {
        if board.take(ModuleDemand::TRACKS) {
            let closes = &mut self.closes;
            board.take_track_closes(&mut |track| closes.push(track));
        }
        if let Some(prepared) = self.out.pop() {
            self.preparing = None;
            match prepared.made {
                Ok(_) => self.ready.push(prepared),
                Err(code) => opened(commands, prepared.ticket, NO_TRACK, Some(code)),
            }
        }
        for prepared in self.ready.drain(..) {
            if let Ok((birth, target)) = prepared.made {
                bundle.births.push(birth);
                self.carried.push(Carried {
                    ticket: prepared.ticket,
                    name: prepared.name,
                    target,
                });
            }
        }
        bundle
            .removals
            .extend(self.closes.drain(..).map(TrackRemoval::new));
    }

    /// The lot of the main track is back with `bundle`, the host home: each world born is held,
    /// each birth refused said; each removal refused said; each world of a track removed
    /// meanwhile let go.
    pub(crate) fn back(
        &mut self,
        host: &mut ModuleHost,
        commands: &Registry,
        bundle: &ServiceBundle,
    ) {
        for (birth, carried) in bundle.births.iter().zip(self.carried.drain(..)) {
            match (&birth.refused, birth.place) {
                (None, Some(place)) => {
                    // A world of a track removed that the host still holds: let go before the
                    // world born at its place is held.
                    if host.holds_world_graph(place) {
                        host.release_world_graph(place);
                    }
                    let held = host.hold_world_graph(place, carried.target).err();
                    if let Some(name) = carried.name {
                        self.names.push((place, name));
                    }
                    if let Some(refused) = &held {
                        t3dd_journal::journal!(
                            warn,
                            "engine",
                            "the world born on the track {} is not held by the host ({}): its graph of steps does not follow its waits",
                            place,
                            refused.code.as_str()
                        );
                    }
                    opened(
                        commands,
                        carried.ticket,
                        u64::from(place.to_raw()),
                        held.map(|refused| refused.code),
                    );
                }
                (refused, _) => opened(
                    commands,
                    carried.ticket,
                    NO_TRACK,
                    Some(refused.as_ref().map_or(
                        t3dd_frame::service::codes::BIRTH_OUTSIDE_MAIN_SERVICE,
                        |error| error.code,
                    )),
                ),
            }
        }
        for removal in &bundle.removals {
            if let Some(refused) = &removal.refused {
                closed(commands, removal.track, Some(refused.code));
            }
        }
        self.let_go(host, commands);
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

    /// Lets go of the worlds of the tracks removed, the host home.
    fn let_go(&mut self, host: &mut ModuleHost, commands: &Registry) {
        for track in self.removed.drain(..) {
            host.release_world_graph(track);
            self.names.retain(|(named, _)| *named != track);
            closed(commands, track, None);
        }
    }

    /// Whether a track that lives, or a birth on its way, holds `name`.
    fn name_taken(&self, name: NameKey) -> bool {
        name == self.main_name
            || self.names.iter().any(|(_, held)| *held == name)
            || self.preparing == Some(Some(name))
            || self
                .ready
                .iter()
                .any(|prepared| prepared.name == Some(name))
            || self
                .carried
                .iter()
                .any(|carried| carried.name == Some(name))
    }

    /// The preparation of the next birth asked, when none is in flight, the host home: its
    /// identity reserved and the target of its graphs taken now. `None` when nothing waits. A
    /// birth whose name a living track holds is refused, said, and the next one taken; a host
    /// that builds no graph refuses the birth, said.
    pub(crate) fn next_job(
        &mut self,
        host: &ModuleHost,
        board: &Arc<ModuleBoard>,
        recipes: &Arc<RecipeCompiler>,
    ) -> Option<PrepareJob> {
        if self.preparing.is_some() {
            return None;
        }
        let ask = loop {
            let ask = self.waiting.take().or_else(|| self.asks.next())?;
            match ask.name {
                Some(name) if self.name_taken(name) => {
                    opened(
                        &recipes.commands,
                        ask.ticket,
                        NO_TRACK,
                        Some(TRACK_NAME_TAKEN),
                    );
                }
                _ => break ask,
            }
        };
        let shown = match ask.name.map(|name| t3dd_collections::intern(name.as_str())) {
            Some(Ok(shown)) => shown,
            Some(Err(refused)) => {
                opened(
                    &recipes.commands,
                    ask.ticket,
                    NO_TRACK,
                    Some(refused.code()),
                );
                return None;
            }
            None => self.unnamed,
        };
        let reserved = WorldId::reserve();
        let Some(target) = host.birth_target(reserved.id(), self.rules.authority_check) else {
            opened(
                &recipes.commands,
                ask.ticket,
                NO_TRACK,
                Some(t3dd_module::codes::WORLD_NOT_HELD),
            );
            return None;
        };
        self.waiting = Some(ask);
        Some(PrepareJob {
            ticket: ask.ticket,
            name: ask.name,
            reserved,
            target,
            rules: self.rules,
            spec: TrackSpec {
                name: shown,
                rate: ask.rate.unwrap_or(self.spec.rate),
                ..self.spec
            },
            recipes: Arc::clone(recipes),
            out: Arc::clone(&self.out),
            board: Arc::clone(board),
        })
    }

    /// The preparation of the birth taken was posted: in flight until its end is taken.
    pub(crate) fn posted(&mut self) {
        self.preparing = Some(self.waiting.take().and_then(|ask| ask.name));
    }

    /// The preparation of the birth taken was refused for good: the birth is said refused.
    pub(crate) fn refused(&mut self, commands: &Registry, code: ErrorCode) {
        if let Some(ask) = self.waiting.take() {
            opened(commands, ask.ticket, NO_TRACK, Some(code));
        }
    }
}

/// The head of the hash of `code`: how a code travels in an event; 0 for none.
fn code_head(code: Option<ErrorCode>) -> u64 {
    code.map_or(0, |code| {
        ContentHash::of(code.as_str().as_bytes()).head_word()
    })
}

/// Says the end of the birth `ticket`: the track born, or `NO_TRACK`, and the code of a refusal.
fn opened(commands: &Registry, ticket: u64, track: u64, refused: Option<ErrorCode>) {
    if let Some(code) = refused {
        t3dd_journal::journal!(
            warn,
            "engine",
            "the birth {} asked by world.track.open was refused: {}",
            ticket,
            code.as_str()
        );
    }
    if let Some(topic) = commands.topic(OPENED.name) {
        let _told = commands.emit(
            topic,
            MAIN_TRACK,
            TickIndex(0),
            InvocationId::NONE,
            [ticket, track, code_head(refused), 0, 0, 0],
        );
    }
}

/// Says the end of the removal of `track`: removed, or refused with its code.
fn closed(commands: &Registry, track: TrackId, refused: Option<ErrorCode>) {
    if let Some(code) = refused {
        t3dd_journal::journal!(
            warn,
            "engine",
            "the removal of the track {} asked by world.track.close was refused: {}",
            track,
            code.as_str()
        );
    }
    if let Some(topic) = commands.topic(CLOSED.name) {
        let _told = commands.emit(
            topic,
            MAIN_TRACK,
            TickIndex(0),
            InvocationId::NONE,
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
}
