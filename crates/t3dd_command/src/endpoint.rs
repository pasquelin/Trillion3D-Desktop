//! A source of calls (docs/design/commandes.md §3.9, §3.15): a connection of the entry
//! point, the interface, a script. It is owned by the thread that reads its calls, the one
//! writer of what is its own: the numbers of its calls and of its game actions, its scopes,
//! its bindings to players, the journal of its arguments, its keys of request kept, the
//! generation of the catalogue it saw first.

use t3dd_base::{SessionCounter, TrackId};

use crate::decl::Effect;
use crate::envelope::{ArgsRef, Envelope};
use crate::ids::{Author, AuthorId, AuthorKind, CallOrigin, InvocationId, SourceId};
use crate::play::PlayBindings;

/// The bit of the scope `admin`: the commands that touch the piloting itself.
const ADMIN_BIT: u16 = 1 << 8;
/// The bit of the scope `approve`: approving a confirmation.
const APPROVE_BIT: u16 = 1 << 9;

/// The scopes of a session: per class, granted, under confirmation, or neither; plus
/// `admin` and `approve` (docs/design/commandes.md §3.9.2). One scale of rights for the
/// whole engine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Grants {
    granted: u16,
    confirm: u16,
}

impl Grants {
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

    /// Whether `effect` is granted.
    pub const fn grants(self, effect: Effect) -> bool {
        self.granted & effect.bit() != 0
    }

    /// Whether `effect` waits for a person.
    pub const fn confirms(self, effect: Effect) -> bool {
        self.confirm & effect.bit() != 0
    }

    /// Whether `admin` is granted.
    pub const fn admin(self) -> bool {
        self.granted & ADMIN_BIT != 0
    }

    /// Whether `approve` is granted.
    pub const fn approve(self) -> bool {
        self.granted & APPROVE_BIT != 0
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
}

impl ArgsLog {
    /// Writes `args`. The ring follows `session.args_log_bytes` (`capacity`): allocated at
    /// the first call of the source, and again when the setting changes, what it held lost.
    pub(crate) fn write(&mut self, args: &[u8], capacity: u64) -> ArgsRef {
        let capacity = usize::try_from(capacity).unwrap_or(usize::MAX);
        if capacity != self.capacity {
            self.bytes = Vec::new();
            self.capacity = capacity;
            self.floor = self.end;
        }
        let len = args.len();
        if len == 0 || len > self.capacity {
            return ArgsRef::default();
        }
        let ring = u64::try_from(self.capacity).unwrap_or(u64::MAX);
        let mut at = self.end;
        let mut place = usize::try_from(at % ring).unwrap_or(0);
        if place + len > self.capacity {
            // The tail is too short: the argument starts the next turn.
            at += ring - u64::try_from(place).unwrap_or(0);
            place = 0;
        }
        if place + len > self.bytes.len() {
            // The first turn: the ring grows up to its capacity, never past it.
            self.bytes.resize(place + len, 0);
        }
        self.bytes[place..place + len].copy_from_slice(args);
        let len = u32::try_from(len).unwrap_or(u32::MAX);
        self.end = at + u64::from(len);
        ArgsRef { at, len }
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
    pub(crate) request_keys: std::collections::VecDeque<(String, Box<Envelope>)>,
    pub(crate) request_keys_kept: usize,
    pub(crate) subscriptions: Vec<crate::events::SubscriptionId>,
    pub(crate) waits: Vec<crate::jobs::Waiting>,
    /// The nearest deadline of `waits`, for an endpoint that asked for it.
    pub(crate) nearest: Option<crate::jobs::NearestWait>,
    /// A wait registered since the last ask brought `nearest` earlier.
    pub(crate) nearest_advanced: bool,
}

impl CallSource {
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
            request_keys: std::collections::VecDeque::new(),
            request_keys_kept: 0,
            subscriptions: Vec::new(),
            waits: Vec::new(),
            nearest: None,
            nearest_advanced: false,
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

    /// A source that replays a script: its numbers are the derived source of the replay.
    pub fn replay(run: u32, recorded: SourceId, grants: Grants) -> Self {
        let mut source = Self::new(
            recorded.number,
            CallOrigin::Script,
            grants.without_approve(),
            (AuthorKind::Person, 0),
            false,
        );
        source.id = SourceId::replay(run, recorded);
        source
    }

    /// Keeps the last `count` keys of request with their results.
    pub fn keep_request_keys(&mut self, count: usize) -> &mut Self {
        self.request_keys_kept = count;
        self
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
            seq: u32::try_from(seq).unwrap_or(u32::MAX),
        }
    }

    /// The next number of a game action of this source, set at acceptance.
    pub(crate) fn next_play_seq(&mut self) -> u32 {
        let seq = self.play_seq;
        self.play_seq = self.play_seq.wrapping_add(1);
        seq
    }

    /// Remembers the envelope of a call that carried a key of request: calling again with
    /// the key gives this result instead of applying again.
    pub fn remember(&mut self, envelope: &Envelope) {
        if self.request_keys_kept == 0 || envelope.invocation.source != self.id {
            return;
        }
        let Some(key) = envelope.request_key.as_deref() else {
            return;
        };
        self.request_keys.retain(|(known, _)| known != key);
        // The bound may have shrunk: the oldest go until there is room for this one.
        while self.request_keys.len() >= self.request_keys_kept {
            self.request_keys.pop_front();
        }
        self.request_keys
            .push_back((key.to_owned(), Box::new(envelope.duplicate())));
    }

    /// The envelope kept for `key`.
    pub(crate) fn kept(&self, key: &str) -> Option<Box<Envelope>> {
        self.request_keys
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, envelope)| Box::new(envelope.duplicate()))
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
    /// cancelled the call, or its connection ended). Its wait leaves now, with its place among `command.max_waiting_calls`,
    /// and the nearest deadline (`nearest_wait`) is set again without it; nothing answers it.
    /// Nothing changes when the call has no wait.
    pub fn drop_wait(&mut self, invocation: InvocationId) {
        let held = self.waits.len();
        self.waits
            .retain(|waiting| waiting.invocation != invocation);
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
}
