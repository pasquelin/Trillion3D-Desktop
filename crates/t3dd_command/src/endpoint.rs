//! A source of calls (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.9, §3.15): a connection of the entry
//! point, the interface, a script. It is owned by the thread that reads its calls, the one
//! writer of what is its own: the numbers of its calls and of its game actions, its scopes,
//! its bindings to players, the journal of its arguments, its keys of request kept, the
//! generation of the catalogue it saw first.

use core::hash::BuildHasher as _;
use core::sync::atomic::Ordering;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{SessionCounter, TrackId};
use t3dd_reflect::{Reflect, ValueToSerde};

use crate::codes;
use crate::decl::{CommandId, Effect};
use crate::envelope::{ArgsRef, ByteCounter, Envelope, Status};
use crate::error::CommandError;
use crate::gate::{CallRequest, CallTicket};
use crate::ids::{Author, AuthorId, AuthorKind, CallOrigin, InvocationId, SourceId};
use crate::play::PlayBindings;
use crate::registry::Registry;
use crate::settings::names;

/// The bit of the scope `admin`: the commands that touch the piloting itself.
const ADMIN_BIT: u16 = 1 << 8;
/// Fixed (structure): the characters kept of the name a client gives itself, shown to a person. Not a
/// setting: it bounds what a client not trusted yet may leave in the memory of the host; how much of
/// a name the person reads is her choice, in the editor (`editor.ask_text_ends_shown`).
const CLIENT_NAME_CHARS: usize = 64;
/// The bit of the scope `approve`: approving a confirmation.
const APPROVE_BIT: u16 = 1 << 9;
/// The bit of a call a person agreed to, work not saved lost by it: set by the gate alone, for that
/// one call.
const LOSS_AGREED_BIT: u16 = 1 << 10;

/// The scopes of a session: per class, granted, under confirmation, or neither; plus
/// `admin` and `approve` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2). One scale of rights for the
/// whole engine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Grants {
    granted: u16,
    confirm: u16,
}

impl Grants {
    /// The word of the scope `admin`, as a launch (`--grant`), a project's catalogue
    /// (`switch-scope`) and a surface's list of scopes write it beside the classes of effect.
    pub const ADMIN_SCOPE: &'static str = "admin";

    /// Nothing granted.
    pub const NONE: Self = Self {
        granted: 0,
        confirm: 0,
    };

    /// The internal call of the editor's interface: every class and `admin` granted, a person
    /// in front of it who approves, `destroy` and `external` under confirmation.
    pub const fn interface() -> Self {
        Self::NONE
            .grant_all()
            .grant_admin()
            .grant_approve()
            .under_confirmation(Effect::Destroy)
            .under_confirmation(Effect::External)
    }

    /// Every class granted.
    pub const fn grant_all(self) -> Self {
        let mut grants = self;
        let mut rank = 0;
        while rank < Effect::ALL.len() {
            grants = grants.grant(Effect::ALL[rank]);
            rank += 1;
        }
        grants
    }

    /// With `effect` granted, out of confirmation.
    pub const fn grant(self, effect: Effect) -> Self {
        Self {
            granted: self.granted | effect.bit(),
            confirm: self.confirm & !effect.bit(),
        }
    }

    /// With `effect` under confirmation: the command waits for a person.
    pub const fn under_confirmation(self, effect: Effect) -> Self {
        Self {
            granted: self.granted & !effect.bit(),
            confirm: self.confirm | effect.bit(),
        }
    }

    /// With `admin`.
    pub const fn grant_admin(self) -> Self {
        Self {
            granted: self.granted | ADMIN_BIT,
            ..self
        }
    }

    /// With `approve`: only for a person (the interface, a terminal); never given to MCP,
    /// HTTP, a socket out of a terminal, `--grant` or `link.connection.set_grants`.
    pub const fn grant_approve(self) -> Self {
        Self {
            granted: self.granted | APPROVE_BIT,
            ..self
        }
    }

    /// Without `approve`: what every grant given by an agent or an option passes through.
    pub const fn without_approve(self) -> Self {
        Self {
            granted: self.granted & !APPROVE_BIT,
            ..self
        }
    }

    /// Those of a call whose loss of work not saved a person agreed to.
    pub(crate) const fn with_loss_agreed(self) -> Self {
        Self {
            granted: self.granted | LOSS_AGREED_BIT,
            ..self
        }
    }

    /// Whether a person agreed that this call loses work not saved: what a command that does reads
    /// before it forgets any (`ControlCtx::caller_grants`). No setting nor launch gives it.
    pub const fn loss_agreed(self) -> bool {
        self.granted & LOSS_AGREED_BIT != 0
    }

    /// Whether `effect` is granted.
    pub const fn grants(self, effect: Effect) -> bool {
        self.granted & effect.bit() != 0
    }

    /// Whether `effect` waits for a person.
    pub const fn confirms(self, effect: Effect) -> bool {
        self.confirm & effect.bit() != 0
    }

    /// Whether a call of the class `effect` is admitted: `Some(false)` granted, `Some(true)`
    /// granted once a person confirms it, `None` refused. The one reading of a class against the
    /// grants, for the gate and the commands whose class follows from their arguments.
    pub const fn admits(self, effect: Effect) -> Option<bool> {
        if self.grants(effect) {
            Some(false)
        } else if self.confirms(effect) {
            Some(true)
        } else {
            None
        }
    }

    /// `admits` for a command whose class follows from its arguments: `Ok(false)` granted,
    /// `Ok(true)` under confirmation.
    ///
    /// # Errors
    ///
    /// The class is not granted (`command.permission_denied`): the refusal names it.
    pub fn admitted(self, effect: Effect) -> Result<bool, CommandError> {
        self.admits(effect).ok_or_else(|| {
            CommandError::new(
                codes::PERMISSION_DENIED,
                t3dd_base::message!(
                    "this session is not granted the class {class} this call needs",
                    class = effect.as_str()
                ),
            )
        })
    }

    /// Whether `admin` is granted.
    pub const fn admin(self) -> bool {
        self.granted & ADMIN_BIT != 0
    }

    /// Whether `approve` is granted.
    pub const fn approve(self) -> bool {
        self.granted & APPROVE_BIT != 0
    }

    /// What separates the scopes of a launch (`--grant`).
    pub const LAUNCH_SCOPE_SEPARATOR: &'static str = ",";

    /// The scopes a launch grants by the value `value` of `--grant`: each word between
    /// [`Self::LAUNCH_SCOPE_SEPARATOR`]s, trimmed, empty ones skipped, with the scope it grants
    /// (`Self::launch_scope`). The one reading of such a value: the facade grants it, the
    /// tool checks that the caller of `host.launch` holds it.
    pub fn launch_scopes(value: &str) -> impl Iterator<Item = (&str, Option<Self>)> + '_ {
        value
            .split(Self::LAUNCH_SCOPE_SEPARATOR)
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .map(|word| (word, Self::launch_scope(word)))
    }

    /// The scope a launch grants by the word `word`: a class of effect by its name, or `admin`
    /// ([`Self::ADMIN_SCOPE`]), alone; `None` for any other word, `approve` included.
    fn launch_scope(word: &str) -> Option<Self> {
        match Effect::parse(word) {
            Some(effect) => Some(Self::NONE.grant(effect)),
            None if word == Self::ADMIN_SCOPE => Some(Self::NONE.grant_admin()),
            None => None,
        }
    }

    /// With every scope `scope` grants granted too, a class out of confirmation: the classes,
    /// `admin`, and `approve` as well when `scope` holds it (a caller that must not pass it on
    /// follows with [`Self::without_approve`]).
    pub const fn with(self, scope: Self) -> Self {
        Self {
            granted: self.granted | scope.granted,
            confirm: self.confirm & !scope.granted,
        }
    }

    /// The scopes both `self` and `asked` allow: a class is granted when both grant it, waits for a
    /// person when one of the two asks it, and is refused when one of the two refuses it.
    pub const fn within(self, asked: Self) -> Self {
        let granted = self.granted & asked.granted;
        Self {
            granted,
            confirm: (self.granted | self.confirm) & (asked.granted | asked.confirm) & !granted,
        }
    }

    /// The words of the scopes granted, then of the classes that wait for a person; `approve` has
    /// none, no program asks it.
    pub fn words(self) -> (Vec<&'static str>, Vec<&'static str>) {
        let of = |admitted: bool| {
            Effect::ALL
                .iter()
                .filter(move |effect| self.admits(**effect) == Some(admitted))
                .map(|effect| effect.as_str())
        };
        let admin = self.admin().then_some(Self::ADMIN_SCOPE);
        (of(false).chain(admin).collect(), of(true).collect())
    }

    /// The scopes said by [`Self::words`]; `None` when a word is not one of a scope, `approve`
    /// included.
    pub fn from_words<'w>(
        granted: impl IntoIterator<Item = &'w str>,
        confirmed: impl IntoIterator<Item = &'w str>,
    ) -> Option<Self> {
        let mut grants = Self::NONE;
        for word in confirmed {
            grants = grants.under_confirmation(Effect::parse(word)?);
        }
        for word in granted {
            grants = grants.with(Self::launch_scope(word)?);
        }
        Some(grants)
    }

    /// Whether every scope `scope` grants is granted here.
    pub const fn holds(self, scope: Self) -> bool {
        self.granted & scope.granted == scope.granted
    }
}

/// A journal of the arguments of one source: canonical JSON, written by the thread that
/// read them, off the frame; when full, the oldest arguments go, and an export says so.
///
/// A ring of bytes: an argument is written at the absolute position `end`, at
/// `end % capacity` in the ring; one that would cross the end of the ring starts at its
/// beginning, the tail left unused. Writing takes only the room asked, never moves what is
/// kept. An argument is still kept while fewer than `capacity` bytes were written since it.
#[derive(Debug, Default)]
pub(crate) struct ArgsLog {
    bytes: Vec<u8>,
    /// The absolute position of the next byte written.
    end: u64,
    /// The absolute position the ring started at, at its last allocation: what was written
    /// before is lost.
    floor: u64,
    capacity: usize,
    /// Made whole at once, at its capacity, so that it never grows again: the ring of a source
    /// that keeps envelopes, made whole ahead of its calls by [`ArgsLog::make_whole_at`], or at
    /// its next write once its reserve is made at a first give back.
    whole: bool,
    /// The calls applied whose arguments were not kept: the serializer refused them, or wrote
    /// them otherwise the second time. Only a fault of the reflection of a type does that (an
    /// enumeration without its variant, a wrapper without its field): arguments read from JSON
    /// and typed arguments are checked first, a float that is not finite refused at the gate,
    /// so that no call of a sound type reaches it.
    not_kept: u64,
}

impl ArgsLog {
    /// Follows `session.args_log_bytes` (`capacity`): a new ring when the setting changed, what
    /// it held lost.
    fn follow(&mut self, capacity: u64) {
        let capacity = usize::try_from(capacity).unwrap_or(usize::MAX);
        if capacity != self.capacity {
            self.bytes = Vec::new();
            self.capacity = capacity;
            self.floor = self.end;
        }
    }

    /// Where an argument of `len` bytes goes, `len` within the ring: its absolute position and
    /// its place in the ring. A tail too short is left: the argument starts the next turn.
    fn place_of(&self, len: usize) -> (u64, usize) {
        let ring = u64::try_from(self.capacity).unwrap_or(u64::MAX);
        let at = self.end;
        let place = usize::try_from(at % ring).unwrap_or(0);
        if place + len > self.capacity {
            (at + ring - u64::try_from(place).unwrap_or(0), 0)
        } else {
            (at, place)
        }
    }

    /// Makes the ring hold `place..place + len`: grown up to it on its first turn, never past
    /// its capacity; or, for a ring kept whole, made whole again after a change of its capacity.
    fn make_room(&mut self, place: usize, len: usize) {
        if self.whole {
            self.make_whole();
        } else if place + len > self.bytes.len() {
            self.bytes.resize(place + len, 0);
        }
    }

    /// Makes the ring whole, once: one allocation of zeros, whose pages the system fills only
    /// at their first touch, and what the ring held copied at its start. Never a fill of zeros
    /// over the whole capacity, which would touch every page during a call.
    fn make_whole(&mut self) {
        if self.bytes.len() >= self.capacity {
            return;
        }
        let mut whole = vec![0; self.capacity];
        whole[..self.bytes.len()].copy_from_slice(&self.bytes);
        self.bytes = whole;
    }

    /// Makes the ring whole ahead of the calls of a source that keeps envelopes, at
    /// `session.args_log_bytes` (`capacity`): out of the path of a call.
    pub(crate) fn make_whole_at(&mut self, capacity: u64) {
        self.whole = true;
        self.follow(capacity);
        self.make_whole();
    }

    /// The reference of `len` bytes written at `at`, the end moved past them.
    fn written(&mut self, at: u64, len: usize) -> ArgsRef {
        let len = t3dd_base::saturated_u32(len);
        self.end = at + u64::from(len);
        ArgsRef { at, len }
    }

    /// Writes `args`, a copy made already (the arguments of a command that carries nested
    /// arguments). The ring follows `session.args_log_bytes` (`capacity`).
    pub(crate) fn write(&mut self, args: &[u8], capacity: u64) -> ArgsRef {
        self.follow(capacity);
        let len = args.len();
        if len == 0 || len > self.capacity {
            return ArgsRef::default();
        }
        let (at, place) = self.place_of(len);
        self.make_room(place, len);
        self.bytes[place..place + len].copy_from_slice(args);
        self.written(at, len)
    }

    /// Writes the canonical JSON of `args` in its place, without a copy aside and without an
    /// allocation once the ring is made (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): the
    /// same serializer twice, first into a counter, then into the place of the length counted.
    /// Nothing is written, nor any kept entry touched, for arguments empty or longer than the
    /// ring. Arguments the serializer refuses, or writes otherwise the second time, are not
    /// kept, and are counted; the place of a second pass is used all the same.
    pub(crate) fn write_with(&mut self, capacity: u64, args: &dyn Reflect) -> ArgsRef {
        self.follow(capacity);
        let mut counter = ByteCounter::unbounded();
        if serde_json::to_writer(&mut counter, &ValueToSerde(args)).is_err() {
            self.not_kept = self.not_kept.saturating_add(1);
            return ArgsRef::default();
        }
        let len = usize::try_from(counter.bytes).unwrap_or(usize::MAX);
        if len == 0 || len > self.capacity {
            return ArgsRef::default();
        }
        let (at, place) = self.place_of(len);
        self.make_room(place, len);
        let mut slot = ArgsSlot {
            out: &mut self.bytes[place..place + len],
            written: 0,
            short: false,
        };
        let wrote = serde_json::to_writer(&mut slot, &ValueToSerde(args)).is_ok();
        let exact = wrote && !slot.short && slot.written == len;
        let reference = self.written(at, len);
        if exact {
            reference
        } else {
            self.not_kept = self.not_kept.saturating_add(1);
            ArgsRef::default()
        }
    }

    /// The arguments at `reference`, when still kept.
    pub(crate) fn read(&self, reference: ArgsRef) -> Option<&[u8]> {
        let ring = u64::try_from(self.capacity).ok()?;
        let len = u64::from(reference.len);
        if len == 0
            || ring == 0
            || reference.at < self.floor
            || reference.at + len > self.end
            || self.end > reference.at + ring
        {
            return None;
        }
        let place = usize::try_from(reference.at % ring).ok()?;
        self.bytes
            .get(place..place + usize::try_from(reference.len).ok()?)
    }
}

/// The place of the arguments of one call in the ring, as a writer that never fails: it copies
/// what fits and keeps a lack of room to itself, so that the serializer never makes its error
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
struct ArgsSlot<'a> {
    out: &'a mut [u8],
    written: usize,
    /// More was given than the place holds.
    short: bool,
}

impl std::io::Write for ArgsSlot<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let taken = buf.len().min(self.out.len() - self.written);
        self.out[self.written..self.written + taken].copy_from_slice(&buf[..taken]);
        self.written += taken;
        self.short |= taken < buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the reserve of envelopes of a source counted (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): a copy, of numbers the source writes alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReserveCounts {
    /// The envelopes it keeps now.
    pub kept: u32,
    /// The calls that took an envelope of their own command.
    pub hits: u64,
    /// The calls, once the reserve is made, that took none of their command: an envelope of
    /// another command, its boxes made again, or a new one.
    pub misses: u64,
    /// The envelopes given back and let go: of another source, or past the reserve.
    pub dropped: u64,
    /// The calls applied whose arguments the journal of the source did not keep, the
    /// serializer having refused them: a fault of the reflection of their type, never a value
    /// (the gate refuses a float that is not finite first).
    pub args_not_kept: u64,
}

/// The envelopes a source keeps for its next calls (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): at most `command.local.envelope_reserve`, each with the boxes of its last
/// command. A list of a fixed capacity, made ahead by [`CallSource::reserve_envelopes`], or
/// at the first give back with one place, which the next call takes to the setting; never
/// grown by a give back. Never made for a source that gives nothing back, whose call reads one
/// word of it: its capacity (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1, line D16).
#[derive(Default)]
pub(crate) struct EnvelopeReserve {
    #[expect(
        clippy::vec_box,
        reason = "the box of a call is what crosses the queues: kept whole, it goes out again without an allocation"
    )]
    kept: Vec<Box<Envelope>>,
    /// `command.local.envelope_reserve`, as the gate last read it for a call of this source:
    /// read only once the reserve is made.
    most: u32,
    /// Whether the reserve has had the setting (`most`): made by `reserve_envelopes`, or taken
    /// to the setting by the first call after a first give back. Until then, a reserve of one
    /// place.
    sized: bool,
    hits: u64,
    misses: u64,
    dropped: u64,
}

impl EnvelopeReserve {
    /// An envelope kept, for a call of `command`: one of that command, found in at most as many
    /// comparisons as envelopes kept. Else, while the reserve has room, none: the gate makes a
    /// new one, which comes back to the reserve, so that each command of a gesture ends with
    /// its own. Only a full reserve gives another command's, the one kept the longest, its
    /// boxes let go. A name the index does not know takes nothing. The order of the list is
    /// the order of the give backs, the oldest first. A reserve made counts the call, a hit or
    /// a miss. The envelope is made new by the gate.
    pub(crate) fn take(
        &mut self,
        command: Option<crate::decl::CommandId>,
    ) -> Option<Box<Envelope>> {
        if self.kept.capacity() == 0 {
            return None;
        }
        let Some(command) = command else {
            // A name the index does not know: a miss, nothing taken.
            self.misses = self.misses.saturating_add(1);
            return None;
        };
        if let Some(envelope) = self.take_of(command) {
            self.hits = self.hits.saturating_add(1);
            return Some(envelope);
        }
        self.misses = self.misses.saturating_add(1);
        if !self.is_full() {
            return None;
        }
        // The boxes of another command go: the call makes its own, which stay its command's.
        self.take_oldest_emptied(Some(command))
    }

    /// The envelope of `command` kept, taken out in order: the oldest stays first.
    fn take_of(&mut self, command: crate::decl::CommandId) -> Option<Box<Envelope>> {
        let at = self
            .kept
            .iter()
            .position(|envelope| envelope.command == Some(command))?;
        Some(self.kept.remove(at))
    }

    /// The envelope kept the longest, its boxes emptied but kept, made boxes of `of`: what its
    /// next call fills, kept at its give back (`keep`); none from an empty reserve.
    fn take_oldest_emptied(&mut self, of: Option<crate::decl::CommandId>) -> Option<Box<Envelope>> {
        if self.kept.is_empty() {
            return None;
        }
        let mut oldest = self.kept.remove(0);
        if let Some(boxes) = oldest.kept.as_deref_mut() {
            boxes.empty_for(of);
        }
        Some(oldest)
    }

    /// An envelope kept, for a spare of a track (`TrackInbound::top_up_spares`): what a call
    /// held gave back past the call itself. Only from a reserve full but for the envelope the
    /// call the gate admits just took, whose give backs would let its oldest go: a reserve with
    /// more room keeps all that comes back, and the gate makes a box. One of `command`, the
    /// command a call held most likely has, its boxes whole, so that the end of that call,
    /// given back, keeps them; else the one kept the longest, its boxes emptied. Made new here,
    /// on the thread of the caller, so that what it held never goes at the boundary. Counts
    /// neither a hit nor a miss.
    pub(crate) fn spare(
        &mut self,
        command: Option<crate::decl::CommandId>,
    ) -> Option<Box<Envelope>> {
        if self.kept.len() + 1 < self.places() {
            return None;
        }
        let (mut spare, of) = match command.and_then(|command| self.take_of(command)) {
            Some(whole) => (whole, command),
            // Its boxes are of no command now.
            None => (self.take_oldest_emptied(None)?, None),
        };
        spare.make_spare(of);
        Some(spare)
    }

    /// Keeps `envelope`, read by its caller: its arguments, its result and its key of request go
    /// back to its kept boxes, made at its first give back. A full reserve lets its oldest
    /// envelope go, counted, and keeps the one that comes back, the one a gesture calls again;
    /// a reserve of no place (`most` at 0) lets the envelope go, counted. The reserve is made at
    /// the first give back, at `most` places; a smaller `most` lets the oldest past it go, a
    /// greater waits for [`CallSource::reserve_envelopes`].
    fn keep(&mut self, mut envelope: Box<Envelope>) {
        if self.kept.capacity() == 0 {
            if self.sized {
                // A reserve of no place (`most` at 0): the envelope goes.
                self.dropped = self.dropped.saturating_add(1);
                return;
            }
            // The first give back, the setting not read yet: one place, which the next call
            // takes to the setting (`follow`).
            self.kept = Vec::with_capacity(1);
        }
        self.let_go_past(self.places());
        if self.is_full() {
            self.dropped = self.dropped.saturating_add(1);
            if self.kept.is_empty() {
                return;
            }
            self.kept.remove(0);
        }
        // What a provider outside the host answered, megabytes perhaps, goes with the answer.
        #[cfg(feature = "federation")]
        {
            envelope.relayed = None;
        }
        let command = envelope.command;
        let boxes = envelope.kept.get_or_insert_with(Box::default);
        if boxes.of != command {
            // Boxes of another command, or new: emptied here, never at a boundary.
            boxes.empty_for(command);
        }
        // The key goes back to the room of a key, the larger kept: the room a spare brought to
        // the end of a call held, which the next spare made of this envelope finds whole.
        if let Some(mut key) = envelope.request_key.take()
            && key.capacity() > boxes.key.capacity()
        {
            key.clear();
            boxes.key = key;
        }
        if let Some(args) = envelope.args.take() {
            boxes.args = Some(args);
        }
        if let Some(result) = envelope.result.take() {
            boxes.result = Some(result);
        }
        self.kept.push(envelope);
    }

    /// The envelopes the reserve keeps at most: `most` within its places, or its places while
    /// it has not had the setting.
    fn places(&self) -> usize {
        let most = usize::try_from(self.most).unwrap_or(usize::MAX);
        if self.sized {
            most.min(self.kept.capacity())
        } else {
            self.kept.capacity()
        }
    }

    /// Whether the reserve holds as many envelopes as it may: a give back lets the oldest go,
    /// and a call of another command takes the oldest.
    fn is_full(&self) -> bool {
        self.kept.len() >= self.places()
    }

    /// Whether the reserve is made: one word read, all a source that gives nothing back pays.
    pub(crate) fn is_made(&self) -> bool {
        self.kept.capacity() > 0
    }

    /// Follows `command.local.envelope_reserve` as the gate reads it for a call of a source
    /// whose reserve is made: a smaller value takes effect at the next give back; the first
    /// reading after a first give back makes the reserve at its value.
    pub(crate) fn follow(&mut self, most: u32) {
        if self.sized {
            self.most = most;
        } else {
            self.make(most);
        }
    }

    /// Lets go, and counts, the oldest envelopes kept past `most`: the most recent stay.
    fn let_go_past(&mut self, most: usize) {
        let over = self.kept.len().saturating_sub(most);
        self.kept.drain(..over);
        self.dropped = self
            .dropped
            .saturating_add(u64::try_from(over).unwrap_or(u64::MAX));
    }

    /// Makes the reserve at `most` places: a reserve of another capacity is made again, what
    /// it held kept as far as it holds, the rest let go and counted.
    fn make(&mut self, most: u32) {
        self.most = most;
        self.sized = true;
        let places = usize::try_from(most).unwrap_or(usize::MAX);
        if self.kept.capacity() == places {
            return;
        }
        self.let_go_past(places);
        let mut made = Vec::with_capacity(places);
        made.append(&mut self.kept);
        self.kept = made;
    }
}

#[cfg(test)]
std::thread_local! {
    /// The readings of `command.local.envelope_reserve` on this thread, for the tests that
    /// prove a source that gives nothing back never reads it.
    pub(crate) static RESERVE_READS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// A key of request a source holds (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.3): in flight while its first
/// call is not answered, then kept with the answer its call gave.
pub(crate) struct KeyEntry {
    /// The hash of the key, compared before the key.
    pub(crate) hash: u64,
    pub(crate) key: Box<str>,
    /// The command its first call named: a call of another command under the key is refused.
    pub(crate) command: CommandId,
    pub(crate) state: KeyState,
}

/// Where the call of a key of request stands.
pub(crate) enum KeyState {
    /// Its first call is not answered yet: a call again joins it, and runs nothing.
    Running(InvocationId),
    /// Its call was answered: a call again gives this answer; `bytes`, what the host measured.
    Kept { envelope: Box<Envelope>, bytes: u64 },
}

/// What the table of keys says of the key of a call.
pub(crate) enum KeyLookup {
    /// Not held: the call runs, and its key is noted in flight under this hash; with no hash,
    /// the table has no place, and nothing is noted.
    Unknown(Option<u64>),
    /// Not held, and every place of the table in flight: the call is refused `busy`.
    Full,
    /// Held for another command: the call is refused.
    OtherCommand,
    /// In flight: the call joins this first call.
    Running(InvocationId),
    /// Kept: the answer of the first call.
    Kept(Box<Envelope>),
}

/// The hash a key of request is compared by first.
fn key_hash(key: &str) -> u64 {
    t3dd_collections::FastHash::default().hash_one(key)
}

/// What the table of the keys of a source does with an answer, read once
/// ([`CallSource::key_taking`]) and applied without a second search
/// ([`CallSource::remember_taken`]). **Condition**: applied under the same lock of the source
/// as the read, the source unchanged in between; public for the hosts that hold that lock (the
/// host that serves MCP itself measures an answer only when the table keeps it).
#[derive(Clone, Copy, Debug)]
pub struct KeyTaking {
    /// The place of its key.
    at: usize,
    /// The hash of its key: what checks the place is still the one read.
    hash: u64,
    /// The bytes of the answer kept it replaces.
    replaced: u64,
    /// Nothing ran: the key goes, nothing is kept.
    nothing_ran: bool,
}

impl KeyTaking {
    /// Whether the table keeps the answer: something ran.
    pub fn keeps(self) -> bool {
        !self.nothing_ran
    }
}

/// A source of calls and what is its own.
pub struct CallSource {
    pub(crate) id: SourceId,
    pub(crate) origin: CallOrigin,
    pub(crate) author: Author,
    pub(crate) grants: Grants,
    pub(crate) invocations: SessionCounter,
    pub(crate) play_seq: u32,
    pub(crate) bindings: PlayBindings,
    pub(crate) seen_generation: Option<u64>,
    pub(crate) approved: Vec<&'static str>,
    pub(crate) args_log: ArgsLog,
    /// The ring of the jobs this source started at the gate, beside the journal of its
    /// arguments: the third ring of the record (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
    pub(crate) starts: crate::record::StartLog,
    /// The keys of request, in the order they were noted: the oldest first.
    pub(crate) request_keys: std::collections::VecDeque<KeyEntry>,
    /// The places of the table, keys in flight and kept together: `command.request_keys_kept`
    /// as the gate last read it for a call of this source with a key.
    pub(crate) request_keys_kept: usize,
    /// The bytes the answers kept may take: `command.request_keys_bytes`, read with it.
    pub(crate) request_keys_bytes: u64,
    /// Whether the table follows `command.request_keys_kept` and `command.request_keys_bytes`:
    /// set by a host that gives every answer of a call with a key to `remember`
    /// ([`CallSource::follow_request_key_settings`]). Any other source (a replay, the interface,
    /// the editor) keeps no key: a key it noted would stay in flight for ever, nothing answering
    /// it to the table.
    pub(crate) keys_follow_settings: bool,
    /// The bytes the answers kept take.
    pub(crate) request_keys_held: u64,
    pub(crate) subscriptions: Vec<crate::events::SubscriptionId>,
    /// What its subscriptions watch: gone with the source, a source dropped without its end
    /// keeps no place of a topic. Made at its first subscription.
    pub(crate) life: Option<crate::events::SourceLife>,
    pub(crate) waits: Vec<crate::jobs::Waiting>,
    /// The nearest deadline of `waits`, for an endpoint that asked for it.
    pub(crate) nearest: Option<crate::jobs::NearestWait>,
    /// A wait registered since the last ask brought `nearest` earlier.
    pub(crate) nearest_advanced: bool,
    /// The gate stamped a game action of this source since the flag was last taken: what a
    /// replay reads after each call it gives, to know the tracks its end marks.
    pub(crate) stamped_play: bool,
    /// The tracks a live source played on since it took its player there, each with the generation of
    /// its table: what its leaving marks (`Registry::mark_live_left`). A replay keeps its own (`ScriptRun`).
    pub(crate) played_on: Vec<(TrackId, u64)>,
    /// The envelopes it keeps for its next calls, once it gives them back.
    pub(crate) reserve: EnvelopeReserve,
    /// The place of a local source and its generation, for a source opened as one
    /// (`Registry::open_local_source`): the gate takes there the places of the answers of its
    /// calls. `None` for any other source.
    pub(crate) local: Option<(usize, u64)>,
    /// What tells its client from another, when its connection says it: an accord of the session
    /// follows it.
    pub(crate) session: Option<crate::consent::ClientSession>,
    /// The name its client gives itself, for the person asked; empty when it gave none. Never an
    /// identity.
    pub(crate) client: String,
}

impl CallSource {
    /// Says who the client of this source is: `session` tells it from another, for the accord of
    /// a session.
    pub fn set_session(&mut self, session: Option<crate::consent::ClientSession>) {
        self.session = session;
    }

    /// Says the name the client gives itself, shown to the person asked to confirm its calls.
    pub fn set_client(&mut self, client: &str) {
        if !self
            .client
            .chars()
            .eq(client.chars().take(CLIENT_NAME_CHARS))
        {
            self.client = client.chars().take(CLIENT_NAME_CHARS).collect();
        }
    }

    /// A source numbered `number`, of `origin`, with these scopes, made by `author` (the
    /// rank of the author in the table of the session). `approve` is dropped for any origin
    /// but the interface and a terminal (`terminal`).
    pub fn new(
        number: u32,
        origin: CallOrigin,
        grants: Grants,
        author: (AuthorKind, u32),
        terminal: bool,
    ) -> Self {
        let grants = if origin == CallOrigin::Local || terminal {
            grants
        } else {
            grants.without_approve()
        };
        Self {
            id: SourceId::live(number),
            origin,
            author: Author {
                kind: author.0,
                id: AuthorId(author.1),
            },
            grants,
            invocations: SessionCounter::starting_at(1),
            play_seq: 0,
            bindings: PlayBindings::default(),
            seen_generation: None,
            approved: Vec::new(),
            args_log: ArgsLog::default(),
            starts: crate::record::StartLog::default(),
            request_keys: std::collections::VecDeque::new(),
            request_keys_kept: 0,
            request_keys_bytes: 0,
            request_keys_held: 0,
            keys_follow_settings: false,
            subscriptions: Vec::new(),
            life: None,
            waits: Vec::new(),
            nearest: None,
            nearest_advanced: false,
            stamped_play: false,
            played_on: Vec::new(),
            reserve: EnvelopeReserve::default(),
            local: None,
            session: None,
            client: String::new(),
        }
    }

    /// The interface of the editor, or the code of the game: an internal source.
    pub fn interface(number: u32) -> Self {
        Self::new(
            number,
            CallOrigin::Local,
            Grants::interface(),
            (AuthorKind::Person, 0),
            false,
        )
    }

    /// The source every call of the replay `run` comes from; the source a game action was
    /// recorded from stays in its stamp. `run` comes from the registry
    /// (`Registry::take_source_number`), so it is never given twice in its life, nor to a live
    /// source: a second replay under the same number would be taken for the first, its actions
    /// for duplicates.
    pub fn replay(run: u32, grants: Grants) -> Self {
        let mut source = Self::new(
            crate::record::REPLAYED_SOURCE.number,
            CallOrigin::Script,
            grants.without_approve(),
            (AuthorKind::Person, 0),
            false,
        );
        source.id = SourceId::replay(run, crate::record::REPLAYED_SOURCE);
        source
    }

    /// Holds at most `count` keys of request, in flight or kept with their answers, the answers
    /// kept within `bytes`: past either, the oldest answers kept go now, a key in flight never.
    /// At 0, no key is noted. A test only: the bounds stay as set, whatever the settings.
    #[cfg(test)]
    pub(crate) fn keep_request_keys(&mut self, count: usize, bytes: u64) -> &mut Self {
        self.keys_follow_settings = false;
        self.hold_request_keys(count, bytes);
        self
    }

    /// The source of a host that gives every answer of a call with a key to
    /// [`CallSource::remember`] (the link, the host that serves MCP itself): its table follows
    /// `command.request_keys_kept` and `command.request_keys_bytes` from its next call with a key
    /// ([`CallSource::follow_request_keys`]). A source never set so keeps no key.
    pub fn follow_request_key_settings(&mut self) -> &mut Self {
        self.keys_follow_settings = true;
        self
    }

    /// The bounds of the table of the keys of request, `command.request_keys_kept` and
    /// `command.request_keys_bytes` (`Registry::request_keys_bounds`), as the gate reads them for
    /// a call with a key, or a host when they change: changed, the oldest answers kept past them
    /// go now, a key in flight never. One comparison when they are those the source holds;
    /// nothing for a source that does not follow them.
    pub fn follow_request_keys(&mut self, (count, bytes): (usize, u64)) {
        if self.keys_follow_settings
            && (count, bytes) != (self.request_keys_kept, self.request_keys_bytes)
        {
            self.hold_request_keys(count, bytes);
        }
    }

    /// The bytes the answers kept under the keys of this source may take, as its table holds
    /// them: the bound a host measures an answer against before it gives it to
    /// [`CallSource::remember`]; `None` when the table keeps no key.
    pub fn request_keys_bytes(&self) -> Option<u64> {
        (self.request_keys_kept > 0).then_some(self.request_keys_bytes)
    }

    /// Holds at most `count` keys within `bytes`, the oldest answers kept past them gone.
    fn hold_request_keys(&mut self, count: usize, bytes: u64) {
        self.request_keys_kept = count;
        self.request_keys_bytes = bytes;
        self.make_room(None);
    }

    /// The number of the source.
    pub fn id(&self) -> SourceId {
        self.id
    }

    /// The scopes.
    pub fn grants(&self) -> Grants {
        self.grants
    }

    /// Changes the scopes: `approve` is never given by a change; a source that had it (the
    /// interface, a terminal) keeps it only while the change keeps it. Everything else is
    /// set as asked.
    pub fn set_grants(&mut self, grants: Grants) {
        self.grants = if self.grants.approve() {
            grants
        } else {
            grants.without_approve()
        };
    }

    /// The player bound for `track`.
    pub fn player(&self, track: TrackId) -> t3dd_base::PlayerId {
        self.bindings.player(track)
    }

    /// The next number of a call.
    pub(crate) fn next_invocation(&mut self) -> InvocationId {
        let seq = self.invocations.issue();
        InvocationId {
            source: self.id,
            // Past the last number of 32 bits, the first ones again: their calls are long gone.
            seq: t3dd_base::low_half(seq),
        }
    }

    /// Whether `invocation` is the last number this source drew: the call the gate just took,
    /// never a first call it joined under a key of request, wherever that key was carried. One
    /// comparison. A call that started a job draws the number of the job after its own, and is
    /// not the last: an endpoint then pays one look among its calls that wait, never a refusal.
    pub fn is_latest_invocation(&self, invocation: InvocationId) -> bool {
        invocation.source == self.id
            && invocation.seq.wrapping_add(1) == t3dd_base::low_half(self.invocations.peek())
    }

    /// Whether it played on a track it did not leave since (`Registry::leave_tracks`).
    pub fn plays(&self) -> bool {
        !self.played_on.is_empty()
    }

    /// This source as it leaves its player now ([`crate::SourceLeft`]).
    pub(crate) fn leaving(&self) -> crate::play::SourceLeft {
        crate::play::SourceLeft {
            source: self.id,
            before: Some(self.play_seq),
        }
    }

    /// The next number of a game action of this source, set at acceptance.
    pub(crate) fn next_play_seq(&mut self) -> u32 {
        let seq = self.play_seq;
        self.play_seq = self.play_seq.wrapping_add(1);
        seq
    }

    /// What the table says of `key` for a call of `command`: one hash, then one pass over the
    /// table that compares a word before a key. With no place, a key in flight still joins its
    /// call, which outlives the bound; every other key is unknown, never noted; with no place and
    /// nothing held, no hash is made.
    pub(crate) fn look_up_key(&self, key: &str, command: CommandId) -> KeyLookup {
        if self.request_keys_kept == 0 && self.request_keys.is_empty() {
            return KeyLookup::Unknown(None);
        }
        let hash = key_hash(key);
        let mut running = 0;
        for entry in &self.request_keys {
            if entry.hash == hash && *entry.key == *key {
                if entry.command != command {
                    return KeyLookup::OtherCommand;
                }
                return match &entry.state {
                    KeyState::Running(first) => KeyLookup::Running(*first),
                    KeyState::Kept { envelope, .. } => {
                        // Kept without its key, which the table holds: given back with it.
                        let mut kept = Box::new(envelope.duplicate());
                        kept.request_key = Some(String::from(&*entry.key));
                        KeyLookup::Kept(kept)
                    }
                };
            }
            running += usize::from(matches!(entry.state, KeyState::Running(_)));
        }
        if self.request_keys_kept == 0 {
            KeyLookup::Unknown(None)
        } else if running >= self.request_keys_kept {
            KeyLookup::Full
        } else {
            KeyLookup::Unknown(Some(hash))
        }
    }

    /// Notes `key`, of `hash` as `look_up_key` gave it, in flight for the call `invocation` of
    /// `command`: its place taken from the oldest answer kept when the table is full, never
    /// from a key in flight. Nothing is noted with no place.
    pub(crate) fn note_running(
        &mut self,
        (hash, key): (u64, &str),
        command: CommandId,
        invocation: InvocationId,
    ) {
        if self.request_keys_kept == 0 {
            return;
        }
        while self.request_keys.len() >= self.request_keys_kept {
            let Some(at) = self.oldest_kept(None) else {
                // Every place in flight: `look_up_key` said `Full`, and nothing is noted.
                return;
            };
            self.drop_kept_at(at);
        }
        self.request_keys.push_back(KeyEntry {
            hash,
            key: Box::from(key),
            command,
            state: KeyState::Running(invocation),
        });
    }

    /// Lets `key` go when the call `invocation` holds it in flight: the gate refused the call,
    /// which ran nothing.
    pub(crate) fn drop_key(&mut self, key: &str, invocation: InvocationId) {
        let hash = key_hash(key);
        if let Some(at) = self.request_keys.iter().position(|entry| {
            entry.hash == hash
                && *entry.key == *key
                && matches!(entry.state, KeyState::Running(first) if first == invocation)
        }) {
            self.request_keys.remove(at);
        }
    }

    /// The key of request the call `invocation` holds in flight, if any: the key an answer of its
    /// that comes without one is kept under. One pass over the table.
    pub(crate) fn key_in_flight(&self, invocation: InvocationId) -> Option<&str> {
        self.request_keys
            .iter()
            .find_map(|entry| match entry.state {
                KeyState::Running(first) if first == invocation => Some(&*entry.key),
                _ => None,
            })
    }

    /// Whether a key of request of this source is in flight. One pass over the table, nothing
    /// for a source that holds no key.
    pub(crate) fn holds_keys_in_flight(&self) -> bool {
        self.request_keys
            .iter()
            .any(|entry| matches!(entry.state, KeyState::Running(_)))
    }

    /// Lets go the keys held in flight by the calls that will never be answered, the source
    /// ending: those of `parked`, which waited for a person, and those whose answer of end only
    /// a service of the waits gives (events, the report of a job), read in place. A call again
    /// under their key runs anew. One pass over the table.
    pub(crate) fn drop_keys_in_flight(&mut self, parked: &[InvocationId]) {
        let waits = &self.waits;
        self.request_keys.retain(|entry| {
            let KeyState::Running(first) = entry.state else {
                return true;
            };
            !parked.contains(&first)
                && !waits
                    .iter()
                    .any(|waiting| waiting.invocation == first && waiting.on.answers_its_end())
        });
    }

    /// Takes the envelope its host gives back for a call that carried a key of request, of
    /// `bytes` as the host measured it, so that calling again with the key gives it instead of
    /// applying again. Only the call the gate noted in flight under the key is kept, by an
    /// envelope of the same invocation: never a dry run, nor a refusal of the gate. An envelope
    /// that announces another answer (`answer_follows`, a call waiting for a person) leaves the
    /// key in flight; a refusal worth retrying, or a confirmation no person gave in time, lets
    /// the key go, nothing having run; an answer kept `pending` gives way to the end of its
    /// call. Past the places or the bytes of the table, the oldest answers kept go.
    pub fn remember(&mut self, envelope: &Envelope, bytes: u64) {
        if let Some(taken) = self.key_taking(envelope) {
            self.remember_taken(taken, envelope, bytes);
        }
    }

    /// [`CallSource::remember`] of `envelope` as `taken`, which [`CallSource::key_taking`] read
    /// of it on this source. **Condition**: under the same lock of the source as that read, the
    /// source unchanged in between: no second search of the table. The place read is checked
    /// all the same (one comparison of its hash and its key), and looked for again when it is
    /// not the one read: the rule is the caller's, which a public method cannot enforce, and a
    /// stale place would keep this answer under another key, a wrong answer to its calls again.
    pub fn remember_taken(&mut self, taken: KeyTaking, envelope: &Envelope, bytes: u64) {
        let at = taken.at;
        let key = envelope.request_key.as_deref().unwrap_or_default();
        if self
            .request_keys
            .get(at)
            .is_none_or(|entry| entry.hash != taken.hash || *entry.key != *key)
        {
            self.remember(envelope, bytes);
            return;
        }
        // Nothing ran, or the table keeps no key any more (its count set to 0 while the key was in
        // flight): the key goes, and the answer is never copied for a table that would let it go.
        let leaves = taken.nothing_ran || self.request_keys_kept == 0;
        if leaves {
            self.request_keys.remove(at);
        } else {
            // An answer measured past what the table now keeps (its bounds changed since its host
            // read them) keeps its key all the same, as its short refusal: a call again must
            // never apply it again. That short envelope, a few hundred bytes, is counted as
            // nothing, its host not here to measure it; one per place at most.
            // One copy of the key, the table's: the answer is kept without it.
            let (kept, bytes) = if bytes > self.request_keys_bytes {
                let mut short =
                    envelope.in_place(crate::envelope::InPlace::TooLong, self.request_keys_bytes);
                short.request_key = None;
                (short, 0)
            } else {
                (envelope.duplicate_without_key(), bytes)
            };
            self.request_keys[at].state = KeyState::Kept {
                envelope: Box::new(kept),
                bytes,
            };
            self.request_keys_held = self.request_keys_held.saturating_add(bytes);
        }
        self.request_keys_held = self.request_keys_held.saturating_sub(taken.replaced);
        self.make_room((!leaves).then_some(at));
    }

    /// What the table does with `envelope` (`remember`): `None` when it takes nothing of it; kept
    /// or not ([`KeyTaking::keeps`]): what a host reads before it measures an answer, so that it
    /// never measures one the table would not keep (a kept answer given again, a dry run, a
    /// refusal of the gate, a refusal worth retrying, a call waiting for a person). The rule
    /// written once, for `remember` too. One hash and one pass over the
    /// table, for an answer with a key. For one envelope, it only goes from `Some` to `None`
    /// over time: the key of its invocation is noted in flight before the answer exists, and
    /// only that answer, or the end of the source, changes it.
    pub fn key_taking(&self, envelope: &Envelope) -> Option<KeyTaking> {
        if envelope.invocation.source != self.id {
            return None;
        }
        let key = envelope.request_key.as_deref()?;
        let code = envelope.error_code();
        if envelope.answer_follows || code == Some(codes::NEEDS_CONFIRMATION) {
            return None;
        }
        let hash = key_hash(key);
        let at = self
            .request_keys
            .iter()
            .position(|entry| entry.hash == hash && *entry.key == *key)?;
        let replaced = match &self.request_keys[at].state {
            KeyState::Running(first) if *first == envelope.invocation => 0,
            KeyState::Kept {
                envelope: kept,
                bytes,
            } if kept.invocation == envelope.invocation
                && kept.status == Status::Pending
                && envelope.status != Status::Pending =>
            {
                *bytes
            }
            _ => return None,
        };
        let nothing_ran = envelope
            .error
            .as_ref()
            .is_some_and(|error| error.0.retryable)
            || code == Some(codes::CONFIRMATION_EXPIRED);
        Some(KeyTaking {
            at,
            hash,
            replaced,
            nothing_ran,
        })
    }

    /// Lets the oldest answers kept go until the table holds its places and its bytes, the one
    /// at `newest` last; never a key in flight.
    fn make_room(&mut self, mut newest: Option<usize>) {
        while self.request_keys.len() > self.request_keys_kept
            || self.request_keys_held > self.request_keys_bytes
        {
            let at = match (self.oldest_kept(newest), newest) {
                (Some(at), Some(spared)) => {
                    // One before it goes: the newest moves down by one.
                    if at < spared {
                        newest = Some(spared - 1);
                    }
                    at
                }
                (Some(at), None) => at,
                (None, Some(spared)) => {
                    newest = None;
                    spared
                }
                (None, None) => return,
            };
            self.drop_kept_at(at);
        }
    }

    /// The place of the oldest answer kept, but the one at `spared`.
    fn oldest_kept(&self, spared: Option<usize>) -> Option<usize> {
        self.request_keys
            .iter()
            .enumerate()
            .find(|(at, entry)| Some(*at) != spared && matches!(entry.state, KeyState::Kept { .. }))
            .map(|(at, _)| at)
    }

    /// Lets the entry at `at` go, an answer kept, with its bytes.
    fn drop_kept_at(&mut self, at: usize) {
        if let Some(KeyEntry {
            state: KeyState::Kept { bytes, .. },
            ..
        }) = self.request_keys.remove(at)
        {
            self.request_keys_held = self.request_keys_held.saturating_sub(bytes);
        }
    }

    /// What an endpoint reads of the waits of this source without the lock that holds it: the
    /// nearest deadline, kept from the first ask on (a source nobody asks it of pays nothing),
    /// shared with every ask after.
    pub fn nearest_wait(&mut self) -> crate::jobs::NearestWait {
        self.nearest
            .get_or_insert_with(|| crate::jobs::NearestWait::of(&self.waits))
            .clone()
    }

    /// Whether a wait registered since the last ask brought the nearest deadline of the waits of
    /// this source earlier (`nearest_wait`); the ask clears it. An endpoint that sleeps until
    /// that deadline is woken for a wait only then: a later wait finds it asleep until an
    /// earlier one, or awake already.
    pub fn take_nearest_advanced(&mut self) -> bool {
        core::mem::take(&mut self.nearest_advanced)
    }

    /// Whether a wait of this source answers the call `invocation` later: the call answered
    /// `pending` now, and its answer of end comes from a service of the waits
    /// (`Registry::service_waits`).
    pub fn answers_later(&self, invocation: InvocationId) -> bool {
        self.waits
            .iter()
            .any(|waiting| waiting.invocation == invocation)
    }

    /// The call `invocation` waits no more: the gate refused it, or its caller left (it
    /// cancelled the call, or its connection ended). Its wait leaves now, with its place among
    /// `command.max_waiting_calls`, and the nearest deadline (`nearest_wait`) is set again
    /// without it; nothing answers it, and a key of request its answer of end would have been
    /// kept under is let go, nothing else answering it. Nothing changes when the call has no wait.
    pub fn drop_wait(&mut self, invocation: InvocationId) {
        let held = self.waits.len();
        let mut answered_by_the_wait = false;
        self.waits.retain(|waiting| {
            let leaves = waiting.invocation == invocation;
            answered_by_the_wait |= leaves && waiting.on.answers_its_end();
            !leaves
        });
        if answered_by_the_wait {
            self.request_keys.retain(
                |entry| !matches!(entry.state, KeyState::Running(first) if first == invocation),
            );
        }
        if self.waits.len() != held
            && let Some(nearest) = &self.nearest
        {
            nearest.set(&self.waits);
            // The mark goes with the deadline it said: a wait that brought it earlier is gone,
            // and the deadline is set again from those left.
            self.nearest_advanced = false;
        }
    }

    /// The arguments of a call of this source, when still in its journal.
    pub fn arguments(&self, envelope: &Envelope) -> Option<&[u8]> {
        self.args_log.read(envelope.args_ref)
    }

    /// Gives back `envelope`, read, for a call of this source to come (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md
    /// , §3.5.1): kept with its boxes, so that a call of the same
    /// command allocates nothing. An envelope of another source, or one past the reserve, is
    /// let go and counted (`ReserveCounts::dropped`): a fault of the caller, not of the
    /// registry. A source that never gives back keeps no reserve.
    pub fn give_back(&mut self, envelope: Box<Envelope>) {
        if envelope.invocation.source != self.id {
            self.reserve.dropped = self.reserve.dropped.saturating_add(1);
            return;
        }
        self.reserve.keep(envelope);
        // A reserve made at a first give back: the ring is kept whole from its next write.
        self.args_log.whole |= self.keeps_envelopes();
    }

    /// Makes the reserve of envelopes ahead of the first give back, at
    /// `command.local.envelope_reserve` as `registry` holds it: what a source that gives its
    /// envelopes back calls when it opens. A greater value set since is taken here.
    pub fn reserve_envelopes(&mut self, registry: &crate::Registry) {
        self.reserve.make(registry.envelope_reserve());
        // A reserve of no place: the ring grows again only as far as it is written.
        self.args_log.whole = false;
        if self.keeps_envelopes() {
            self.args_log.make_whole_at(registry.args_log_bytes());
            // Its ring of starts too, whole at its size: its first start allocates nothing.
            self.starts.follow(registry.starts_capacity());
        }
    }

    /// What the reserve of envelopes counted, and the arguments its journal did not keep.
    pub fn reserve_counts(&self) -> ReserveCounts {
        ReserveCounts {
            kept: t3dd_base::saturated_u32(self.reserve.kept.len()),
            hits: self.reserve.hits,
            misses: self.reserve.misses,
            dropped: self.reserve.dropped,
            args_not_kept: self.args_log.not_kept,
        }
    }

    /// The bytes its journal of arguments holds now, for the tests that look at its memory.
    #[cfg(test)]
    pub(crate) fn args_log_bytes(&self) -> usize {
        self.args_log.bytes.len()
    }

    /// Whether this source keeps envelopes: its reserve is made.
    pub(crate) fn keeps_envelopes(&self) -> bool {
        self.reserve.is_made()
    }
}

impl crate::Registry {
    /// The bounds of the table of the keys of request of every source, as the settings stand:
    /// `command.request_keys_kept` and `command.request_keys_bytes`. The gate reads them for
    /// each call with a key; a host reads the bytes to measure an answer before it gives it to
    /// `CallSource::remember`, the source holding the keys it noted under the bounds before.
    /// Two atomic reads.
    pub fn request_keys_bounds(&self) -> (usize, u64) {
        let count = crate::settings::LiveSettings::get(&self.live.request_keys_kept);
        (
            usize::try_from(count).unwrap_or(usize::MAX),
            self.live
                .request_keys_bytes
                .load(core::sync::atomic::Ordering::Relaxed),
        )
    }

    /// How long a call again joined under its key of request waits for the answer of the first
    /// call of that key, which no call of its host waits for any more: the `wait_ms` it asked,
    /// bounded as any wait of a call (`command.job_wait_max_ms`); `None` when it asked none, or
    /// when the host lets no caller wait. The gate queues such a call on the first call's
    /// invocation and registers no wait for it: its host bounds it.
    pub fn joined_wait(&self, wait_ms: u32) -> Option<core::time::Duration> {
        self.bounded_wait_ms(wait_ms, &self.live.job_wait_max_ms)
            .map(|bounded| core::time::Duration::from_millis(u64::from(bounded)))
    }

    /// `session.args_log_bytes`: the bytes of the journal of the arguments of each source. One
    /// atomic read.
    pub(crate) fn args_log_bytes(&self) -> u64 {
        self.live
            .session_args_log_bytes
            .load(core::sync::atomic::Ordering::Relaxed)
    }

    /// `session.starts_capacity`: the places of the ring of the starts of each source. One
    /// atomic read.
    pub(crate) fn starts_capacity(&self) -> u64 {
        u64::from(crate::settings::LiveSettings::get(
            &self.live.session_starts_capacity,
        ))
    }

    /// `command.local.envelope_reserve`: the envelopes a source that gives them back keeps.
    /// One atomic read.
    pub(crate) fn envelope_reserve(&self) -> u32 {
        #[cfg(test)]
        RESERVE_READS.with(|reads| reads.set(reads.get() + 1));
        crate::settings::LiveSettings::get(&self.live.local_envelope_reserve)
    }

    /// The delay a refusal worth retrying advises on `track`, as `busy` advises it: the
    /// `command.busy_retry_permille` its last boundary published, or that of a new track. One
    /// atomic read.
    pub fn retry_after_ms(&self, track: TrackId) -> u64 {
        self.tracks.get(usize::from(track.to_raw())).map_or_else(
            || self.new_track_retry_after_ms(),
            |inbound| {
                inbound
                    .retry_after_ms
                    .load(core::sync::atomic::Ordering::Relaxed)
            },
        )
    }

    /// `track` stands paused at `tick`, the step it plays first once resumed: said by the
    /// holder of the track whatever pauses it, before the answer of the call that did, if one
    /// did, goes out, whether the pass that played that call opened the step or not, so that a
    /// replay that reads that answer gives its next line (`ScriptRun::step_now`). One atomic
    /// write, at a pause only.
    pub fn track_paused_at(&self, track: TrackId, tick: t3dd_base::TickIndex) {
        self.note_pause(track, tick.0.saturating_add(1));
    }

    /// `track` no longer stands paused: said as `track_paused_at`, before the answer of the call
    /// that resumed it goes out, so that a replay gives no line of a step still to come. One
    /// atomic write, at a resume only.
    pub fn track_resumed(&self, track: TrackId) {
        self.note_pause(track, 0);
    }

    /// Writes one past the step `track` stands paused at, 0 for none.
    fn note_pause(&self, track: TrackId, paused_past: u64) {
        if let Some(inbound) = self.track(track) {
            inbound
                .paused_past
                .store(paused_past, core::sync::atomic::Ordering::Release);
        }
    }
}

/// A local source (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): the calls of a window of the
/// program, made on its own thread, whose answers come to it apart, in the queue of its place,
/// never through the outbound queue the link reads. Its number says its place
/// (`LOCAL_SOURCE_FIRST` plus its place). It holds its `CallSource`, with its reserve of
/// envelopes, its place and the generation of its place (`CallSource::local`). Closed by
/// `close`, which ends the source and gives the place back; a source let go without its close
/// gives its place back all the same, at its drop.
pub struct LocalSource {
    pub(crate) source: CallSource,
    /// The number of the registry it was opened in.
    pub(crate) registry: u64,
    /// The places of the registry it was opened in: what its drop closes its own in.
    places: std::sync::Arc<crate::registry::LocalPlaces>,
}

impl LocalSource {
    /// Calls the gate, with the places of the answers the call may give taken first:
    /// past `command.local.answers_capacity`, `command.busy`, nothing deposited. A
    /// local source never waits (`wait_ms` read 0): an answer given now gives back every place
    /// but those whoever carries the call on took. Refused `command.invalid_state` by a registry
    /// that is not the one it opened in.
    pub fn call(&mut self, registry: &Registry, request: CallRequest<'_>) -> CallTicket {
        if registry.number != self.registry {
            return CallTicket::Ready(self.foreign());
        }
        let mut ticket = registry.call(&mut self.source, request.wait(0));
        if let CallTicket::Ready(envelope) = &mut ticket {
            registry.release_local(envelope);
        }
        self.publish(registry);
        ticket
    }

    /// The next answer of this source: its queue, then its overflow, each through
    /// `Registry::taken` (the end of a job kept for `job.status`); an answer of another
    /// generation of its place, pushed late, is let go and counted. The calls a person approved
    /// are taken again first, their answers given to its queue. `None` when none waits, and with
    /// a registry that is not the one it opened in (a loop that empties it ends; `call`, `close`
    /// and `reserve_envelopes` say the refusal).
    pub fn next_answer(&mut self, registry: &Registry) -> Option<Box<Envelope>> {
        if registry.number != self.registry {
            return None;
        }
        let (place, generation) = self.source.local?;
        let slot = registry.local_places.get(place)?;
        // The reader known first: an answer the approved calls give below, sent on this thread,
        // wakes nobody.
        let thread = crate::events::thread_number();
        if slot.reader.load(Ordering::Relaxed) != thread {
            slot.reader.store(thread, Ordering::Relaxed);
        }
        if registry.approved_calls_to_take() > 0 {
            self.take_approved(registry);
        }
        self.publish(registry);
        // The wake asked is spent, and the next answer asks a new one; then the queues are read.
        crate::registry::lower_mark(&slot.wake_asked);
        let files = slot.files.load();
        let files = files.as_deref()?;
        loop {
            let (envelope, placed) = match files.answers.pop() {
                Some(envelope) => (envelope, true),
                None => (files.overflow.pop()?, false),
            };
            // Its generation read before any place is given back: a place goes back only to the
            // generation that took it.
            if envelope.local_generation != 0 && envelope.local_generation != generation {
                registry.local_answer_late(envelope);
                continue;
            }
            if placed {
                slot.give_places_back(generation, 1);
            }
            // The end of a job, kept now for `job.status` and `job.wait`: the endpoint is woken,
            // whose sources may wait for it, the end never passing through its queue.
            let job_ended = envelope.job.is_some() && envelope.status != Status::Pending;
            let taken = registry.taken(envelope);
            if job_ended {
                registry.wake();
            }
            if let Some(envelope) = taken {
                return Some(envelope);
            }
        }
    }

    /// Gives back `envelope`, read, to the reserve of envelopes of this source (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1); its counts are published at the next call or read.
    pub fn give_back(&mut self, envelope: Box<Envelope>) {
        self.source.give_back(envelope);
    }

    /// Makes the reserve of envelopes of this source ahead of its first give back
    /// (`CallSource::reserve_envelopes`): what a window calls when it opens its source. Refused
    /// `command.invalid_state`, before any setting is read, with a registry that is not the one
    /// it opened in.
    pub fn reserve_envelopes(&mut self, registry: &Registry) -> Result<(), CommandError> {
        if registry.number != self.registry {
            return Err(foreign_registry());
        }
        self.source.reserve_envelopes(registry);
        self.publish(registry);
        Ok(())
    }

    /// The number of this source.
    pub fn id(&self) -> SourceId {
        self.source.id()
    }

    /// Changes its scopes, as [`CallSource::set_grants`] does (`approve` never given by a
    /// change): what a surface whose scopes follow its settings sets before a call.
    pub fn set_grants(&mut self, grants: Grants) {
        self.source.set_grants(grants);
    }

    /// Says which client makes its next calls, as [`CallSource::set_session`] does.
    pub fn set_session(&mut self, session: Option<crate::consent::ClientSession>) {
        self.source.set_session(session);
    }

    /// What its reserve of envelopes counted (`CallSource::reserve_counts`).
    pub fn reserve_counts(&self) -> ReserveCounts {
        self.source.reserve_counts()
    }

    /// Ends this source (`Registry::end_source`) and gives its place back: its generation ends,
    /// its wake goes, an answer still on its way to it is let go and counted, and the answers its
    /// queues hold, never read, go, each through `Registry::taken`, counted
    /// (`command.status`, `local_answers_unread`). It waits, at most, for a sender to end one push
    /// in its queues. A registry that is not the one it opened in is refused
    /// `command.invalid_state`; the place is given back all the same, as at its drop.
    pub fn close(mut self, registry: &Registry) -> Result<(), CommandError> {
        if registry.number != self.registry {
            return Err(foreign_registry());
        }
        registry.end_source(&mut self.source);
        let Some((place, generation)) = self.source.local else {
            return Ok(());
        };
        let Some(slot) = registry.local_places.get(place) else {
            return Ok(());
        };
        slot.play_seq.store(self.source.play_seq, Ordering::Release);
        // Its queues taken away while the place is still its own: a sender that finds none lets
        // its answer go as late, through `taken`, the end of a job kept for `job.status`. Once no
        // sender holds them, they are emptied and the place closed; the place keeps no queues,
        // every sender late finds none, and the queues wait in the spare case, which the next
        // opening alone reads.
        let held = slot.files.swap(None);
        if let Some(files) = held.as_ref() {
            wait_for_the_last_holder(files);
            registry.let_go_answers(files, generation, true);
        }
        slot.close_in(generation);
        // For the tests: an opening of the next generation before the close ends.
        #[cfg(test)]
        crate::boundary::test_pause(&crate::boundary::AFTER_LOCAL_CLOSE);
        if held.is_some() {
            slot.spare.store(held);
        }
        Ok(())
    }

    /// The calls of this source a person approved, dispatched with it, their answers given to its
    /// queue; the calls past their time told.
    fn take_approved(&mut self, registry: &Registry) {
        let mut answered = Vec::new();
        registry.service_confirmations(&mut self.source, &mut answered);
        for envelope in answered {
            registry.send_out(envelope);
        }
    }

    /// Publishes the counts of its reserve of envelopes in its place, for `command.status`:
    /// four relaxed writes, of numbers this source writes alone.
    fn publish(&self, registry: &Registry) {
        let Some(slot) = registry.local_places.get(self.place()) else {
            return;
        };
        let counts = self.source.reserve_counts();
        for (cell, value) in slot.reserve.iter().zip([
            u64::from(counts.kept),
            counts.hits,
            counts.misses,
            counts.dropped,
        ]) {
            cell.store(value, Ordering::Relaxed);
        }
    }

    /// The place of this source in the index of the registry (`CallSource::local`).
    fn place(&self) -> usize {
        self.source.local.map_or(usize::MAX, |(place, _)| place)
    }

    /// The refusal of a call made with a registry that is not the one this source opened in.
    fn foreign(&self) -> Box<Envelope> {
        let mut envelope = Box::new(Envelope::new(
            InvocationId {
                source: self.source.id(),
                seq: 0,
            },
            TrackId::MAIN,
            self.source.origin,
            self.source.author,
        ));
        envelope.fail(foreign_registry());
        envelope
    }
}

/// The refusal of a registry that is not the one a local source opened in.
fn foreign_registry() -> CommandError {
    crate::error::built(
        codes::INVALID_STATE,
        "this local source was opened in another registry".to_owned(),
    )
}

impl Drop for LocalSource {
    /// A source let go without its close gives its place back, by one exchange on its state: its
    /// generation ends, its wake goes; what its queues hold is let go at the next opening of the
    /// place, counted as never read; what it left in the registry (its subscriptions, its calls
    /// waiting for a person) is ended at the next sorting of events, or at the next opening of the
    /// place if it comes first. Nothing once `close` closed it.
    fn drop(&mut self) {
        if let Some((place, generation)) = self.source.local
            && let Some(slot) = self.places.get(place)
            && slot.state.load(Ordering::Acquire) == crate::registry::place_state(generation, true)
        {
            // Raised before the place is given back: the opening that takes it sees them.
            slot.play_seq.store(self.source.play_seq, Ordering::Release);
            slot.played_on.locked().append(&mut self.source.played_on);
            slot.abandoned.store(true, Ordering::Release);
            self.places.left.fetch_or(1 << place, Ordering::AcqRel);
            slot.close_in(generation);
        }
    }
}

/// Waits until no thread but this one holds `files`, taken out of their place: the exchange of
/// `arc-swap` counted every reader holding them, and each holds them for one push at most; then
/// a barrier, so that what they pushed is seen. Off every frame.
fn wait_for_the_last_holder(files: &std::sync::Arc<crate::registry::LocalFiles>) {
    while std::sync::Arc::strong_count(files) > 1 {
        std::thread::yield_now();
    }
    core::sync::atomic::fence(Ordering::Acquire);
}

impl crate::Registry {
    /// Ends what the source of `place`, let go without its close, left in the registry: its
    /// subscriptions and its calls waiting for a person; nothing when its bit of
    /// `LocalPlaces::left` is down. The caller holds the place (`PLACE_OPENING`), so that no
    /// source of a next generation subscribes meanwhile. Off every frame: two locks.
    fn end_left_by(&self, place: usize) {
        let bit = 1_u64 << place;
        if self.local_places.left.fetch_and(!bit, Ordering::AcqRel) & bit == 0 {
            return;
        }
        let number = SourceId::live(crate::ids::local_source_number(place));
        self.end_subscriptions(number);
        self.confirmations.drop_source(number, None);
        if let Some(slot) = self.local_places.get(place) {
            let played_on = core::mem::take(&mut *slot.played_on.locked());
            let left = crate::play::SourceLeft {
                source: number,
                before: Some(slot.play_seq.load(Ordering::Acquire)),
            };
            self.mark_live_left(left, played_on);
        }
    }

    /// Ends what the local sources let go without their close left in the registry, at the
    /// sorting of events (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): one atomic read when none was let go. Each place is held
    /// by an exchange on its state (`PLACE_OPENING`) while it is ended; a place an opening holds
    /// is left to that opening, which ends it itself.
    pub(crate) fn end_local_sources_let_go(&self) {
        let left = self.local_places.left.load(Ordering::Acquire);
        if left == 0 {
            return;
        }
        for place in t3dd_collections::WordOnes::new(left, 0) {
            let Some(slot) = self.local_places.get(place) else {
                continue;
            };
            let state = slot.state.load(Ordering::Acquire);
            let busy = crate::registry::PLACE_OPEN | crate::registry::PLACE_OPENING;
            if state & busy != 0
                || slot
                    .state
                    .compare_exchange(
                        state,
                        state | crate::registry::PLACE_OPENING,
                        Ordering::AcqRel,
                        Ordering::Relaxed,
                    )
                    .is_err()
            {
                continue;
            }
            self.end_left_by(place);
            slot.state.store(state, Ordering::Release);
        }
    }

    /// Lets go what `files` hold, each answer through `taken` (the end of a job kept for
    /// `job.status`): counted never read when `unread` and it is of the generation `generation`
    /// or of none; counted late otherwise.
    pub(crate) fn let_go_answers(
        &self,
        files: &crate::registry::LocalFiles,
        generation: u64,
        unread: bool,
    ) {
        while let Some(left) = files.answers.pop().or_else(|| files.overflow.pop()) {
            if unread && (left.local_generation == generation || left.local_generation == 0) {
                self.counters
                    .local_answers_unread
                    .fetch_add(1, Ordering::Relaxed);
                drop(self.taken(left));
            } else {
                self.local_answer_late(left);
            }
        }
    }

    /// Each local source open and its counts, read in its place, none kept elsewhere: what
    /// `command.status` says (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1). Off every frame.
    pub(crate) fn local_source_statuses(&self) -> Vec<crate::commands::LocalSourceStatus> {
        self.local_places
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_held())
            .map(|(place, slot)| {
                let [kept, hits, misses, dropped] = slot
                    .reserve
                    .each_ref()
                    .map(|count| count.load(Ordering::Relaxed));
                crate::commands::LocalSourceStatus {
                    source: crate::ids::local_source_number(place),
                    origin: CallOrigin::from_byte(slot.origin.load(Ordering::Relaxed))
                        .map_or("", CallOrigin::as_str)
                        .to_owned(),
                    reserve_kept: kept,
                    reserve_hits: hits,
                    reserve_misses: misses,
                    reserve_dropped: dropped,
                    answers_in_flight: u64::from(slot.held()),
                    answers_unplaced: slot.unplaced.load(Ordering::Relaxed),
                }
            })
            .collect()
    }

    /// Opens a local source of `origin`, with these scopes, made by `author`, woken by `wake`
    /// when an answer comes to it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1). A free place
    /// of the index made at the freeze is taken first, by one exchange on its state (its bit of
    /// an opening), before anything else; it receives, now and not before, its queue and its
    /// overflow, kept from its last source while their capacity holds
    /// `command.local.answers_capacity` (the count of its places holds the setting), made again
    /// only when it grows; what its last source left there goes, counted. Refused
    /// `command.limit_exceeded`, the setting and its value in the details, when no place is free.
    /// Off every frame: it may allocate; it waits, at most, for a sender to end one push in the
    /// queues it takes back.
    pub fn open_local_source(
        &self,
        origin: CallOrigin,
        grants: Grants,
        author: (AuthorKind, u32),
        wake: Box<dyn crate::registry::ServiceWaker>,
    ) -> Result<LocalSource, crate::error::CommandError> {
        let capacity = crate::settings::LiveSettings::get(&self.live.local_answers_capacity);
        let places = core::num::NonZeroUsize::new(usize::try_from(capacity).unwrap_or(usize::MAX))
            .ok_or_else(crate::gate::internal)?;
        let free = crate::registry::PLACE_OPEN | crate::registry::PLACE_OPENING;
        // A place held a moment by another opening, or by the sorting that ends what a source
        // let go left (`end_local_sources_let_go`), is looked at again once every other is
        // taken: the hold ends after a bounded work, open or free again.
        loop {
            let mut held_a_moment = false;
            for (place, slot) in self.local_places.iter().enumerate() {
                let state = slot.state.load(Ordering::Acquire);
                if state & free != 0 {
                    held_a_moment |= state & free == crate::registry::PLACE_OPENING;
                    continue;
                }
                if slot
                    .state
                    .compare_exchange(
                        state,
                        state | crate::registry::PLACE_OPENING,
                        Ordering::AcqRel,
                        Ordering::Relaxed,
                    )
                    .is_err()
                {
                    held_a_moment = true;
                    continue;
                }
                // The place is this opening's: each answer read is checked for its generation.
                let before = crate::registry::place_generation(state);
                let generation = before.saturating_add(1);
                let number = crate::ids::local_source_number(place);
                // What the source before left: what a source let go without its close did not end
                // (its subscriptions, its calls waiting for a person) is ended now, and what its
                // queues hold is counted never read; what came after a close, late.
                let abandoned = slot.abandoned.swap(false, Ordering::AcqRel);
                self.end_left_by(place);
                // The queues a source let go without its close left in the place, and those a close
                // kept: no sender holds them once this opening waited for the last one; what is in
                // them goes, counted. The first whose capacity is the setting is kept, the other let
                // go; none of it, queues are made again, larger or smaller.
                let mut kept = None;
                for old in [slot.files.swap(None), slot.spare.swap(None)]
                    .into_iter()
                    .flatten()
                {
                    wait_for_the_last_holder(&old);
                    self.let_go_answers(&old, before, abandoned);
                    if kept.is_none() && old.answers.capacity() == places.get() {
                        kept = Some(old);
                    }
                }
                let files = kept.unwrap_or_else(|| {
                    std::sync::Arc::new(crate::registry::LocalFiles {
                        answers: t3dd_collections::BoundedQueue::new(places),
                        overflow: t3dd_collections::BoundedQueue::new(places),
                    })
                });
                slot.files.store(Some(files));
                slot.capacity.store(capacity, Ordering::Relaxed);
                // One exchange, as every change of the word: a place of the ended generation given
                // back late finds the new generation, and changes nothing.
                slot.taken
                    .swap(crate::registry::taken_word(generation, 0), Ordering::AcqRel);
                // The wake first, then the mark down: a mark raised once the wake is there wakes it.
                slot.waker.store(Some(std::sync::Arc::new(wake)));
                slot.wake_asked.store(false, Ordering::SeqCst);
                // The thread of its first read is its reader.
                slot.reader.store(0, Ordering::Relaxed);
                slot.origin.store(origin.byte(), Ordering::Relaxed);
                slot.unplaced.store(0, Ordering::Relaxed);
                for count in &slot.reserve {
                    count.store(0, Ordering::Relaxed);
                }
                // Published last, with all the above.
                slot.state.store(
                    crate::registry::place_state(generation, true),
                    Ordering::Release,
                );
                let mut source = CallSource::new(number, origin, grants, author, false);
                source.local = Some((place, generation));
                // Its number was another's: its actions go on after those.
                source.play_seq = slot.play_seq.load(Ordering::Acquire);
                return Ok(LocalSource {
                    source,
                    registry: self.number,
                    places: std::sync::Arc::clone(&self.local_places),
                });
            }
            if !held_a_moment {
                break;
            }
            std::thread::yield_now();
        }
        let most = u64::try_from(self.local_places.len()).unwrap_or(u64::MAX);
        let setting = names::COMMAND_LOCAL_SOURCES_MAX;
        Err(crate::error::CommandError::built(
            codes::LIMIT_EXCEEDED,
            &crate::error::BUILT,
            format!("every place of a local source is held: {most}, the most {setting} allows"),
            vec![
                ("setting", t3dd_base::BuiltDetail::Text(setting.to_owned())),
                ("most", t3dd_base::BuiltDetail::Unsigned(most)),
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grant_never_gives_approve() {
        let all = Grants::NONE.grant_all().grant_admin().grant_approve();
        let agent = CallSource::new(1, CallOrigin::Link, all, (AuthorKind::Agent, 1), false);
        assert!(!agent.grants().approve() && agent.grants().admin());
        let terminal = CallSource::new(2, CallOrigin::Link, all, (AuthorKind::Person, 0), true);
        assert!(terminal.grants().approve());
        let mut set = CallSource::new(
            3,
            CallOrigin::Link,
            Grants::NONE,
            (AuthorKind::Agent, 2),
            false,
        );
        set.set_grants(all);
        assert!(!set.grants().approve());
        let interface = Grants::interface();
        assert!(interface.confirms(Effect::Destroy) && !interface.grants(Effect::Destroy));
        assert!(interface.grants(Effect::Edit) && interface.approve());
    }

    #[test]
    fn args_log_drops_the_oldest() {
        let mut log = ArgsLog::default();
        let first = log.write(b"{\"a\":1}", 16);
        assert_eq!(log.read(first), Some(&b"{\"a\":1}"[..]));
        let second = log.write(b"{\"b\":22222}", 16);
        assert_eq!(log.read(first), None);
        assert_eq!(log.read(second), Some(&b"{\"b\":22222}"[..]));
        // The ring never grows past its capacity, and keeps what fits.
        for _ in 0..100 {
            let kept = log.write(b"{\"c\":3}", 16);
            assert_eq!(log.read(kept), Some(&b"{\"c\":3}"[..]));
        }
        assert!(log.bytes.len() <= 16);
        // The setting changed: a new ring, the old arguments lost.
        let before = log.write(b"{\"d\":4}", 16);
        let after = log.write(b"{\"e\":5}", 32);
        assert_eq!(log.read(before), None);
        assert_eq!(log.read(after), Some(&b"{\"e\":5}"[..]));
    }

    #[test]
    fn set_grants_takes_approve_away_and_never_adds_it() {
        let all = Grants::NONE.grant_all().grant_approve();
        let mut terminal = CallSource::new(2, CallOrigin::Link, all, (AuthorKind::Person, 0), true);
        terminal.set_grants(all);
        assert!(terminal.grants().approve());
        // Taken away when the change drops it, never added where it was not.
        let without = Grants::NONE.grant_all();
        terminal.set_grants(without);
        assert!(!terminal.grants().approve());
        terminal.set_grants(all);
        assert!(!terminal.grants().approve());
        let mut agent =
            CallSource::new(3, CallOrigin::Link, without, (AuthorKind::Agent, 1), false);
        agent.set_grants(all);
        assert!(!agent.grants().approve());
        let mut person = CallSource::new(
            4,
            CallOrigin::Local,
            without,
            (AuthorKind::Person, 0),
            false,
        );
        person.set_grants(all);
        assert!(!person.grants().approve());
    }

    #[test]
    fn the_calls_past_the_last_number_take_the_first_ones_again() {
        let mut source = CallSource::new(
            1,
            CallOrigin::Link,
            Grants::NONE,
            (AuthorKind::Person, 0),
            false,
        );
        source.invocations = SessionCounter::starting_at(u64::from(u32::MAX));
        let drawn: Vec<u32> = (0..3)
            .map(|_| {
                let drawn = source.next_invocation();
                assert!(source.is_latest_invocation(drawn));
                drawn.seq
            })
            .collect();
        assert_eq!(drawn, [u32::MAX, 0, 1]);
    }
}
