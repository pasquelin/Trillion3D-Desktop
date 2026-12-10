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

use t3dd_base::{ErrorCode, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, ContentHash};
use t3dd_command::{InvocationId, MAIN_TRACK, Registry};
use t3dd_ecs::{EcsRules, WorldId};
use t3dd_frame::conductor::{ServiceBundle, TrackRemoval};
use t3dd_frame::service::TrackBirth;
use t3dd_frame::step::OwnedStepTarget;
use t3dd_frame::track::TrackSpec;
use t3dd_module::{ModuleBoard, ModuleDemand, ModuleHost};

use super::source::RecipeCompiler;
use crate::engine_commands::tracks::{CLOSED, OPENED};

/// Fixed (structure): one preparation of a birth in flight, its end in one place.
const ONE_PREPARATION: core::num::NonZeroUsize = core::num::NonZeroUsize::MIN;

/// Fixed (format): the word of the track of `world.track.opened` for a birth refused.
const NO_TRACK: u64 = u64::MAX;

/// A birth prepared in the background: the number `world.track.open` gave it, and the birth
/// with the target its graphs were compiled for, or the code of its refusal.
pub(crate) struct Prepared {
    ticket: u64,
    made: Result<(TrackBirth, OwnedStepTarget), ErrorCode>,
}

/// What a preparation holds while it runs: at whatever end — its end, or a panic that unwinds —
/// an end is posted (none written: `task.job_panicked`), and the board told.
struct PrepareHold {
    ticket: u64,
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
                made,
            },
        );
        self.board.raise(ModuleDemand::TRACKS);
    }
}

/// The preparation of one birth, posted as a job of the background.
pub(crate) struct PrepareJob {
    ticket: u64,
    reserved: t3dd_ecs::ReservedWorldId,
    target: OwnedStepTarget,
    rules: EcsRules,
    spec: TrackSpec,
    recipes: Arc<RecipeCompiler>,
    out: Arc<BoundedQueue<Prepared>>,
    board: Arc<ModuleBoard>,
}

impl PrepareJob {
    /// The number of the birth it prepares.
    pub(crate) fn ticket(&self) -> u64 {
        self.ticket
    }

    /// Compiles the two graphs of the birth for the identity reserved, and makes the birth.
    pub(crate) fn run(self) {
        let Self {
            ticket,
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
            out,
            board,
            made: None,
        };
        let made = recipes
            .compile_birth(&target)
            .map(|graphs| {
                let birth = TrackBirth::new(reserved, (*target.types).clone(), rules, spec, graphs);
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
    target: OwnedStepTarget,
}

/// The births and the removals of the tracks of the facade.
pub(crate) struct WorldBirths {
    /// The rules every world born is made with: those of the main world.
    rules: EcsRules,
    /// The description of every track born: the rate and the step mode of the main track.
    spec: TrackSpec,
    /// The births asked, counted as the board counts them, last taken.
    asked: u64,
    /// The last birth whose preparation was posted, or ended without one.
    posted: u64,
    /// Whether a preparation is in flight.
    preparing: bool,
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
    /// The births of worlds of `rules`, on tracks described by `spec`.
    pub(crate) fn new(rules: EcsRules, spec: TrackSpec) -> Self {
        Self {
            rules,
            spec,
            asked: 0,
            posted: 0,
            preparing: false,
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
            self.asked = board.track_opens_asked();
            let closes = &mut self.closes;
            board.take_track_closes(&mut |track| closes.push(track));
        }
        if let Some(prepared) = self.out.pop() {
            self.preparing = false;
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
            closed(commands, track, None);
        }
    }

    /// The preparation of the next birth asked, when none is in flight, the host home: its
    /// identity reserved and the target of its graphs taken now. `None` when nothing waits; a
    /// host that builds no graph refuses the birth, said.
    pub(crate) fn next_job(
        &mut self,
        host: &ModuleHost,
        board: &Arc<ModuleBoard>,
        recipes: &Arc<RecipeCompiler>,
    ) -> Option<PrepareJob> {
        if self.preparing || self.posted >= self.asked {
            return None;
        }
        let ticket = self.posted.wrapping_add(1);
        let reserved = WorldId::reserve();
        let Some(target) = host.birth_target(reserved.id(), self.rules.authority_check) else {
            self.posted = ticket;
            opened(
                &recipes.commands,
                ticket,
                NO_TRACK,
                Some(t3dd_module::codes::WORLD_NOT_HELD),
            );
            return None;
        };
        Some(PrepareJob {
            ticket,
            reserved,
            target,
            rules: self.rules,
            spec: self.spec,
            recipes: Arc::clone(recipes),
            out: Arc::clone(&self.out),
            board: Arc::clone(board),
        })
    }

    /// The preparation of `ticket` was posted: in flight until its end is taken.
    pub(crate) fn posted(&mut self, ticket: u64) {
        self.posted = ticket;
        self.preparing = true;
    }

    /// The preparation of `ticket` was refused for good: the birth is said refused.
    pub(crate) fn refused(&mut self, commands: &Registry, ticket: u64, code: ErrorCode) {
        self.posted = ticket;
        opened(commands, ticket, NO_TRACK, Some(code));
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
