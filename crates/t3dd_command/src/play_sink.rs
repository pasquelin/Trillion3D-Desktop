//! The typed sink of the game actions (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md
//! §3.16): what node 1 lends the sampler of the inputs at the boundary of a step. Each action is
//! a command `play = input` that takes one of the four kinds of value of an input; its stamp is
//! set here as the gate sets it, and it joins the dated actions of its track, which the boundary
//! orders, admits and plays with the others.
//!
//! No JSON is read and nothing allocates: the envelopes, the arguments and the results are made
//! when the track is given its reserve, off the frame, and each comes back once its action is
//! over. Nobody waits for the answer of an action sampled, so none goes out: a refusal at the
//! push is told to the caller, one of the boundary is counted in its report.

use core::any::TypeId;

use t3dd_base::{PlayerId, TickIndex, TrackId, high_half, low_half, word_of_halves};
use t3dd_reflect::{Reflect, ValueToSerde, copy_value, value_as_mut};

use crate::boundary::TrackCommands;
use crate::decl::{CommandDecl, CommandId, PlayArgs, PlayKind};
use crate::envelope::{CallKind, Envelope};
use crate::ids::{Author, CallOrigin, InvocationId, SourceId};
use crate::play::{ButtonChange, PlayLimits, PlayStamp, SourceLeft, StampTarget};
use crate::registry::Registry;

/// A button, a key or a gesture: held or not.
#[crate::command_args]
#[reflect(name = "command.input_press", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputPress {
    /// Whether it is held.
    pub down: bool,
}

/// An input of one axis.
#[crate::command_args]
#[reflect(name = "command.input_scalar", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputScalar {
    /// Its value.
    pub value: f32,
}

/// An input of two axes.
#[crate::command_args]
#[reflect(name = "command.input_planar", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputPlanar {
    /// The value of the first axis.
    pub x: f32,
    /// The value of the second axis.
    pub y: f32,
}

/// A relative motion, over the step.
#[crate::command_args]
#[reflect(name = "command.input_motion", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputMotion {
    /// The motion along the first axis.
    pub dx: f32,
    /// The motion along the second axis.
    pub dy: f32,
}

/// Why the sink refuses an action: it is played nowhere.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PlayRefusal {
    /// The command is not a game action that takes one of the four kinds of value.
    NotAnInput,
    /// The value is not of the kind the command takes, names another command, or is no finite
    /// number, which the gate refuses as well.
    WrongValue,
    /// More sources than the track has places for.
    TooManySources,
    /// The dated actions of the track, or its reserve, are full.
    Full,
}

/// Where the sampler of the inputs writes the actions of a step.
pub trait PlayActionSink {
    /// Writes an action of `command`, made by `source`, for the step of the boundary.
    ///
    /// # Errors
    ///
    /// Why the action is refused.
    fn push(
        &mut self,
        command: CommandId,
        source: SourceId,
        args: &dyn PlayArgs,
    ) -> Result<(), PlayRefusal>;
}

/// A source of actions sampled: its player and its next number.
#[derive(Clone, Copy)]
struct ActionSource {
    source: SourceId,
    player: PlayerId,
    seq: u32,
    /// Whether it played since its player took it.
    played: bool,
}

/// The sources of the actions sampled on a track, each with its player. A source not bound
/// plays for the first local player, as a source of the gate does.
pub struct ActionSources {
    rows: Vec<ActionSource>,
    places: usize,
    /// The sources that played, then ended or changed their player since the last step sampled: node 1
    /// lets the places of the buttons they hold go. Each played before that step: no more than `places`.
    left: Vec<SourceLeft>,
}

impl ActionSources {
    /// A table without a place; `follow` gives it those of a track.
    pub const fn new() -> Self {
        Self {
            rows: Vec::new(),
            places: 0,
            left: Vec::new(),
        }
    }

    /// Makes the places of `limits`: `command.play.seq_sources_per_player` for each of the
    /// `command.play.max_players` players. The sources held stay. Off the frame: it allocates.
    pub fn follow(&mut self, limits: &PlayLimits) {
        let wanted = limits
            .seq_sources_per_player
            .saturating_mul(limits.max_players);
        self.places = usize::try_from(wanted).unwrap_or(usize::MAX);
        self.rows
            .reserve_exact(self.places.saturating_sub(self.rows.len()));
        self.left
            .reserve_exact(self.places.saturating_sub(self.left.len()));
    }

    /// Binds `source` to `player`; false without a place left. Never allocates.
    pub fn bind(&mut self, source: SourceId, player: PlayerId) -> bool {
        let Some(row) = self.row(source) else {
            return false;
        };
        if row.player != player {
            row.player = player;
            if core::mem::take(&mut row.played) {
                self.leaves(source);
            }
        }
        true
    }

    /// Frees the place of a source that ended (a device taken away).
    pub fn end(&mut self, source: SourceId) {
        if let Some(rank) = self.rows.iter().position(|row| row.source == source)
            && self.rows.remove(rank).played
        {
            self.leaves(source);
        }
    }

    /// Notes that `source` leaves its player.
    fn leaves(&mut self, source: SourceId) {
        self.left.push(SourceLeft {
            source,
            before: None,
        });
    }

    /// The row of `source`, made for the first local player when it has none.
    fn row(&mut self, source: SourceId) -> Option<&mut ActionSource> {
        let rank = match self.rows.iter().position(|row| row.source == source) {
            Some(rank) => rank,
            None if self.rows.len() < self.places => {
                self.rows.push(ActionSource {
                    source,
                    player: PlayerId::FIRST_LOCAL,
                    seq: 0,
                    played: false,
                });
                self.rows.len() - 1
            }
            None => return None,
        };
        self.rows.get_mut(rank)
    }
}

impl Default for ActionSources {
    fn default() -> Self {
        Self::new()
    }
}

/// The value of an action, of one of the four kinds.
#[derive(Clone, Copy)]
enum ActionValue {
    Press(InputPress),
    Scalar(InputScalar),
    Planar(InputPlanar),
    Motion(InputMotion),
}

/// The kinds of value, in the order of their ranks.
#[derive(Clone, Copy)]
enum ActionKind {
    Press,
    Scalar,
    Planar,
    Motion,
}

/// Fixed (structure): how many kinds of value there are, one per variant of `ActionKind`.
const KINDS: usize = ActionKind::Motion as usize + 1;

impl ActionValue {
    /// The value of the arguments `args`, when they are of one of the four kinds.
    fn of(args: &dyn core::any::Any) -> Option<Self> {
        if let Some(value) = args.downcast_ref::<InputPress>() {
            return Some(Self::Press(*value));
        }
        if let Some(value) = args.downcast_ref::<InputScalar>() {
            return Some(Self::Scalar(*value));
        }
        if let Some(value) = args.downcast_ref::<InputPlanar>() {
            return Some(Self::Planar(*value));
        }
        let value = args.downcast_ref::<InputMotion>()?;
        Some(Self::Motion(*value))
    }

    /// The rank of the kind of the box `args`.
    fn kind_of(args: &dyn Reflect) -> Option<usize> {
        Self::of(args).map(Self::kind)
    }

    /// The rank of its kind.
    fn kind(self) -> usize {
        let kind = match self {
            Self::Press(_) => ActionKind::Press,
            Self::Scalar(_) => ActionKind::Scalar,
            Self::Planar(_) => ActionKind::Planar,
            Self::Motion(_) => ActionKind::Motion,
        };
        kind as usize
    }

    /// Whether each of its numbers is finite.
    fn is_finite(self) -> bool {
        match self {
            Self::Press(_) => true,
            Self::Scalar(InputScalar { value }) => value.is_finite(),
            Self::Planar(InputPlanar { x, y }) => x.is_finite() && y.is_finite(),
            Self::Motion(InputMotion { dx, dy }) => dx.is_finite() && dy.is_finite(),
        }
    }

    /// Its bits in one word: what the fixed record of the calls holds of it.
    fn to_word(self) -> u64 {
        match self {
            Self::Press(InputPress { down }) => u64::from(down),
            Self::Scalar(InputScalar { value }) => u64::from(value.to_bits()),
            Self::Planar(InputPlanar { x, y }) => word_of_halves(x.to_bits(), y.to_bits()),
            Self::Motion(InputMotion { dx, dy }) => word_of_halves(dx.to_bits(), dy.to_bits()),
        }
    }

    /// The value of its kind whose bits are `word` (`to_word`).
    fn read_word(self, word: u64) -> Self {
        let first = f32::from_bits(low_half(word));
        let second = f32::from_bits(high_half(word));
        match self {
            Self::Press(_) => Self::Press(InputPress { down: word != 0 }),
            Self::Scalar(_) => Self::Scalar(InputScalar { value: first }),
            Self::Planar(_) => Self::Planar(InputPlanar {
                x: first,
                y: second,
            }),
            Self::Motion(_) => Self::Motion(InputMotion {
                dx: first,
                dy: second,
            }),
        }
    }

    /// Writes the value in `args`, a box of its kind; false for a box of another.
    fn write(self, args: &mut dyn Reflect) -> bool {
        fn put<T: Reflect>(args: &mut dyn Reflect, value: T) -> bool {
            let Some(held) = value_as_mut::<T>(args) else {
                return false;
            };
            *held = value;
            true
        }
        match self {
            Self::Press(value) => put(args, value),
            Self::Scalar(value) => put(args, value),
            Self::Planar(value) => put(args, value),
            Self::Motion(value) => put(args, value),
        }
    }
}

/// What an action of `command` whose arguments are `args` does to a button; none for a value of
/// another kind.
pub(crate) fn button_of(command: CommandId, args: &dyn Reflect) -> Option<ButtonChange> {
    match ActionValue::of(args)? {
        ActionValue::Press(InputPress { down }) => Some(ButtonChange { command, down }),
        _ => None,
    }
}

/// The value of the arguments `args` of an action sampled, in one word; none for arguments of
/// another type.
pub(crate) fn word_of(args: &dyn Reflect) -> Option<u64> {
    ActionValue::of(args).map(ActionValue::to_word)
}

/// The canonical JSON of the arguments of `decl` whose value is `word` (`word_of`); none for a
/// command that takes no value of an input. Off the frame.
pub(crate) fn json_of(decl: &CommandDecl, word: u64) -> Option<String> {
    let mut args = decl.args.default_value?();
    let value = ActionValue::of(args.as_ref())?.read_word(word);
    if !value.write(args.as_mut()) {
        return None;
    }
    serde_json::to_string(&ValueToSerde(args.as_ref())).ok()
}

/// A command the sink takes: the rank of the kind of its value, the rank of its result.
struct ActionCommand {
    command: CommandId,
    kind: usize,
    result: usize,
}

/// The free boxes of one type of result, and the value each is set back to.
struct ResultBoxes {
    of: TypeId,
    blank: Box<dyn Reflect>,
    free: Vec<Box<dyn Reflect>>,
}

/// What the actions sampled on a track are written in, made off the frame: as many envelopes as
/// the actions a step admits, and those only a release may take past them (`releases_kept`), and a
/// box of arguments of each kind and of result of each type for each of them.
pub(crate) struct ActionReserve {
    /// The commands the sink takes, by rank.
    commands: Vec<ActionCommand>,
    args: [Vec<Box<dyn Reflect>>; KINDS],
    results: Vec<ResultBoxes>,
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
    )]
    free: Vec<Box<Envelope>>,
}

impl ActionReserve {
    /// The reserve of `places` actions of the commands of `registry`.
    fn new(registry: &Registry, places: usize) -> Self {
        let mut commands = Vec::new();
        let mut args: [Vec<Box<dyn Reflect>>; KINDS] = core::array::from_fn(|_| Vec::new());
        let mut results: Vec<ResultBoxes> = Vec::new();
        for (rank, decl) in registry.decls().enumerate() {
            if decl.play != PlayKind::Input {
                continue;
            }
            let (Some(make_args), Some(make_result), Ok(command)) = (
                decl.args.default_value,
                decl.result.default_value,
                u32::try_from(rank).map(CommandId),
            ) else {
                continue;
            };
            let Some(kind) = ActionValue::kind_of(make_args().as_ref()) else {
                continue;
            };
            if args[kind].is_empty() {
                args[kind].extend((0..places).map(|_| make_args()));
            }
            let blank = make_result();
            let of = type_of(blank.as_ref());
            let result = results
                .iter()
                .position(|boxes| boxes.of == of)
                .unwrap_or_else(|| {
                    results.push(ResultBoxes {
                        of,
                        blank,
                        free: (0..places).map(|_| make_result()).collect(),
                    });
                    results.len() - 1
                });
            commands.push(ActionCommand {
                command,
                kind,
                result,
            });
        }
        let places = if commands.is_empty() { 0 } else { places };
        Self {
            commands,
            args,
            results,
            free: (0..places).map(|_| Box::new(blank_envelope())).collect(),
        }
    }

    /// The ranks of the kind and of the result of `command`; none for a command it does not take.
    fn command(&self, command: CommandId) -> Option<(usize, usize)> {
        let rank = self
            .commands
            .binary_search_by_key(&command, |row| row.command)
            .ok()?;
        let row = self.commands.get(rank)?;
        Some((row.kind, row.result))
    }

    /// An envelope with its boxes, `value` written in its arguments and its result set back;
    /// none when a box is missing, those taken given back.
    fn take(&mut self, value: ActionValue, result: usize) -> Option<Box<Envelope>> {
        let mut envelope = self.free.pop()?;
        envelope.args = self.args[value.kind()].pop();
        envelope.result = self
            .results
            .get_mut(result)
            .and_then(|boxes| boxes.free.pop());
        let ready = envelope
            .args
            .as_deref_mut()
            .is_some_and(|args| value.write(args))
            && envelope.result.is_some();
        if ready {
            return Some(envelope);
        }
        self.give_back(envelope);
        None
    }

    /// Takes back the envelope of an action that is over, and its boxes; the result set back to
    /// its start here, so that what it held goes. A box it does not know is let go.
    pub(crate) fn give_back(&mut self, mut envelope: Box<Envelope>) {
        if let Some(args) = envelope.args.take()
            && let Some(kind) = ActionValue::kind_of(args.as_ref())
        {
            self.args[kind].push(args);
        }
        if let Some(mut result) = envelope.result.take() {
            let of = type_of(result.as_ref());
            if let Some(boxes) = self.results.iter_mut().find(|boxes| boxes.of == of)
                && copy_value(result.as_mut(), boxes.blank.as_ref()).is_ok()
            {
                boxes.free.push(result);
            }
        }
        self.free.push(envelope);
    }

    /// The actions it can still take, the places kept for the releases included.
    #[cfg(test)]
    pub(crate) fn free(&self) -> usize {
        self.free.len()
    }
}

/// An envelope of no call yet, as the reserve makes it.
fn blank_envelope() -> Envelope {
    Envelope::new(
        InvocationId::NONE,
        TrackId::MAIN,
        CallOrigin::Local,
        Author::FIRST_PERSON,
    )
}

/// The type of the value `value` holds.
fn type_of(value: &dyn Reflect) -> TypeId {
    let value: &dyn core::any::Any = value;
    value.type_id()
}

impl TrackCommands {
    /// Makes the reserve of the actions sampled on this track, for the commands of `registry`,
    /// the one the table was opened in: as many actions as a step admits, and the places kept for
    /// the releases. Off the frame.
    pub fn reserve_actions(&mut self, registry: &Registry) {
        let places = self
            .actions_of_a_step()
            .saturating_add(self.releases_kept());
        self.sampled = Some(Box::new(ActionReserve::new(registry, places)));
        self.left.reserve_exact(self.sources_kept);
    }

    /// The sink of the actions of the step `tick`, whose sources are those of `sources`; none
    /// for a table without a reserve (`reserve_actions`). Lent before the boundary of the step
    /// plays its game actions.
    pub fn action_sink<'a>(
        &'a mut self,
        tick: TickIndex,
        sources: &'a mut ActionSources,
    ) -> Option<StepActions<'a>> {
        self.sampled.as_ref()?;
        for left in sources.left.drain(..) {
            self.note_left(&left);
            self.left.push(left);
        }
        Some(StepActions {
            commands: self,
            sources,
            tick,
        })
    }
}

/// The sink node 1 lends for one step: it writes in the dated actions of the track.
pub struct StepActions<'a> {
    commands: &'a mut TrackCommands,
    sources: &'a mut ActionSources,
    tick: TickIndex,
}

impl PlayActionSink for StepActions<'_> {
    fn push(
        &mut self,
        command: CommandId,
        source: SourceId,
        args: &dyn PlayArgs,
    ) -> Result<(), PlayRefusal> {
        // A release takes the last places, which no other action does: a button is never left
        // held for want of a place.
        let release = matches!(
            ActionValue::of(args.as_any()),
            Some(ActionValue::Press(InputPress { down: false }))
        );
        let has_place = self.commands.has_place_for_an_action(release);
        let kept = if release {
            0
        } else {
            self.commands.releases_kept()
        };
        let reserve = self
            .commands
            .sampled
            .as_deref_mut()
            .ok_or(PlayRefusal::Full)?;
        let (kind, result) = reserve.command(command).ok_or(PlayRefusal::NotAnInput)?;
        let value = ActionValue::of(args.as_any())
            .filter(|value| value.kind() == kind && value.is_finite() && args.command() == command)
            .ok_or(PlayRefusal::WrongValue)?;
        if !has_place || reserve.free.len() <= kept {
            return Err(PlayRefusal::Full);
        }
        let row = self
            .sources
            .row(source)
            .ok_or(PlayRefusal::TooManySources)?;
        let mut envelope = reserve.take(value, result).ok_or(PlayRefusal::Full)?;
        // The number goes with an action written alone, as at the gate.
        let seq = row.seq;
        row.seq = seq.wrapping_add(1);
        let (made_args, made_result) = (envelope.args.take(), envelope.result.take());
        envelope.renew(
            InvocationId { source, seq },
            self.commands.track(),
            CallOrigin::Local,
            Author::FIRST_PERSON,
        );
        envelope.kind = CallKind::Sampled;
        envelope.command = Some(command);
        envelope.args = made_args;
        envelope.result = made_result;
        row.played = true;
        envelope.stamp = Some(PlayStamp {
            player: row.player,
            source,
            seq,
            target: StampTarget::tick(self.tick),
            origin: CallOrigin::Local,
            sub_step: 0,
            sampled: true,
            source_left: false,
        });
        self.commands.date(envelope);
        Ok(())
    }
}
