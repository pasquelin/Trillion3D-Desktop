//! The graph of a step: its template and phases, the two nodes of the boundary and the closing
//! node, the state of the boundary of a track, the variants of the template, and the hook of end
//! of the lots of steps.
//!
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7, §3.15, §3.16.
//!
//! - **One graph per step, re-armed.** The template orders the phases `boundary`,
//!   `simulate`, `react`, `publish` and `send`: node 1 (boundary and clock, exclusive), node 2
//!   (the reads of the boundary, parallel) for a template that plays the commands of its
//!   tracks, the systems of `simulate`, after node 2, the point of application after them
//!   (`t3dd_ecs::apply_nodes`), the systems of `react`, their point of application, the systems
//!   of `publish` and the nodes a variant places beside them, the systems of `send` (none
//!   without a module that sends: the phase costs nothing), and node 10 (the closing node,
//!   exclusive, final). Node 10 re-arms the graph for the next step of the lot, or gives the
//!   input back to the port.
//! - **A fixed order.** The rank of each node is its place in the template: phases in their
//!   order, the systems of a phase in the order their constraints and their declaration give,
//!   the passes of a family of sub-steps, or of a system declared in passes, one after the
//!   other. Nothing depends on the workers.
//! - **The world and the boundary come in the lot.** The input of a lot of steps is the
//!   track's `TrackLot`; the exclusive nodes of the world (`t3dd_ecs`) receive its world,
//!   through `OnWorld`. The table of the commands of the track, the history of its documents
//!   and the hook of its boundary travel in the lot too (`TrackBoundary`), never in the world.
//! - **One order of ranks at the boundary.** Node 1 plays the commands the systems sent at the
//!   step before, then the game actions and the calls of the surfaces, at the ranks that follow
//!   theirs, the same on every machine. A lot without a step gives its boundary the step still
//!   to open, and plays no game action: the ranks of two boundaries of one step (a lot without
//!   a step, then the lot that opens it) follow each other, so `(track, step, rank)` names one
//!   call.
//! - **Out of a step between two steps.** Node 1 does its work at the version of the boundary,
//!   then opens the step one version later (`World::open_step`); node 10 closes it
//!   (`World::written_in`). A pause is decided before the step opens: a lot with no step left
//!   ends at node 1, the world out of a step. A run that fails, or ends inside a step, leaves
//!   the step through the hook of end of the lots of steps (`World::abandon_step`), on the
//!   worker, before the lot comes back.
//! - **Compiled once.** A variant is chosen when the graph is compiled, never per step; the
//!   set of the nodes node 10 gives `written_in` (the systems placed, but the later passes of
//!   a family of sub-steps or of a system in passes) is made there too.

mod boundary;
mod clock;
mod close;
mod on_world;
mod phase;
mod reads;
mod resources;
mod state;
mod template;
#[cfg(test)]
pub(crate) mod tests;
mod variant;

#[cfg(feature = "rollback")]
pub(crate) use boundary::fault;
pub(crate) use boundary::{give_ends, play_calls};
pub(crate) use clock::{
    CLOCK_RELOADS, ClockWaits, FRAME_SLOTS, TRACK_CLOCK, Waiting, read_clock, whole,
};
pub(crate) use close::place_step_hooks;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use close::{TemplatePanicAsked, panic_a_template_node_once};
pub use on_world::OnWorld;
pub(crate) use on_world::lot_of;
pub use phase::PhaseName;
pub use reads::BoundaryDeadline;
pub use resources::STEP_RESOURCES;
pub use state::{BoundaryCommands, BoundarySettingsReader, TrackBoundary};
pub use template::FRAME_MODULE;
pub use template::{
    CompiledStep, OwnedStepSettings, OwnedStepTarget, STEP_GRAPH, StepBindRefused, StepGraph,
    StepSettings, StepSystem, StepTarget, StepTemplate,
};
pub use variant::{ActionFeed, ActionSource, PublishPolicy, SideNodes, StepVariant};

/// The codes of the domain `frame` that the graph of a step gives.
pub mod codes {
    t3dd_base::error_codes! {
        /// An exclusive node of a step received an input that is not the lot of a track.
        pub NODE_INPUT_NOT_LOT = "frame.node_input_not_lot";
        /// A system declares a phase the template of the step does not have.
        pub UNKNOWN_PHASE = "frame.unknown_phase";
        /// No system of the track has the name a command gives; a node of the template is none.
        pub UNKNOWN_SYSTEM = "frame.unknown_system";
        /// A predicted system, or one of the authority, is not switched while another world plays
        /// the same steps: the two worlds would diverge.
        pub SYSTEM_SWITCH_DIVERGES = "frame.system_switch_diverges";
        /// The constraints of order of the systems of a phase make a cycle.
        pub ORDER_CYCLE = "frame.order_cycle";
        /// A step closed past the room its slot reserved for the steps of a lot.
        pub SEGMENT_INDEX_FULL = "frame.segment_index_full";
        /// Node 1 found the list of returns of its track full with a version due: the list
        /// holds twice the mailbox, so it is a fault, never a version put off.
        pub RETURNS_FULL = "frame.returns_full";
        /// The lot of a track is out, in flight: what waits for it to be home is tried again
        /// when it comes back.
        pub TRACK_LOT_OUT = "frame.track_lot_out";
        /// A track whose graph of steps plays no command: its boundary has no table to open.
        pub TRACK_WITHOUT_COMMANDS = "frame.track_without_commands";
        /// An exclusive system of the phase `publish`, which would change the structure of the
        /// world at once, under what the systems of publication read in that phase. The graph is
        /// refused at its assembly; a change deferred by a system of the phase is not.
        pub STRUCTURE_IN_PUBLISH = "frame.structure_in_publish";
    }
}

/// The errors of the graph of a step, built off the frame.
pub(crate) mod errors {
    use t3dd_base::{EngineError, ErrorCode, HasErrorCode, MessageTemplate, message};
    use t3dd_ecs::EcsError;

    use super::codes;
    use super::phase::PhaseName;
    use crate::track::FrameError;

    /// The system `system`, of the phase `publish`, is exclusive: it would change the structure
    /// of the world at once
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A58.22).
    pub(crate) fn structure_in_publish(system: &'static str) -> FrameError {
        EngineError::new(
            codes::STRUCTURE_IN_PUBLISH,
            message!("the system {system} of the phase publish is exclusive: it would change the world at once, under the systems of publication, which read it as the step left it", system = system;
                     hint = "declare the system in the phase simulate or react, or make it a system with a deferred writer"),
        )
    }

    /// A system of a phase the template does not have.
    pub(crate) fn unknown_phase(system: &'static str, phase: &'static str) -> FrameError {
        EngineError::new(
            codes::UNKNOWN_PHASE,
            message!("the system {system} declares the phase {phase}, which the step does not have", system = system, phase = phase;
                     hint = "declare it in simulate, react, publish or send"),
        )
    }

    /// The constraints of order of a phase make a cycle through `system`.
    pub(crate) fn order_cycle(system: &'static str) -> FrameError {
        EngineError::new(
            codes::ORDER_CYCLE,
            message!("the constraints of order of the systems make a cycle through {system}", system = system;
                     hint = "remove one of the constraints after or before"),
        )
    }

    /// The template of the refusal of a constraint the order of the phases contradicts: a text
    /// built off the frame, which names four things.
    static ORDER_AGAINST_PHASES: MessageTemplate = MessageTemplate::checked(
        "{what}",
        &["what"],
        Some("remove the constraint, or declare the system in a phase the order allows"),
        None,
    );

    /// What a constraint the order of the phases contradicts aims at.
    pub(crate) enum Against {
        /// A system, by its name.
        System(&'static str),
        /// A module none of whose systems runs in the phase of the constraint, and all in
        /// phases the order contradicts.
        Module(&'static str),
    }

    /// The constraint of `system`, of the phase `phases.0`, to run after (`after`) or before
    /// what `against` names, of the phase `phases.1` (for a module, the nearest of its phases),
    /// which the order of the phases contradicts. Off the frame.
    pub(crate) fn order_against_phases(
        system: &'static str,
        against: &Against,
        after: bool,
        phases: (Option<PhaseName>, Option<PhaseName>),
    ) -> FrameError {
        let name = |phase: Option<PhaseName>| phase.map_or("", PhaseName::name);
        let (way, side) = if after {
            ("after", "later")
        } else {
            ("before", "earlier")
        };
        let other = name(phases.1);
        let target = match against {
            Against::System(target) => format!("the system {target}, of the {side} phase {other}"),
            Against::Module(module) => format!(
                "the module {module}, whose systems all run in {side} phases (the nearest: {other})"
            ),
        };
        let text = format!(
            "the constraints of order make a cycle: the system {system}, of the phase {phase}, runs {way} {target}: the order of the phases says the opposite",
            phase = name(phases.0),
        );
        built(codes::ORDER_CYCLE, &ORDER_AGAINST_PHASES, text)
    }

    /// The template of the refusal of a system ordered against its own module: a text built
    /// off the frame, which names the system and the module whole.
    static ORDER_OWN_MODULE: MessageTemplate = MessageTemplate::checked(
        "{what}",
        &["what"],
        Some("order the system against the other systems of its module by their names"),
        None,
    );

    /// The system `system` ordered after or before its own module `module`, which holds it.
    /// Off the frame.
    pub(crate) fn order_own_module(system: &'static str, module: &'static str) -> FrameError {
        let text = format!(
            "the constraints of order make a cycle: the system {system} runs after or before its own module {module}, which holds it"
        );
        built(codes::ORDER_CYCLE, &ORDER_OWN_MODULE, text)
    }

    /// An error of `code` said by `text`, built off the frame, with the hint of `template`.
    fn built(code: ErrorCode, template: &'static MessageTemplate, text: String) -> FrameError {
        EngineError::built(code, template, text, Vec::new())
    }

    /// A system that must run between two members of the family `family` of several passes,
    /// or a cycle inside it, through `system`.
    pub(crate) fn order_cycle_in_family(family: &'static str, system: &'static str) -> FrameError {
        EngineError::new(
            codes::ORDER_CYCLE,
            message!("the constraints of order make a cycle between the family {family} and the system {system}: a family of several passes runs as one block", family = family, system = system;
                     hint = "order the system before or after the whole family"),
        )
    }

    /// A family of several passes whose members `first` and `second` declare two phases.
    pub(crate) fn family_across_phases(
        family: &'static str,
        first: &'static str,
        second: &'static str,
    ) -> FrameError {
        EngineError::new(
            crate::family::codes::FAMILY_ACROSS_PHASES,
            message!("the family {family} has several passes, and its systems {first} and {second} declare two phases", family = family, first = first, second = second;
                     hint = "declare every system of a family of sub-steps in one phase"),
        )
    }

    /// The template of the refusal of a system by the world: a text built off the frame, which
    /// holds the reason the world gives whole.
    static SYSTEM_REFUSED: MessageTemplate =
        MessageTemplate::checked("{what}", &["what"], None, None);

    /// The template of the refusal of the declaration of a system when it is built: the same
    /// text, whose reason says what to change
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A57.11 (e)),
    /// and the hint that sends the author to it.
    static DECLARATION_REFUSED: MessageTemplate = MessageTemplate::checked(
        "{what}",
        &["what"],
        Some("the reason says what to change"),
        None,
    );

    /// A system the world refused to build or to gather in the graph of the step: its code and
    /// the reason the world gives, whole, for the author of the system. Off the frame.
    pub(crate) fn of_system(error: EcsError, system: &'static str) -> FrameError {
        let template = match error {
            EcsError::DeclarationRefused { .. } | EcsError::Refused { .. } => &DECLARATION_REFUSED,
            _ => &SYSTEM_REFUSED,
        };
        let text = format!(
            "the graph of the step could not be made: the system {system} is refused: {error}"
        );
        built(error.code(), template, text)
    }

    /// The lot of `track` is out: its boundary opens at home, between two of its lots.
    pub(crate) fn lot_not_home(track: t3dd_base::TrackId) -> FrameError {
        EngineError::new(
            codes::TRACK_LOT_OUT,
            message!("the lot of the track {track} is out: its boundary opens at home, between two of its lots", track = track.to_raw();
                     hint = "try again once the lot of the track is back"),
        )
    }

    /// The graph of steps of `track` plays no command: its boundary is never opened, so that no
    /// call to it waits for an answer that would never come.
    pub(crate) fn track_without_commands(track: t3dd_base::TrackId) -> FrameError {
        EngineError::new(
            codes::TRACK_WITHOUT_COMMANDS,
            message!("the graph of steps of the track {track} plays no command: its boundary has no table to open", track = track.to_raw();
                     hint = "make its template with StepTemplate::with_commands"),
        )
    }

    /// The table of the players of a track opened or born has no place for its player 0.
    pub(super) fn no_player_zero() -> FrameError {
        EngineError::new(
            t3dd_command::codes::TOO_MANY_PLAYERS,
            message!(
                "the table of the players of a track has no place for its player 0";
                hint = t3dd_base::joined_text!(
                    "give `",
                    t3dd_command::settings::names::COMMAND_PLAY_MAX_PLAYERS,
                    "` at least one player for the track"
                )
            ),
        )
    }

    /// The world of a track being born or opened refused what was asked of it: its code, and
    /// the whole text of its error.
    pub(crate) fn of_world(error: &EcsError) -> FrameError {
        EngineError::new(
            error.code(),
            message!(
                "the world of a track being born or opened refused it: {error}",
                error = error.to_string()
            ),
        )
    }

    /// An error of the world or of the scheduler, by its code, while a graph of the step is
    /// made.
    pub(crate) fn of_code(code: ErrorCode, what: &'static str) -> FrameError {
        EngineError::new(
            code,
            message!(
                "the graph of the step could not be made: {what} refused it ({code})",
                what = what,
                code = code.as_str()
            ),
        )
    }
}
