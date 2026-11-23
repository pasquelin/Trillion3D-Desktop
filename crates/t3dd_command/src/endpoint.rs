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
#[derive(Debug, Default)]
pub(crate) struct ArgsLog {
    bytes: Vec<u8>,
    /// The absolute position of `bytes[0]`.
    start: u64,
    capacity: usize,
}

impl ArgsLog {
    /// Writes `args`; allocated at the first call of the source.
    pub(crate) fn write(&mut self, args: &[u8], capacity: u64) -> ArgsRef {
        if self.capacity == 0 {
            self.capacity = usize::try_from(capacity).unwrap_or(usize::MAX);
            self.bytes
                .reserve(self.capacity.min(args.len().max(1) * 64));
        }
        if args.len() > self.capacity {
            return ArgsRef::default();
        }
        while self.bytes.len() + args.len() > self.capacity {
            let drop = (self.bytes.len() / 2).max(1).min(self.bytes.len());
            self.bytes.drain(..drop);
            self.start += u64::try_from(drop).unwrap_or(0);
        }
        let at = self.start + u64::try_from(self.bytes.len()).unwrap_or(0);
        self.bytes.extend_from_slice(args);
        ArgsRef {
            at,
            len: u32::try_from(args.len()).unwrap_or(u32::MAX),
        }
    }

    /// The arguments at `reference`, when still kept.
    pub(crate) fn read(&self, reference: ArgsRef) -> Option<&[u8]> {
        let from = usize::try_from(reference.at.checked_sub(self.start)?).ok()?;
        let to = from + usize::try_from(reference.len).ok()?;
        if reference.len == 0 {
            return None;
        }
        self.bytes.get(from..to)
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
    pub(crate) request_keys: Vec<(String, Box<Envelope>)>,
    pub(crate) request_keys_kept: usize,
    pub(crate) subscriptions: Vec<crate::events::SubscriptionId>,
    pub(crate) waits: Vec<crate::jobs::Waiting>,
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
            request_keys: Vec::new(),
            request_keys_kept: 0,
            subscriptions: Vec::new(),
            waits: Vec::new(),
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

    /// Changes the scopes: `approve` never given to an agent's origin.
    pub fn set_grants(&mut self, grants: Grants) {
        self.grants = if self.origin == CallOrigin::Local {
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
        let Some(key) = envelope.request_key.clone() else {
            return;
        };
        if self.request_keys_kept == 0 || envelope.invocation.source != self.id {
            return;
        }
        self.request_keys.retain(|(known, _)| *known != key);
        if self.request_keys.len() >= self.request_keys_kept {
            self.request_keys.remove(0);
        }
        self.request_keys
            .push((key, Box::new(envelope.duplicate())));
    }

    /// The envelope kept for `key`.
    pub(crate) fn kept(&self, key: &str) -> Option<Box<Envelope>> {
        self.request_keys
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, envelope)| Box::new(envelope.duplicate()))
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
    }
}
