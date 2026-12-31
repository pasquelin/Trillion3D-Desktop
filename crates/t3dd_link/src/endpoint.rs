//! The entry point of a host, in the form B (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md §3.1.1, §5): one thread
//! and its loop of `mio`, for every connection.
//!
//! [`Endpoint::open`] borrows the loop of the doorbell, makes the private folder, draws the
//! token, opens the socket and writes the announcement; nothing serves yet, and no thread is
//! made. [`Endpoint::serve`] runs the loop on the thread that calls it — the dedicated thread
//! the module asks of the scheduler — until [`EndpointHandle::stop`]; then every connection is
//! closed, every file of the host removed, and the loop given back to the doorbell. A
//! connection takes the number of its source from the registry when it greets. At rest the
//! thread sleeps in the wait of the system: no wake at a period, no timer; it wakes for a
//! connection, a message, the doorbell the frame rings when envelopes wait
//! (`OutboundWaker`), the nearest deadline of a wait of a connection, the deadline of an
//! answer a client leaves unread, the deadline of a greeting not come yet — the one
//! deadline a connection bears before it greets, gone once it greeted —, the nearest
//! expiry of a call waiting for a person, while one waits, or the deadline of a socket that
//! drains after a refusal, so that its client reads the refusal on any socket.
//!
//! A connection is checked before any exchange: on a socket of the Unix domain, its peer must
//! be our user (`getpeereid`, `SO_PEERCRED`); then its first message, bounded by
//! `link.greeting_max_bytes`, must be a greeting with the token, within
//! `link.greeting_timeout_ms`. A connection that has not greeted gives its place to a new one
//! when every place is taken; one that greeted never does. A message that cannot be read is
//! refused by its code; nothing panics.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::time::{Duration, Instant};

use mio::net::{TcpListener, TcpStream};
use mio::{Events, Interest, Token, Waker};
use t3dd_base::TrackId;
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, ClientSession, Envelope, InPlace,
    InvocationId, NearestWait, Registry, Status, codes as command_codes,
};

use crate::announce::{AnnouncedTransport, HostAnnouncement};
use crate::awake::Awake;
use crate::doorbell::{LentLoop, LinkDoorbell, WAKE, ring};
use crate::error::LinkError;
use crate::private::{self, HostFiles, MadeFiles};
use crate::settings::{KeepAwake, LinkSettings, LocalTransport, ScopeWord};
use crate::system::{self, BufferCeilings, BuffersSet};
use crate::token::SessionToken;
use crate::wire::{self, CallHeader, Hello, ToHost, WIRE, WireFault};

/// Fixed (structure): the token of the listening socket in the loop.
const LISTENER: Token = Token(0);
/// Fixed (structure): the token of the first connection; the others follow it.
const FIRST_CONNECTION: usize = 2;
/// Fixed (structure): the sockets a place of connection holds in the loop at most: its
/// connection, and one that drains after a refusal, as many draining as places.
const SOCKETS_OF_A_PLACE: usize = 2;
/// Fixed (structure): the token of the first socket that drains after a refusal: the high half
/// of the tokens, apart from those of the connections, which a place numbers from below.
const FIRST_DRAINING: usize = 1 << (usize::BITS - 1);
/// Fixed (structure): the tokens of draining sockets, numbered in turn from `FIRST_DRAINING`:
/// the high half but its last token, which the loop of the system may keep for itself.
const DRAINS_APART: usize = FIRST_DRAINING - 1;
/// The room, on the stack, a draining socket is read into and thrown away: the least a
/// connection reads into (`SOCKET_BUFFER_LEAST`), sized when the code is built, since a room on
/// the stack has its size then. It sets how many reads a drain takes, never how much it reads.
const DRAIN_ROOM: usize = t3dd_base::exact_usize_of_u64(crate::SOCKET_BUFFER_LEAST);

/// What a host says of itself in its announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostDescription {
    /// Its kind (`game`, `editor`, `server`…).
    pub kind: String,
    /// Its project.
    pub project: String,
    /// The absolute path of the folder of its project.
    pub project_folder: String,
}

impl HostDescription {
    /// What the host of `registry` says of itself: its kind, and the name and the folder of its
    /// project as the facade gave them to the registry — empty when it gave none, written as they are.
    pub fn of(registry: &Registry) -> Self {
        Self {
            kind: registry.host().kind.as_str().to_owned(),
            project: registry.project().to_owned(),
            project_folder: registry.project_folder().to_owned(),
        }
    }
}

/// What the loop counts, read by [`EndpointHandle::status`] without a lock.
#[derive(Default)]
struct Counters {
    open: AtomicU64,
    accepted: AtomicU64,
    peers_refused: AtomicU64,
    tokens_refused: AtomicU64,
    busy_refused: AtomicU64,
    malformed: AtomicU64,
    cut_slow: AtomicU64,
    unclaimed: AtomicU64,
    greetings_late: AtomicU64,
    greetings_displaced: AtomicU64,
    /// The acceptances the system refused, said in the journal alone.
    accepts_failed: AtomicU64,
}

/// What the counters say at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EndpointStatus {
    /// The connections open.
    pub open: u64,
    /// The connections accepted since the endpoint opened.
    pub accepted: u64,
    /// The peers refused before any exchange: another user.
    pub peers_refused: u64,
    /// The greetings refused: a wrong token, or another wire.
    pub tokens_refused: u64,
    /// The connections refused `busy`: every place taken.
    pub busy_refused: u64,
    /// The messages refused because they could not be read.
    pub malformed: u64,
    /// The connections cut because their client left an answer unread too long.
    pub cut_slow: u64,
    /// The envelopes no connection waited for.
    pub unclaimed: u64,
    /// The connections closed because they did not greet within `link.greeting_timeout_ms`.
    pub greetings_late: u64,
    /// The connections that had not greeted, closed to give their place to a new one.
    pub greetings_displaced: u64,
}

/// A value of a setting that takes effect without a restart, and the atomic word that carries
/// it from the writer of [`EndpointHandle::set_live`] to the loop.
trait HotValue: Copy + PartialEq {
    /// The atomic word that carries it.
    type Word;

    /// A word that holds `self`.
    fn into_word(self) -> Self::Word;

    /// What `word` holds now.
    fn load(word: &Self::Word) -> Self;

    /// Writes `self` to `word`.
    fn store(self, word: &Self::Word);
}

impl HotValue for u32 {
    type Word = AtomicU32;

    fn into_word(self) -> AtomicU32 {
        AtomicU32::new(self)
    }

    fn load(word: &AtomicU32) -> Self {
        word.load(Ordering::Relaxed)
    }

    fn store(self, word: &AtomicU32) {
        word.store(self, Ordering::Relaxed);
    }
}

impl HotValue for u64 {
    type Word = AtomicU64;

    fn into_word(self) -> AtomicU64 {
        AtomicU64::new(self)
    }

    fn load(word: &AtomicU64) -> Self {
        word.load(Ordering::Relaxed)
    }

    fn store(self, word: &AtomicU64) {
        word.store(self, Ordering::Relaxed);
    }
}

impl HotValue for ScopeWord {
    type Word = AtomicU64;

    fn into_word(self) -> AtomicU64 {
        AtomicU64::new(self.bits())
    }

    fn load(word: &AtomicU64) -> Self {
        Self::from_bits(word.load(Ordering::Relaxed))
    }

    fn store(self, word: &AtomicU64) {
        word.store(self.bits(), Ordering::Relaxed);
    }
}

impl HotValue for KeepAwake {
    type Word = AtomicU32;

    fn into_word(self) -> AtomicU32 {
        AtomicU32::new(self as u32)
    }

    fn load(word: &AtomicU32) -> Self {
        match word.load(Ordering::Relaxed) {
            held if held == Self::Never as u32 => Self::Never,
            held if held == Self::WhileConnected as u32 => Self::WhileConnected,
            _ => Self::DuringCalls,
        }
    }

    fn store(self, word: &AtomicU32) {
        word.store(self as u32, Ordering::Relaxed);
    }
}

/// Writes `value` to `word` when it differs: whether it did.
fn write_word<T: HotValue>(word: &T::Word, value: T) -> bool {
    let differs = T::load(word) != value;
    if differs {
        value.store(word);
    }
    differs
}

/// Declares, from one list, the settings `link.*` that take effect without a restart: their
/// values as the loop holds them ([`HotSettings`], each read from the settings by the reader
/// named beside it), and their words ([`HotWords`]), made, written and read field by field. A
/// setting is named once, here: none can be held by one and forgotten by another.
macro_rules! hot_settings {
    ($($field:ident: $value:ty = $reader:path,)*) => {
        /// The settings `link.*` that take effect without a restart, as the loop holds them:
        /// read from the settings when the endpoint opens, then from the words of [`HotWords`]
        /// when they change. `link.socket_dir`, `link.local_transport` and
        /// `link.max_message_bytes` are not among them: they serve the opening and the
        /// announcement alone, and wait for the module to start again.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        struct HotSettings {
            $($field: $value,)*
        }

        impl HotSettings {
            /// The values of `settings` that take effect without a restart: a walk of its
            /// lists of scopes, nothing copied.
            fn of(settings: &LinkSettings) -> Self {
                Self {
                    $($field: $reader(settings),)*
                }
            }
        }

        /// The settings that take effect without a restart, one atomic word each, the three
        /// sets of scopes in one, and the count of their changes: written by the one writer of
        /// [`EndpointHandle::set_live`], read by the loop at the start of a turn, once the
        /// count moved. No lock, no allocation.
        struct HotWords {
            $($field: <$value as HotValue>::Word,)*
            /// The changes written since the endpoint opened.
            changes: AtomicU64,
        }

        impl HotWords {
            /// The words of `values`, no change counted.
            fn new(values: HotSettings) -> Self {
                Self {
                    $($field: values.$field.into_word(),)*
                    changes: AtomicU64::new(0),
                }
            }

            /// Writes each word that differs from `values`: whether one did. The count is
            /// raised once after the words, so that the loop that reads it reads them all.
            fn write(&self, values: HotSettings) -> bool {
                let mut changed = false;
                $(changed |= write_word(&self.$field, values.$field);)*
                if changed {
                    self.changes.fetch_add(1, Ordering::Release);
                }
                changed
            }

            /// The values of the words, now. Two changes written while they are read may mix,
            /// each value valid; the second raised the count after its words, so the next turn
            /// reads again.
            fn read(&self) -> HotSettings {
                HotSettings {
                    $($field: <$value as HotValue>::load(&self.$field),)*
                }
            }
        }
    };
}

hot_settings! {
    max_connections: u32 = LinkSettings::max_connections,
    socket_buffer_bytes: u64 = LinkSettings::socket_buffer_bytes,
    write_timeout_ms: u32 = LinkSettings::write_timeout_ms,
    greeting_timeout_ms: u32 = LinkSettings::greeting_timeout_ms,
    greeting_max_bytes: u64 = LinkSettings::greeting_max_bytes,
    keep_awake: KeepAwake = LinkSettings::keep_awake,
    scopes: ScopeWord = ScopeWord::of,
}

impl HotSettings {
    /// The places of connections, from `link.max_connections`.
    fn places(&self) -> usize {
        usize::try_from(self.max_connections).unwrap_or(usize::MAX)
    }

    /// How long an answer may stay unread, from `link.write_timeout_ms`.
    fn write_timeout(&self) -> Duration {
        Duration::from_millis(u64::from(self.write_timeout_ms))
    }

    /// How long a connection may stay without a greeting, from `link.greeting_timeout_ms`.
    fn greeting_timeout(&self) -> Duration {
        Duration::from_millis(u64::from(self.greeting_timeout_ms))
    }
}

impl HotWords {
    /// The changes written so far: read before the words, so that they hold at least those.
    fn changes(&self) -> u64 {
        self.changes.load(Ordering::Acquire)
    }
}

/// What the loop and its handles share.
struct Shared {
    /// The waker of the doorbell the loop is borrowed from.
    waker: Arc<Waker>,
    stopping: AtomicBool,
    /// The settings that take effect without a restart.
    hot: HotWords,
    counters: Counters,
}

impl Shared {
    fn wake(&self) {
        ring(&self.waker);
    }
}

/// A handle on an endpoint: stops it, gives it the settings that take effect without a
/// restart, wakes it, reads its counters. It can be cloned and sent to any thread.
#[derive(Clone)]
pub struct EndpointHandle(Arc<Shared>);

impl EndpointHandle {
    /// Stops the loop: it closes every connection, removes the files of the host, and
    /// [`Endpoint::serve`] returns.
    pub fn stop(&self) {
        self.0.stopping.store(true, Ordering::Release);
        self.0.wake();
    }

    /// Gives the loop the values of `settings` that take effect without a restart: each one
    /// that differs from its word is written, then the count of the changes raised and the
    /// doorbell rung; when none differs — the values it holds, or a change of
    /// `link.socket_dir`, `link.local_transport` or `link.max_message_bytes` alone, which wait
    /// for the module to start again —, nothing is written and nothing rings. Whether a word
    /// changed and the doorbell rang. One writer at a time (the module, at node S3): no lock,
    /// no allocation; a dozen atomic accesses, and one call to the system when one changed.
    /// Two writers at once could leave words mixed that neither wrote, until the next change.
    pub fn set_live(&self, settings: &LinkSettings) -> bool {
        let changed = self.0.hot.write(HotSettings::of(settings));
        if changed {
            self.0.wake();
        }
        changed
    }

    /// The counters, now.
    pub fn status(&self) -> EndpointStatus {
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let counters = &self.0.counters;
        EndpointStatus {
            open: read(&counters.open),
            accepted: read(&counters.accepted),
            peers_refused: read(&counters.peers_refused),
            tokens_refused: read(&counters.tokens_refused),
            busy_refused: read(&counters.busy_refused),
            malformed: read(&counters.malformed),
            cut_slow: read(&counters.cut_slow),
            unclaimed: read(&counters.unclaimed),
            greetings_late: read(&counters.greetings_late),
            greetings_displaced: read(&counters.greetings_displaced),
        }
    }
}

/// The listening socket.
enum Listener {
    #[cfg(unix)]
    Unix(mio::net::UnixListener),
    Tcp(TcpListener),
}

/// The socket of a connection.
enum Stream {
    #[cfg(unix)]
    Unix(mio::net::UnixStream),
    Tcp(TcpStream),
}

impl io::Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.read(buf),
            Self::Tcp(stream) => stream.read(buf),
        }
    }
}

impl io::Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.write(buf),
            Self::Tcp(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.flush(),
            Self::Tcp(stream) => stream.flush(),
        }
    }
}

impl mio::event::Source for Stream {
    fn register(
        &mut self,
        registry: &mio::Registry,
        token: Token,
        interests: Interest,
    ) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.register(registry, token, interests),
            Self::Tcp(stream) => stream.register(registry, token, interests),
        }
    }

    fn reregister(
        &mut self,
        registry: &mio::Registry,
        token: Token,
        interests: Interest,
    ) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.reregister(registry, token, interests),
            Self::Tcp(stream) => stream.reregister(registry, token, interests),
        }
    }

    fn deregister(&mut self, registry: &mio::Registry) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.deregister(registry),
            Self::Tcp(stream) => stream.deregister(registry),
        }
    }
}

impl Stream {
    /// Asks the buffers of `link.socket_buffer_bytes`, bounded by the ceilings of the system.
    fn set_buffers(&self, wanted: u64, ceilings: BufferCeilings) -> BuffersSet {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => system::set_buffers(stream, wanted, ceilings),
            Self::Tcp(stream) => system::set_buffers(stream, wanted, ceilings),
        }
    }

    /// The buffer of sending the system holds for it, when the system says.
    fn send_buffer_bytes(&self) -> Option<u64> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => system::send_buffer_bytes(stream),
            Self::Tcp(stream) => system::send_buffer_bytes(stream),
        }
    }

    /// Closes its side of writing: its peer reads the end of the stream after what was written.
    /// The same call on every system, a socket of TCP included.
    fn end_writing(&self) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.shutdown(std::net::Shutdown::Write),
            Self::Tcp(stream) => stream.shutdown(std::net::Shutdown::Write),
        }
    }

    /// Sends what it is given at once on the loopback of TCP, never held back to join what
    /// follows: an answer is small and its client waits for it. Nothing to ask of a socket of
    /// the Unix domain.
    fn write_at_once(&self) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(_) => Ok(()),
            Self::Tcp(stream) => stream.set_nodelay(true),
        }
    }

    /// Whether the peer is the user `expected`; always, when nothing is expected (the
    /// loopback of TCP, whose token alone protects it).
    fn peer_is(&self, expected: Option<u32>) -> bool {
        match (self, expected) {
            (_, None) => true,
            #[cfg(unix)]
            (Self::Unix(stream), Some(user)) => system::peer_user(stream) == Some(user),
            (Self::Tcp(_), Some(_)) => false,
        }
    }
}

/// One connection.
struct Connection {
    stream: Stream,
    /// Its token in the loop.
    token: Token,
    /// Whether the loop says when its socket takes more: while some of `outbox` waits.
    writable_asked: bool,
    /// Its rank among the connections accepted: the lowest is the oldest.
    rank: u64,
    /// When it is closed if it has not greeted yet.
    greeting_due: Instant,
    /// The bytes read and not yet taken as messages.
    inbox: Vec<u8>,
    /// The bytes to write.
    outbox: Vec<u8>,
    /// The room its inbox and its outbox keep once empty: `link.socket_buffer_bytes` when it
    /// was accepted, at least the least the setting asks of the system; a longer message gives
    /// back what it took past it.
    room: usize,
    /// The bytes of `outbox` written.
    sent: usize,
    /// Since when its client took no byte of what waits, while some does: nothing of what it
    /// sends runs meanwhile, read at most one whole message ahead, so that what it is sent never
    /// grows while it reads nothing.
    blocked_since: Option<Instant>,
    /// Its source of calls, once it greeted.
    source: Option<Box<CallSource>>,
    /// What tells the client that greeted: that of each call that does not say its own.
    session: Option<ClientSession>,
    /// Whether it greeted as a terminal: a source is taken back only by the same kind.
    terminal: bool,
    /// Whether a call of it that waits for a person is held until she answers: its welcome said so.
    held_for_person: bool,
    /// Whether its client reads that a person has a request in front of her: its greeting said so.
    hears_on_screen: bool,
    /// The nearest deadline of the waits of its source.
    nearest: Option<NearestWait>,
    /// The calls waiting for their envelope.
    pending: Vec<Awaited>,
    /// The calls of `pending` that a bound of their own ends ([`Awaited::until`]): nothing to
    /// look at on a connection without one.
    pending_bounded: usize,
    /// To close once what it has to write is written: a refusal ends it.
    closing: bool,
    /// Its client sent its last byte: it is closed once its calls are answered and written, those
    /// that wait for a person given up.
    input_ended: bool,
    /// Its socket failed, or its peer is gone.
    gone: bool,
}

/// A call waiting for its envelope.
struct Awaited {
    /// The invocation whose envelope answers it: its own, or the first call of its key of
    /// request still in flight, which it joined.
    invocation: InvocationId,
    /// The number its client gave.
    id: u64,
    /// When it stops waiting: a call again joined under its key to a first call nobody waits for
    /// any more (one waiting for a person, one whose connection went), bounded by its own
    /// `wait_ms` as any wait of a call (`Registry::joined_wait`), then told that its first call
    /// runs still; `None` for any other call, which its answer ends.
    until: Option<Instant>,
    /// Whether it waits for the person in front of the host: a client that sent its last byte gave
    /// it up, and its request must leave her.
    for_person: bool,
    /// Whether its client was told that a person has a request in front of her.
    told_on_screen: bool,
}

/// The bounds an answer is held to: the bound of a message, and what a key of request keeps.
#[derive(Clone, Copy)]
pub(crate) struct AnswerBounds {
    pub(crate) message: u64,
    pub(crate) keys: u64,
}

impl AnswerBounds {
    /// The bounds of an answer to a call of `source`: `message`, and what its table keeps as it
    /// holds it (`CallSource::request_keys_bytes`), the bound its answer is measured against;
    /// none when it keeps no key.
    fn of(message: u64, source: Option<&CallSource>) -> Self {
        Self {
            message,
            keys: source
                .and_then(CallSource::request_keys_bytes)
                .unwrap_or(u64::MAX),
        }
    }

    /// The lower of the two bounds: what an answer kept whole holds in.
    fn lower(self) -> u64 {
        self.message.min(self.keys)
    }
}

impl Connection {
    fn new(stream: Stream, token: Token, rank: u64, greeting_due: Instant, room: usize) -> Self {
        Self {
            stream,
            token,
            writable_asked: false,
            rank,
            greeting_due,
            inbox: Vec::new(),
            outbox: Vec::new(),
            room,
            sent: 0,
            blocked_since: None,
            source: None,
            session: None,
            terminal: false,
            held_for_person: false,
            hears_on_screen: false,
            nearest: None,
            pending: Vec::new(),
            pending_bounded: 0,
            closing: false,
            input_ended: false,
            gone: false,
        }
    }

    /// Writes what waits, as far as the socket takes it, at `now`: a client that takes a byte
    /// is not blocked since before it. While some waits, the loop says when the socket takes
    /// more; once nothing does, it says nothing more of it.
    fn flush(&mut self, now: Instant, registry: &mio::Registry) {
        let before = self.sent;
        while self.sent < self.outbox.len() {
            match self.stream.write(&self.outbox[self.sent..]) {
                Ok(0) => {
                    self.gone = true;
                    return;
                }
                Ok(written) => self.sent += written,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => {
                    self.gone = true;
                    return;
                }
            }
        }
        if self.sent == self.outbox.len() {
            self.outbox.clear();
            self.sent = 0;
            self.blocked_since = None;
            if self.outbox.capacity() > self.room {
                self.outbox.shrink_to(self.room);
            }
        } else if self.sent > before || self.blocked_since.is_none() {
            self.blocked_since = Some(now);
        }
        let blocked = self.blocked_since.is_some();
        if blocked != self.writable_asked {
            let interest = if blocked {
                Interest::READABLE | Interest::WRITABLE
            } else {
                Interest::READABLE
            };
            if registry
                .reregister(&mut self.stream, self.token, interest)
                .is_err()
            {
                self.gone = true;
                return;
            }
            self.writable_asked = blocked;
        }
    }

    /// Refuses with `code`, of the call `id` when one is named; `closing` ends the connection
    /// once the refusal is written.
    fn refuse(&mut self, id: Option<u64>, code: t3dd_base::ErrorCode, why: &str, closing: bool) {
        wire::write_refused(&mut self.outbox, id, code.as_str(), why);
        self.closing |= closing;
    }

    /// Whether its client waits for something: the welcome of its greeting, an answer, or the end of
    /// one half written.
    fn is_waited_for(&self) -> bool {
        self.source.is_none() || !self.pending.is_empty() || !self.outbox.is_empty()
    }

    /// Whether a call waits here for the answer of `invocation`.
    fn waits_for(&self, invocation: InvocationId) -> bool {
        let mut pending = self.pending.iter();
        pending.any(|awaited| awaited.invocation == invocation)
    }

    /// Tells its client, once a call, that a person has a request in front of her, for each call that
    /// waits for her: the client waits for as long as she may take.
    fn say_on_screen(&mut self) {
        if !self.hears_on_screen {
            return;
        }
        for awaited in &mut self.pending {
            if awaited.for_person && !std::mem::replace(&mut awaited.told_on_screen, true) {
                wire::write_on_screen(&mut self.outbox, awaited.id);
            }
        }
    }

    /// Refuses the call `id`, a call again of a key whose call already waits on this connection:
    /// `busy`, worth retrying, written as any answer now, never kept, its key left in flight for
    /// the call that waits, whose answer comes to it. Called again once that one is answered, it
    /// finds the answer kept.
    fn refuse_call_again(&mut self, registry: &Registry, id: u64, most: u64) {
        let busy = Envelope::call_again_waits(registry.retry_after_ms(TrackId::MAIN));
        self.answer_short(registry, id, &busy, most);
    }

    /// Adds `awaited` to the calls that wait, counted among those a bound of their own ends when
    /// it has one, here and in `bounded`, the count of the endpoint.
    fn wait_for(&mut self, awaited: Awaited, bounded: &mut usize) {
        let counted = usize::from(awaited.until.is_some());
        self.pending_bounded += counted;
        *bounded += counted;
        self.pending.push(awaited);
    }

    /// Takes the call at `at` out of those that wait, and out of the count of those a bound of
    /// their own ends, here and in `bounded`, the count of the endpoint.
    fn stop_waiting(&mut self, at: usize, bounded: &mut usize) -> Awaited {
        let awaited = self.pending.swap_remove(at);
        let counted = usize::from(awaited.until.is_some());
        self.pending_bounded -= counted;
        *bounded -= counted;
        awaited
    }

    /// Answers the call `id`, a call again joined under its key to the call `invocation`, that
    /// its first call runs still: `command.timeout`, worth retrying by the same key after the
    /// delay `busy` advises, never kept.
    fn answer_runs_still(
        &mut self,
        registry: &Registry,
        id: u64,
        invocation: InvocationId,
        most: u64,
    ) {
        let runs = Envelope::first_runs_still(invocation, registry.retry_after_ms(TrackId::MAIN));
        self.answer_short(registry, id, &runs, most);
    }

    /// Refuses the call `id` with the refusal `kept` is, a short envelope a key keeps in the
    /// place of an answer (`Envelope::in_place`): its code and its text, as it was first said.
    /// On this rare path, its text is made once.
    fn refuse_as_kept(&mut self, id: u64, kept: &Envelope) {
        if let Some(error) = kept.error.as_ref() {
            self.refuse(Some(id), error.code(), &error.0.message.to_string(), false);
        }
    }

    /// Writes `short`, an envelope the link made, as the answer to the call `id`: a few hundred
    /// bytes without result, always written within any bound.
    fn answer_short(&mut self, registry: &Registry, id: u64, short: &Envelope, most: u64) {
        let mut message = wire::start_answer(&mut self.outbox, id);
        if short.write_json(registry, message.body()).is_err() {
            message.abandon();
        } else {
            let _whole = message.end(most);
        }
    }

    /// The answer to the call `id`, kept under its key of request with the measure of its
    /// message, its head the widest: `envelope` as JSON, kept whole when it holds in the bound of
    /// a message and in what a key keeps; otherwise a short envelope is kept in its place, at its
    /// own measure: a short `pending` for a call that runs still, a refusal that says the call ran
    /// for an answer of end. Past what a key keeps, the answer is written whole. Past the bound of
    /// a message, or without JSON, that short envelope is what is written: the short `pending`,
    /// with its job to follow, or the refusal. A refusal kept in place of an answer is said again
    /// as it was said, never applied again.
    fn answer(&mut self, registry: &Registry, id: u64, envelope: &Envelope, message_bound: u64) {
        let bounds = AnswerBounds::of(message_bound, self.source.as_deref());
        if envelope.kept_in_place().is_some() {
            self.refuse_as_kept(id, envelope);
            return;
        }
        let mut message = wire::start_answer(&mut self.outbox, id);
        let written = envelope.write_json(registry, message.body());
        let head = message.head_bytes();
        let kept = kept_measure(message.length(), head);
        let refused = if written.is_err() {
            message.abandon();
            Some(InPlace::Unwritable)
        } else if message.end(bounds.message) {
            None
        } else {
            // The answer taken back, the room it took is given back down to what the longest
            // answer admitted needs: one cost, on this rare path.
            let room = usize::try_from(bounds.message)
                .map_or(usize::MAX, |most| most.saturating_add(head));
            self.outbox.shrink_to(room);
            Some(InPlace::TooLong)
        };
        let keyed = envelope.request_key.is_some();
        // Made once, only when it is written or kept: nothing is kept of an answer without a key.
        let in_place = refused
            .or((keyed && kept > bounds.keys).then_some(InPlace::TooLong))
            .map(|said| envelope.in_place(said, bounds.lower()));
        match (refused, &in_place) {
            (Some(_), Some(short)) if envelope.status == Status::Pending => {
                self.answer_short(registry, id, short, bounds.message);
            }
            (Some(_), Some(short)) => self.refuse_as_kept(id, short),
            _ => {}
        }
        let Some(source) = self.source.as_mut().filter(|_| keyed) else {
            return;
        };
        match in_place {
            None => source.remember(envelope, kept),
            Some(in_place) => {
                let bytes = in_place.kept_bytes(registry, wire::widest_answer_head());
                source.remember(&in_place, bytes);
            }
        }
    }
}

/// An endpoint open, not serving yet.
pub struct Endpoint {
    registry: Arc<Registry>,
    listener: Listener,
    shared: Arc<Shared>,
    token: SessionToken,
    announcement: HostAnnouncement,
    /// The settings that take effect without a restart, as the loop read them last.
    hot: HotSettings,
    /// The count of the changes of the hot words when the loop read them last.
    hot_read: u64,
    /// `command.request_keys_kept` and `command.request_keys_bytes` as the loop gave them last to
    /// every source, living and gone.
    keys_bounds: (usize, u64),
    ceilings: BufferCeilings,
    /// The user a peer must be; `None` on the loopback of TCP.
    expected_user: Option<u32>,
    /// The system refused an acceptance: the connections that wait are accepted at the next
    /// wake.
    accept_again: bool,
    connections: Vec<Option<Connection>>,
    /// The sources of connections gone, kept for their keys of request, the oldest first.
    retired: VecDeque<Retired>,
    /// The instant of the last turn, which the sources of the connections it closes count from.
    turned_at: Instant,
    /// The calls of every connection that a bound of their own ends (`Awaited::until`): the
    /// sum of their counts, so that a turn and the sleep of the loop look at no connection while
    /// it is 0.
    pending_bounded: usize,
    /// The sockets closed after a refusal, draining until their client reads it, the nearest
    /// deadline first; at most `link.max_connections`.
    draining: VecDeque<Draining>,
    /// The number of the last socket that started to drain, in turn below `DRAINS_APART`.
    drains_started: usize,
    /// The acceptances a test has the system refuse, the connections left in its queue.
    #[cfg(all(test, unix))]
    accepts_to_refuse: u32,
    /// The files it made, removed when it goes: declared after the sockets, so that they close
    /// first.
    _files: MadeFiles,
    /// The loop borrowed from the doorbell, given back as it drops: declared last, so that the
    /// files are gone before the next life can borrow it and write files of the same names.
    poll: LentLoop,
}

impl Endpoint {
    /// Opens the entry point of `registry`: borrows the loop of `doorbell`, then makes the
    /// private folder of `link.socket_dir`, the token, the socket of `link.local_transport`, the
    /// announcement of `host`. Its connections take the numbers of their sources from the
    /// registry. Nothing serves until [`Endpoint::serve`], and no thread is made; an opening that
    /// fails gives the loop back.
    ///
    /// # Errors
    ///
    /// `module.earlier_thread_alive` while a life before still holds the loop; the codes of
    /// the private folder, the token and the socket otherwise.
    pub fn open(
        registry: Arc<Registry>,
        settings: &LinkSettings,
        host: &HostDescription,
        doorbell: &LinkDoorbell,
    ) -> Result<Self, LinkError> {
        Self::open_in(registry, settings, host, doorbell, private::fallback_root())
    }

    /// [`Endpoint::open`], the fallback folder made under `fallback_root`.
    pub(crate) fn open_in(
        registry: Arc<Registry>,
        settings: &LinkSettings,
        host: &HostDescription,
        doorbell: &LinkDoorbell,
        fallback_root: &Path,
    ) -> Result<Self, LinkError> {
        let (poll, waker) = doorbell.lend()?;
        let pid = std::process::id();
        let unix_wanted = settings.local_transport() != LocalTransport::Tcp;
        let fits = |path: &Path| !unix_wanted || socket_fits(path);
        let set = settings.socket_dir();
        let files = private::prepare(set.as_deref(), fallback_root, pid, &fits)?;
        let mut made = MadeFiles::new();
        let token = SessionToken::draw().map_err(|_| LinkError::NoRandom)?;
        made.takes(&files.token);
        private::write_private_file(&files.token, token.to_text().as_bytes())?;
        let (mut listener, transport) = listen(settings.local_transport(), &files, &mut made)?;
        match &mut listener {
            #[cfg(unix)]
            Listener::Unix(listener) => {
                poll.registry()
                    .register(listener, LISTENER, Interest::READABLE)
            }
            Listener::Tcp(listener) => {
                poll.registry()
                    .register(listener, LISTENER, Interest::READABLE)
            }
        }
        .map_err(LinkError::io("listening in the loop"))?;
        let expected_user = match &listener {
            #[cfg(unix)]
            Listener::Unix(_) => Some(system::our_user()),
            Listener::Tcp(_) => None,
        };
        let announcement = HostAnnouncement {
            wire: WIRE.to_owned(),
            pid,
            host: host.kind.clone(),
            project: host.project.clone(),
            project_folder: host.project_folder.clone(),
            transport,
            token_file: files.token.clone(),
            max_message_bytes: settings.max_message_bytes(),
        };
        made.takes(&files.announcement);
        private::write_private_file(&files.announcement, &announcement.to_json()?)?;
        let hot = HotSettings::of(settings);
        let registry_keys_bounds = registry.request_keys_bounds();
        Ok(Self {
            registry,
            listener,
            shared: Arc::new(Shared {
                waker,
                stopping: AtomicBool::new(false),
                hot: HotWords::new(hot),
                counters: Counters::default(),
            }),
            token,
            announcement,
            hot,
            hot_read: 0,
            keys_bounds: registry_keys_bounds,
            ceilings: system::buffer_ceilings(),
            expected_user,
            accept_again: false,
            connections: Vec::new(),
            retired: VecDeque::new(),
            turned_at: Instant::now(),
            pending_bounded: 0,
            draining: VecDeque::new(),
            drains_started: 0,
            #[cfg(all(test, unix))]
            accepts_to_refuse: 0,
            _files: made,
            poll,
        })
    }

    /// A handle on the endpoint.
    pub fn handle(&self) -> EndpointHandle {
        EndpointHandle(Arc::clone(&self.shared))
    }

    /// The announcement written for the host.
    pub fn announcement(&self) -> &HostAnnouncement {
        &self.announcement
    }

    /// The user a peer must be, for the tests that stand for another user.
    #[cfg(all(test, unix))]
    pub(crate) fn expect_peer(&mut self, user: Option<u32>) {
        self.expected_user = user;
    }

    /// Serves on the calling thread until [`EndpointHandle::stop`], the outbound queue read once
    /// before the first wait, so that an answer put there while no life held the loop is not
    /// left waiting for a wake. At the stop, every connection is closed, every source given back
    /// to the registry, every file of the host removed, and the loop given back to its doorbell,
    /// once for this life. An error of the wait of the system ends it the same way, and is given
    /// back.
    ///
    /// # Errors
    ///
    /// The wait of the system failed (`command.io_failed`).
    pub fn serve(mut self) -> Result<(), LinkError> {
        // The envelopes put in the outbound queue while no life held the loop are read once,
        // before the first wait: their sources ended with the life before, so each one is kept
        // for its job or counted unclaimed, never left for a wake that may not come. The fence
        // stands between the mark `lent`, raised when this life borrowed the loop, and this
        // reading of the queue; the waker puts one between its envelope and its reading of the
        // mark: an envelope put after is seen here, or rings this life.
        fence(Ordering::SeqCst);
        self.route_outbound();
        // Taken once, for the most places the setting admits, whatever is set after: a burst is
        // read in one turn.
        let most = usize::try_from(crate::CONNECTIONS_MOST).unwrap_or(usize::MAX);
        let mut events = Events::with_capacity(
            FIRST_CONNECTION.saturating_add(most.saturating_mul(SOCKETS_OF_A_PLACE)),
        );
        // Held on this thread, and ended with the loop.
        let mut awake = Awake::default();
        let outcome = loop {
            awake.follow(self.wants_awake());
            let timeout = self.next_timeout(Instant::now());
            match self.poll.poll(&mut events, timeout) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => break Err(LinkError::io("waiting in the loop")(error)),
            }
            if self.shared.stopping.load(Ordering::Acquire) {
                break Ok(());
            }
            self.turn(&events, Instant::now());
        };
        self.close_all();
        outcome
    }

    /// One turn of the loop, once its wait gave `events`, at `now`, the time read at the wake:
    /// the settings changed, the connections open, the new ones, the envelopes for the
    /// endpoint, the waits, the writes. The connections open are read, and those ended closed,
    /// before a new one is accepted: a client that comes back at once to take its source back
    /// finds it given back by the connection it left.
    fn turn(&mut self, events: &Events, now: Instant) {
        self.turned_at = now;
        self.read_hot_settings();
        self.follow_key_settings();
        let mut arrivals = false;
        for event in events {
            match event.token() {
                LISTENER => arrivals = true,
                WAKE => {}
                token if token.0 >= FIRST_DRAINING => self.drain(token),
                Token(token) => {
                    let slot = token - FIRST_CONNECTION;
                    let read = event.is_writable() && self.write_then_read(slot, now);
                    if !read && (event.is_readable() || event.is_read_closed() || event.is_error())
                    {
                        self.read_from(slot, now);
                    }
                }
            }
        }
        if arrivals || self.accept_again {
            self.flush_all(now);
            self.accept_all(now);
        }
        // A call no person confirmed in time is told at its hour, routed in this turn: a call
        // again that joined it hears it too.
        if self
            .registry
            .confirmations_time_left()
            .is_some_and(|left| left.is_zero())
        {
            self.registry.expire_confirmations();
        }
        self.route_outbound();
        self.serve_waits();
        self.answer_runs_out(now);
        if self.registry.request_on_screen() {
            for connection in self.connections.iter_mut().flatten() {
                connection.say_on_screen();
            }
        }
        self.flush_all(now);
        self.close_drained_past(now);
        self.leave_past_the_time(now);
    }

    /// One turn of the loop driven by a test: its wait bounded by `wait`, its time `now` the
    /// test's own, so that a deadline is reached without waiting for it.
    #[cfg(all(test, unix))]
    pub(crate) fn turn_at(
        &mut self,
        events: &mut Events,
        wait: Option<Duration>,
        now: Instant,
    ) -> io::Result<()> {
        self.poll.poll(events, wait)?;
        self.turn(events, now);
        Ok(())
    }

    /// The longest message read or written once a connection greeted: `link.max_message_bytes`
    /// as the endpoint opened, the bound its announcement says to every client; a value changed
    /// after waits for the module to start again.
    fn bound(&self) -> u64 {
        self.announcement.max_message_bytes
    }

    /// Whether a client keeps the program at a normal priority now (`link.keep_awake`).
    pub(crate) fn wants_awake(&self) -> bool {
        let mut open = self.connections.iter().flatten();
        match self.hot.keep_awake {
            KeepAwake::Never => false,
            KeepAwake::DuringCalls => open.any(Connection::is_waited_for),
            KeepAwake::WhileConnected => open.next().is_some(),
        }
    }

    /// The places of connections, from `link.max_connections`.
    fn places(&self) -> usize {
        self.hot.places()
    }

    /// `command.request_keys_kept` and `command.request_keys_bytes`, read once per turn (two atomic
    /// reads): changed, every source, living and gone, follows them now, so that the memory of a
    /// source gone goes down without waiting for its client to come back.
    fn follow_key_settings(&mut self) {
        let bounds = self.registry.request_keys_bounds();
        if bounds == self.keys_bounds {
            return;
        }
        self.keys_bounds = bounds;
        let living = self
            .connections
            .iter_mut()
            .flatten()
            .filter_map(|connection| connection.source.as_deref_mut());
        let gone = self.retired.iter_mut().map(|retired| &mut *retired.source);
        for source in living.chain(gone) {
            source.follow_request_keys(bounds);
        }
    }

    /// The settings that take effect without a restart, read again from their words when their
    /// count moved since the last read; nothing otherwise. What takes effect at once does: the
    /// sources gone past the places. The rest takes effect at its use: the places at the next
    /// acceptance, the buffers and the deadline of a greeting for the next connections, the
    /// bound of a greeting at the next message read, the deadline of an answer unread at the
    /// next turn, the scopes at the next greeting.
    fn read_hot_settings(&mut self) {
        let changes = self.shared.hot.changes();
        if changes == self.hot_read {
            return;
        }
        self.hot_read = changes;
        self.hot = self.shared.hot.read();
        self.forget_past_the_places();
    }

    /// How long the loop may sleep: until the nearest deadline of a wait of a source, of a call
    /// again joined under its key that waits its own bound, of an answer left unread, of a
    /// greeting not come yet, of a call waiting for a person, of a socket that drains after a
    /// refusal, or of the return of a client gone whose source plays; for ever when none is.
    pub(crate) fn next_timeout(&self, now: Instant) -> Option<Duration> {
        let unread = self.hot.write_timeout();
        let confirmation = self.registry.confirmations_time_left();
        let drained = self
            .draining
            .front()
            .map(|draining| draining.due.saturating_duration_since(now));
        let back = self.hot.greeting_timeout();
        let returns = self
            .retired
            .iter()
            .filter(|retired| retired.source.plays())
            .map(|retired| (retired.gone_at + back).saturating_duration_since(now));
        self.connections
            .iter()
            .flatten()
            .filter_map(|connection| {
                let wait = connection
                    .nearest
                    .as_ref()
                    .and_then(|nearest| nearest.time_left(&self.registry));
                let write = connection
                    .blocked_since
                    .map(|since| (since + unread).saturating_duration_since(now));
                let greeting = connection
                    .source
                    .is_none()
                    .then(|| connection.greeting_due.saturating_duration_since(now));
                let joined = (self.pending_bounded > 0 && connection.pending_bounded > 0)
                    .then(|| {
                        connection
                            .pending
                            .iter()
                            .filter_map(|awaited| awaited.until)
                            .min()
                    })
                    .flatten()
                    .map(|until| until.saturating_duration_since(now));
                [wait, write, greeting, joined].into_iter().flatten().min()
            })
            .chain(confirmation)
            .chain(drained)
            .chain(returns)
            .min()
    }

    /// Accepts every connection that waits, at `now`.
    pub(crate) fn accept_all(&mut self, now: Instant) {
        loop {
            let refused = self.refuses_an_accept();
            let accepted = match &self.listener {
                _ if refused => Err(io::Error::other("refused by a test")),
                #[cfg(unix)]
                Listener::Unix(listener) => {
                    listener.accept().map(|(stream, _)| Stream::Unix(stream))
                }
                Listener::Tcp(listener) => listener.accept().map(|(stream, _)| Stream::Tcp(stream)),
            };
            match accepted {
                Ok(stream) => self.take_connection(stream, now),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    self.accept_again = false;
                    return;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => {
                    // The connections that wait stay in the queue of the system, which says no
                    // more of them until a new one comes: they are accepted again at the next
                    // wake, whatever wakes the loop.
                    self.accept_again = true;
                    if let Some(count) = count_one(&self.shared.counters.accepts_failed) {
                        t3dd_journal::journal!(
                            warn,
                            crate::CHANNEL,
                            "{} connections could not be accepted, the last: {}",
                            count,
                            error.to_string().as_str()
                        );
                    }
                    return;
                }
            }
        }
    }

    /// Whether a test has the system refuse this acceptance: one of those it asked.
    #[cfg(all(test, unix))]
    fn refuses_an_accept(&mut self) -> bool {
        let refused = self.accepts_to_refuse > 0;
        self.accepts_to_refuse = self.accepts_to_refuse.saturating_sub(1);
        refused
    }

    /// No test: the system decides alone.
    #[cfg(not(all(test, unix)))]
    fn refuses_an_accept(&mut self) -> bool {
        false
    }

    /// Has the system refuse the next `count` acceptances, for the tests of a refusal.
    #[cfg(all(test, unix))]
    pub(crate) fn refuse_accepts(&mut self, count: u32) {
        self.accepts_to_refuse = count;
    }

    /// The acceptances still to refuse, for the tests of a refusal.
    #[cfg(all(test, unix))]
    pub(crate) fn accepts_to_refuse(&self) -> u32 {
        self.accepts_to_refuse
    }

    /// Takes a connection accepted at `now`: its peer checked first, before any exchange; then a
    /// place — when every place is taken, the one of the oldest connection whose client sent its last
    /// byte and left a call behind it, else the one of the oldest that has not greeted, else a refusal
    /// `busy` —; then its buffers; then what it
    /// already sent, read at once, so that a greeting already there is taken before any other
    /// connection.
    fn take_connection(&mut self, mut stream: Stream, now: Instant) {
        let counters = &self.shared.counters;
        if !stream.peer_is(self.expected_user) {
            if let Some(count) = count_one(&counters.peers_refused) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "{} connections of another user were refused before any exchange",
                    count
                );
            }
            return;
        }
        let open = self.connections.iter().flatten().count();
        // Its answer stays under its key of request, as for any connection gone.
        let left = (open >= self.places())
            .then(|| self.oldest(|connection| connection.input_ended))
            .flatten();
        if let Some(slot) = left {
            self.close(slot);
        } else if open >= self.places() {
            match self.oldest_silent() {
                Some(slot) => {
                    self.close(slot);
                    if let Some(count) = count_one(&self.shared.counters.greetings_displaced) {
                        t3dd_journal::journal!(
                            warn,
                            crate::CHANNEL,
                            "{} connections that had not greeted gave their place to a new one",
                            count
                        );
                    }
                }
                None => {
                    self.shared
                        .counters
                        .busy_refused
                        .fetch_add(1, Ordering::Relaxed);
                    let mut refusal = Vec::new();
                    wire::write_refused(
                        &mut refusal,
                        None,
                        command_codes::BUSY.as_str(),
                        t3dd_base::joined_text!(
                            "every place of ",
                            LinkSettings::MAX_CONNECTIONS_NAME,
                            " is taken; call again later"
                        ),
                    );
                    // A new socket takes a few tens of bytes at once; whatever it does not take
                    // is lost with the connection, which a client reads as a refusal anyway.
                    let _written = stream.write(&refusal);
                    let most = self.hot.greeting_max_bytes;
                    self.drain_after_refusal(stream, now, most);
                    return;
                }
            }
        }
        // At 0, the buffers of the system.
        let asked = self.hot.socket_buffer_bytes;
        if stream.set_buffers(asked, self.ceilings) == BuffersSet::Refused {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the system refused buffers of {} bytes for a connection: it keeps its own",
                asked
            );
        }
        if let Err(error) = stream.write_at_once() {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the system refused to send at once on a connection of the loopback: {}",
                error.to_string().as_str()
            );
        }
        let slot = match self.connections.iter().position(Option::is_none) {
            Some(slot) => slot,
            None => {
                self.connections.push(None);
                self.connections.len() - 1
            }
        };
        let token = Token(FIRST_CONNECTION + slot);
        if let Err(error) = self
            .poll
            .registry()
            .register(&mut stream, token, Interest::READABLE)
        {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "a connection could not join the loop: {}",
                error.to_string().as_str()
            );
            return;
        }
        let counters = &self.shared.counters;
        let rank = counters.accepted.fetch_add(1, Ordering::Relaxed);
        counters.open.fetch_add(1, Ordering::Relaxed);
        let greeting = self.hot.greeting_timeout();
        // At 0, the buffers of the system: the room is the one it holds, read once.
        let room = room_of(
            asked,
            (asked == 0).then(|| stream.send_buffer_bytes()).flatten(),
        );
        self.connections[slot] = Some(Connection::new(stream, token, rank, now + greeting, room));
        self.read_from(slot, now);
    }

    /// The place of the oldest connection that has not greeted, when one has not.
    fn oldest_silent(&self) -> Option<usize> {
        self.oldest(|connection| connection.source.is_none())
    }

    /// The place of the oldest connection that `is` takes, when there is one.
    fn oldest(&self, is: impl Fn(&Connection) -> bool) -> Option<usize> {
        self.connections
            .iter()
            .enumerate()
            .filter_map(|(slot, connection)| {
                connection
                    .as_ref()
                    .filter(|connection| is(connection))
                    .map(|connection| (connection.rank, slot))
            })
            .min()
            .map(|(_, slot)| slot)
    }

    /// Routes `envelope` as the answer of the first call that waits on a connection, for the
    /// tests of an answer no command of theirs gives.
    #[cfg(all(test, unix))]
    pub(crate) fn route_to_the_call_that_waits(&mut self, mut envelope: Envelope) {
        if let Some(awaited) = self
            .connections
            .iter()
            .flatten()
            .find_map(|connection| connection.pending.first())
        {
            envelope.invocation = awaited.invocation;
        }
        self.route(&envelope);
    }

    /// The sockets draining after a refusal, for the tests that close them.
    #[cfg(all(test, unix))]
    pub(crate) fn draining(&self) -> usize {
        self.draining.len()
    }

    /// The largest of `of` over the open connections, none open giving 0: what the tests that
    /// look at the memory and the calls of a connection read.
    #[cfg(all(test, unix))]
    fn most_over_connections(&self, of: impl Fn(&Connection) -> usize) -> usize {
        self.connections.iter().flatten().map(of).max().unwrap_or(0)
    }

    /// The most calls waiting for their envelope on one connection, for the tests that look at
    /// what a client that calls again makes the endpoint hold.
    #[cfg(all(test, unix))]
    pub(crate) fn most_calls_waiting(&self) -> usize {
        self.most_over_connections(|connection| connection.pending.len())
    }

    /// The most a source of a connection did with a reserve of envelopes (kept, taken or
    /// looked for), for the tests that check a source that gives nothing back makes none.
    #[cfg(all(test, unix))]
    pub(crate) fn most_reserve_use(&self) -> u64 {
        let most = self.most_over_connections(|connection| {
            connection.source.as_deref().map_or(0, |source| {
                let counts = source.reserve_counts();
                let used = u64::from(counts.kept) + counts.hits + counts.misses + counts.dropped;
                usize::try_from(used).unwrap_or(usize::MAX)
            })
        });
        u64::try_from(most).unwrap_or(u64::MAX)
    }

    /// The largest room held to write to a connection, for the tests that look at the memory.
    #[cfg(all(test, unix))]
    pub(crate) fn largest_outbox(&self) -> usize {
        self.most_over_connections(|connection| connection.outbox.capacity())
    }

    /// The most bytes waiting to be written to one connection, for the tests that look at what
    /// a client that reads nothing makes the endpoint hold.
    #[cfg(all(test, unix))]
    pub(crate) fn largest_unsent(&self) -> usize {
        self.most_over_connections(|connection| connection.outbox.len() - connection.sent)
    }

    /// The connections of the loopback of TCP that send at once, for the tests that read it.
    #[cfg(all(test, unix))]
    pub(crate) fn loopback_sending_at_once(&self) -> usize {
        self.connections
            .iter()
            .flatten()
            .filter(|connection| match &connection.stream {
                Stream::Tcp(stream) => stream.nodelay().unwrap_or(false),
                Stream::Unix(_) => false,
            })
            .count()
    }

    /// The largest room a connection keeps once empty, for the tests that look at the memory.
    #[cfg(all(test, unix))]
    pub(crate) fn largest_room(&self) -> usize {
        self.most_over_connections(|connection| connection.room)
    }

    /// The largest room held to read from a connection, for the tests that look at the memory.
    #[cfg(all(test, unix))]
    pub(crate) fn largest_inbox(&self) -> usize {
        self.most_over_connections(|connection| connection.inbox.capacity())
    }

    /// The address the loopback of TCP listens on, for the tests that read it.
    #[cfg(all(test, unix))]
    pub(crate) fn loopback_address(&self) -> Option<SocketAddr> {
        match &self.listener {
            Listener::Tcp(listener) => listener.local_addr().ok(),
            Listener::Unix(_) => None,
        }
    }

    /// The changes of the hot settings the loop read, for the tests that change some.
    #[cfg(all(test, unix))]
    pub(crate) fn hot_changes_read(&self) -> u64 {
        self.hot_read
    }

    /// The changes of the hot settings written, read or not, for the tests that change some.
    #[cfg(all(test, unix))]
    pub(crate) fn hot_changes_written(&self) -> u64 {
        self.shared.hot.changes()
    }

    /// Whether the loop holds the values of `settings` that take effect without a restart, for
    /// the tests that change some.
    #[cfg(all(test, unix))]
    pub(crate) fn holds_hot(&self, settings: &LinkSettings) -> bool {
        self.hot == HotSettings::of(settings)
    }

    /// The sources kept for their keys of request, for the tests that look at the memory.
    #[cfg(all(test, unix))]
    pub(crate) fn sources_kept(&self) -> usize {
        self.retired.len()
    }

    /// What the tables of the sources gone keep (`CallSource::request_keys_bytes`), for the
    /// tests that look at the memory.
    #[cfg(all(test, unix))]
    pub(crate) fn kept_bytes_of_the_sources_gone(&self) -> Vec<Option<u64>> {
        self.retired
            .iter()
            .map(|retired| retired.source.request_keys_bytes())
            .collect()
    }

    /// The connections whose client sent its last byte, for the tests that cut a client.
    #[cfg(all(test, unix))]
    pub(crate) fn inputs_ended(&self) -> usize {
        self.connections
            .iter()
            .flatten()
            .filter(|connection| connection.input_ended)
            .count()
    }

    /// The connections that greeted, for the tests that look at the places.
    #[cfg(all(test, unix))]
    pub(crate) fn greeted(&self) -> usize {
        self.connections
            .iter()
            .flatten()
            .filter(|connection| connection.source.is_some())
            .count()
    }

    /// Reads what the connection in `slot` sent, at most one whole message ahead — of the bound
    /// of a greeting until it greeted —, and takes every whole message, at `now`. While its
    /// client takes nothing of what it is sent, what it sends is still read, up to one whole
    /// message ahead, so that a client that writes before it reads never blocks with the host;
    /// nothing of it runs until the socket takes more (`write_then_read`).
    fn read_from(&mut self, slot: usize, now: Instant) {
        let bounds = self.message_bounds();
        let prefix = u64::try_from(wire::LENGTH_PREFIX_BYTES).unwrap_or(0);
        loop {
            let Some(connection) = self.connections.get_mut(slot).and_then(Option::as_mut) else {
                return;
            };
            if connection.closing || connection.gone {
                return;
            }
            let blocked = connection.blocked_since.is_some();
            if connection.input_ended {
                // What its client sent before its last byte, left while its client took
                // nothing.
                if !blocked {
                    self.take_messages(slot, now);
                }
                return;
            }
            let whole = bounds.of(connection).saturating_add(prefix);
            let held = u64::try_from(connection.inbox.len()).unwrap_or(u64::MAX);
            let budget = whole.saturating_sub(held);
            if budget == 0 {
                // A whole message is held, left while its client took nothing; or a message as
                // long as the bound allows is held and not whole, the bound of a greeting lowered
                // under it, which the bound now refuses.
                if blocked {
                    return;
                }
                self.take_messages(slot, now);
                continue;
            }
            let read = (&mut connection.stream)
                .take(budget)
                .read_to_end(&mut connection.inbox);
            match read {
                Ok(0) => connection.input_ended = true,
                Ok(_) if blocked => {}
                Ok(_) => self.take_messages(slot, now),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if !blocked {
                        self.take_messages(slot, now);
                    }
                    return;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => {
                    connection.gone = true;
                    return;
                }
            }
        }
    }

    /// Writes what waits on the connection in `slot`, at `now`; once its client took all of it
    /// after being blocked, reads what it sent meanwhile. Whether it read.
    fn write_then_read(&mut self, slot: usize, now: Instant) -> bool {
        let Some(connection) = self.connections.get_mut(slot).and_then(Option::as_mut) else {
            return false;
        };
        let was_blocked = connection.blocked_since.is_some();
        if !connection.outbox.is_empty() && !connection.gone {
            connection.flush(now, self.poll.registry());
        }
        let unblocked = was_blocked && connection.blocked_since.is_none() && !connection.gone;
        if unblocked {
            self.read_from(slot, now);
        }
        unblocked
    }

    /// The bounds of a message read, before and after a greeting.
    fn message_bounds(&self) -> MessageBounds {
        MessageBounds {
            greeting: self.hot.greeting_max_bytes,
            greeted: self.bound(),
        }
    }

    /// Takes every whole message of the connection in `slot`, each bounded as its connection
    /// stands when it comes: a call after a greeting of the same read has the bound of a call.
    /// What each answers now is written at once, at `now`; once its client takes nothing more,
    /// the messages left wait in its inbox, so that what it is sent holds about one answer past
    /// what its socket took.
    fn take_messages(&mut self, slot: usize, now: Instant) {
        let bounds = self.message_bounds();
        let Some(connection) = self.connections.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        let mut inbox = std::mem::take(&mut connection.inbox);
        let mut most = bounds.of(connection);
        let mut taken = 0;
        while let Some(found) = wire::whole_message(&inbox[taken..], most) {
            match found {
                Ok(span) => {
                    self.take_message(slot, &inbox[taken + span.start..taken + span.end], now);
                    taken += span.end;
                }
                Err(fault) => {
                    self.refuse_malformed(slot, fault, None);
                    taken = inbox.len();
                    break;
                }
            }
            match self.connections.get_mut(slot).and_then(Option::as_mut) {
                Some(connection) if !connection.closing => {
                    if connection.sent < connection.outbox.len() && !connection.gone {
                        connection.flush(now, self.poll.registry());
                    }
                    if connection.blocked_since.is_some() || connection.gone {
                        break;
                    }
                    most = bounds.of(connection);
                }
                _ => {
                    taken = inbox.len();
                    break;
                }
            }
        }
        if let Some(connection) = self.connections.get_mut(slot).and_then(Option::as_mut) {
            inbox.drain(..taken);
            if inbox.is_empty() && inbox.capacity() > connection.room {
                inbox.shrink_to(connection.room);
            }
            connection.inbox = inbox;
        }
    }

    /// Refuses a message that cannot be read; before the greeting, the connection ends.
    fn refuse_malformed(&mut self, slot: usize, fault: WireFault, id: Option<u64>) {
        self.shared
            .counters
            .malformed
            .fetch_add(1, Ordering::Relaxed);
        let Some(connection) = self.connections.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        let greeted = connection.source.is_some();
        let (code, why) = match fault {
            WireFault::TooLarge { .. } if !greeted => (
                command_codes::LIMIT_EXCEEDED,
                t3dd_base::joined_text!(
                    "the first message is longer than ",
                    LinkSettings::GREETING_MAX_BYTES_NAME
                ),
            ),
            WireFault::TooLarge { .. } => (command_codes::LIMIT_EXCEEDED, fault.why()),
            _ => (command_codes::INVALID_ARGUMENTS, fault.why()),
        };
        // Past a message too long the stream cannot be read on; before the greeting nothing is
        // read but a greeting.
        let closing = matches!(fault, WireFault::TooLarge { .. }) || !greeted;
        connection.refuse(id, code, why, closing);
    }

    /// Takes one message of the connection in `slot`, read at `now`.
    fn take_message(&mut self, slot: usize, message: &[u8], now: Instant) {
        match wire::read_to_host(message) {
            Err((fault, id)) => self.refuse_malformed(slot, fault, id),
            Ok(ToHost::Hello(hello)) => self.greet(slot, &hello, now),
            Ok(ToHost::Call(header, args)) => self.call(slot, &header, args, now),
            Ok(ToHost::GiveUp(id)) => self.give_up(slot, id),
        }
    }

    /// A greeting: the wire, then the token; a source of calls for the connection, or the one
    /// it held before a cut, read at `now`.
    fn greet(&mut self, slot: usize, hello: &Hello, now: Instant) {
        let counters = &self.shared.counters;
        let Some(connection) = self.connections.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let refusal = if connection.source.is_some() {
            Some((
                command_codes::INVALID_ARGUMENTS,
                Cow::Borrowed("this connection already greeted the host"),
                false,
            ))
        } else if hello.wire != WIRE {
            Some((
                command_codes::INVALID_ARGUMENTS,
                Cow::Owned(format!("this host speaks the wire {WIRE}")),
                true,
            ))
        } else if !self.token.matches(hello.token.as_bytes()) {
            Some((
                command_codes::PERMISSION_DENIED,
                Cow::Borrowed(
                    "the token of the session is wrong: read it again from the file the announcement names",
                ),
                true,
            ))
        } else {
            None
        };
        // A program that greets wrongly again and again fills no journal: said at the powers of
        // two of the count.
        if refusal.as_ref().is_some_and(|(_, _, closing)| *closing)
            && let Some(count) = count_one(&counters.tokens_refused)
        {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "{} greetings were refused: a wrong token, or another wire",
                count
            );
        }
        // The scopes the client asks to be held to never widen those the host gives.
        let given = self.hot.scopes.grants(hello.terminal);
        let grants = hello.scopes.map_or(given, |asked| given.within(asked));
        let person_wait = hello.scopes.and_then(|_| self.registry.person_wait());
        let resumed = match refusal {
            Some(_) => None,
            None => hello
                .resume
                .and_then(|number| self.take_back(slot, number, hello.terminal, now)),
        };
        let Some(connection) = self.connections.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        if let Some((code, why, closing)) = refusal {
            connection.refuse(None, code, &why, closing);
            return;
        }
        let was_resumed = resumed.is_some();
        let mut source = match resumed {
            Some(Retired { mut source, .. }) => {
                source.set_grants(grants);
                source
            }
            None => {
                // The registry gives the numbers of every source living, once each: one call
                // per new greeting, out of any image.
                let Some(number) = self.registry.take_source_number() else {
                    connection.refuse(
                        None,
                        command_codes::LIMIT_EXCEEDED,
                        "the numbers of source of this host are spent",
                        true,
                    );
                    return;
                };
                let kind = if hello.terminal {
                    AuthorKind::Person
                } else {
                    AuthorKind::Agent
                };
                let mut made = Box::new(CallSource::new(
                    number,
                    CallOrigin::Link,
                    grants,
                    (kind, number),
                    hello.terminal,
                ));
                // Every answer of its calls with a key is given to `remember`.
                made.follow_request_key_settings()
                    .follow_request_keys(self.keys_bounds);
                made
            }
        };
        connection.session = hello
            .session
            .as_deref()
            .map(|key| ClientSession { key: key.into() });
        source.set_session(connection.session.clone());
        source.set_client(&hello.client);
        connection.nearest = Some(source.nearest_wait());
        connection.held_for_person = person_wait.is_some();
        connection.hears_on_screen = hello.hears_on_screen;
        wire::write_welcome(
            &mut connection.outbox,
            source.id().number,
            was_resumed,
            self.registry.generation(),
            person_wait.map(|wait| u32::try_from(wait.as_millis()).unwrap_or(u32::MAX)),
        );
        connection.source = Some(source);
        connection.terminal = hello.terminal;
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            "a client greeted the host: {}",
            hello.client.as_str()
        );
    }

    /// The source `number`, taken back for the connection in `slot` by a client of the same
    /// kind alone — an agent never takes the source of a terminal, nor its author, and the
    /// other way round —: one kept from a connection gone, or the one of an older connection
    /// of the client whose input ended or whose socket failed while a call still waited. That
    /// connection is closed now: its calls are answered to the keys of request of the source,
    /// which the client asks again. Its end may still wait unread: a client that comes back at
    /// once can be accepted in the same burst as another connection, before any wait of the
    /// loop gave that end; so a connection that holds the source and has not ended is read
    /// first, at `now`.
    fn take_back(
        &mut self,
        slot: usize,
        number: u32,
        terminal: bool,
        now: Instant,
    ) -> Option<Retired> {
        let holds = |connection: &Connection| {
            connection.terminal == terminal
                && connection
                    .source
                    .as_ref()
                    .is_some_and(|source| source.id().number == number)
        };
        let ended = |connection: &Connection| connection.input_ended || connection.gone;
        let held = self
            .connections
            .iter()
            .enumerate()
            .position(|(at, connection)| at != slot && connection.as_ref().is_some_and(holds));
        if let Some(at) = held {
            let unread = self
                .connections
                .get(at)
                .and_then(Option::as_ref)
                .is_some_and(|connection| !ended(connection));
            if unread {
                self.read_from(at, now);
            }
            let left = self
                .connections
                .get(at)
                .and_then(Option::as_ref)
                .is_some_and(|connection| holds(connection) && ended(connection));
            if left {
                self.close(at);
            }
        }
        let at = self.retired.iter().position(|retired| {
            retired.source.id().number == number && retired.terminal == terminal
        })?;
        self.retired.remove(at)
    }

    /// The client of the connection in `slot` gives up its call `id`: one that still waits for a person
    /// is answered by the registry, through the outbound queue. Any other goes on: its answer may
    /// name a job, which its client cancels.
    fn give_up(&self, slot: usize, id: u64) {
        let connection = self.connections.get(slot).and_then(Option::as_ref);
        let mut pending = connection.into_iter().flat_map(|held| &held.pending);
        if let Some(held) = pending.find(|awaited| awaited.id == id && awaited.for_person) {
            self.registry.give_up(held.invocation);
        }
    }

    /// A call, read at `now`: through the one gate with the source of the connection; its
    /// envelope now, or later through the outbound queue or a service of the waits.
    fn call(&mut self, slot: usize, header: &CallHeader, args: &str, now: Instant) {
        let most = self.bound();
        let registry = &self.registry;
        let bounded = &mut self.pending_bounded;
        let Some(connection) = self.connections.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        let Some(source) = connection.source.as_mut() else {
            connection.refuse(
                Some(header.id),
                command_codes::INVALID_ARGUMENTS,
                "a connection greets the host before it calls",
                true,
            );
            return;
        };
        if let Some(client) = header.client.as_deref() {
            source.set_client(client);
        }
        // One connection may carry the calls of several clients: an accord given to one is not
        // another's.
        let session = header.session.as_ref().or(connection.session.as_ref());
        source.set_session(session.cloned());
        let mut request = CallRequest::json(&header.name, args).wait(header.wait_ms);
        if let Some(track) = header.track {
            request = request.on(TrackId::from_raw(track));
        }
        if header.dry_run {
            request = request.dry_run();
        }
        if let Some(key) = header.request_key.as_deref() {
            request = request.key(key);
        }
        let (invocation, queued) = match registry.call(source, request) {
            CallTicket::Ready(envelope) if envelope.answer_follows => (envelope.invocation, false),
            // Parked for the person in front of the host: its answer is hers, or the end of its
            // time. A call with a key is asked again by its client.
            CallTicket::Ready(envelope)
                if connection.held_for_person
                    && header.request_key.is_none()
                    && envelope.error_code() == Some(command_codes::NEEDS_CONFIRMATION) =>
            {
                let invocation = envelope.invocation;
                // The same call made again: her answer goes to the first one.
                if connection.waits_for(invocation) {
                    connection.refuse_call_again(registry, header.id, most);
                    return;
                }
                connection.wait_for(
                    Awaited {
                        invocation,
                        id: header.id,
                        until: None,
                        for_person: true,
                        told_on_screen: false,
                    },
                    bounded,
                );
                if registry.request_on_screen() {
                    connection.say_on_screen();
                }
                return;
            }
            CallTicket::Ready(envelope) => {
                connection.answer(registry, header.id, &envelope, most);
                return;
            }
            CallTicket::Queued(invocation) => (invocation, true),
        };
        // One call at most waits for an invocation on its connection, which holds every wait of
        // its source: a call again of a key whose call already waits here is refused at once.
        // The gate alone knows where a key was carried (the header, the arguments of a call by
        // name); a call that joined another is given an invocation its source did not just draw,
        // and only such a call is looked for among those that wait, with a call that started a
        // job, which drew the number of its job after its own and is not found there.
        let joined = !source.is_latest_invocation(invocation);
        // A call again joined under its key to a first call nobody waits for any more: the gate
        // queued it on the first call's invocation and registered no wait for it (a call that
        // started a job holds a wait of its own, one look among the waits of the source, for a
        // call that joined alone). Its own wait bounds it, read now; asked none, it is answered
        // now, as a poll without a wait is (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md, §3.9.3).
        let rejoined = queued && joined && !source.answers_later(invocation);
        if joined && connection.waits_for(invocation) {
            connection.refuse_call_again(registry, header.id, most);
            return;
        }
        // The wait it asked: the longer of that of its call and that of the arguments of a call
        // by name, as the gate reads it, read for a call again joined alone.
        let asked = || {
            header
                .wait_ms
                .max(t3dd_command::call_by_name_wait_ms(&header.name, args))
        };
        let until = match rejoined.then(|| registry.joined_wait(asked())) {
            None => None,
            Some(Some(wait)) => Some(now + wait),
            Some(None) => {
                connection.answer_runs_still(registry, header.id, invocation, most);
                return;
            }
        };
        connection.wait_for(
            Awaited {
                invocation,
                id: header.id,
                until,
                for_person: false,
                told_on_screen: false,
            },
            bounded,
        );
    }

    /// Answers every call again joined under its key whose own wait ran out at `now`:
    /// `command.timeout`, worth retrying by the same key after the delay `busy` advises, its
    /// first call running still; nothing kept, the key left in flight for that first call,
    /// whose answer is kept under it. Nothing is looked at on a connection without such a call.
    fn answer_runs_out(&mut self, now: Instant) {
        if self.pending_bounded == 0 {
            return;
        }
        let most = self.bound();
        let registry = &self.registry;
        let bounded = &mut self.pending_bounded;
        for connection in self.connections.iter_mut().flatten() {
            let mut at = 0;
            while connection.pending_bounded > 0 && at < connection.pending.len() {
                if connection.pending[at].until.is_none_or(|until| until > now) {
                    at += 1;
                    continue;
                }
                let awaited = connection.stop_waiting(at, bounded);
                connection.answer_runs_still(registry, awaited.id, awaited.invocation, most);
            }
        }
    }

    /// Hands every envelope that waits for the endpoint to its connection.
    fn route_outbound(&mut self) {
        while let Some(envelope) = self.registry.take_outbound() {
            self.route(&envelope);
        }
    }

    /// Hands `envelope` to the connection whose source made the call, written once, to the one
    /// call that waits for it there — the call itself, or a call again that joined it under its
    /// key of request —, and kept under that key, which the registry sets on every answer of a
    /// call that holds one, the end of a wait included. A source taken back after
    /// a cut keeps the answer of a call made before the cut, which its client asks again by its
    /// key; the source of a connection gone keeps it the same way, measured first; an answer
    /// nobody can ask again is counted unclaimed.
    fn route(&mut self, envelope: &Envelope) {
        let most = self.bound();
        let owner = envelope.invocation.source;
        let registry = &self.registry;
        let unclaimed = &self.shared.counters.unclaimed;
        let connection = self.connections.iter_mut().flatten().find(|connection| {
            connection
                .source
                .as_ref()
                .is_some_and(|source| source.id() == owner)
        });
        let source = match connection {
            Some(connection) => {
                let invocation = envelope.invocation;
                // A marked answer announces its answer of end, which comes the same way.
                if envelope.answer_follows {
                    if !connection.waits_for(invocation) {
                        unclaimed.fetch_add(1, Ordering::Relaxed);
                    }
                    return;
                }
                let mut pending = connection.pending.iter();
                if let Some(at) = pending.position(|awaited| awaited.invocation == invocation) {
                    let awaited = connection.stop_waiting(at, &mut self.pending_bounded);
                    connection.answer(registry, awaited.id, envelope, most);
                    return;
                }
                connection.source.as_deref_mut()
            }
            None => self
                .retired
                .iter_mut()
                .find(|retired| retired.source.id() == owner)
                .map(|retired| &mut *retired.source),
        };
        match source {
            // A table that keeps no key lets the key go: nothing measured.
            Some(source)
                if envelope.request_key.is_some() && source.request_keys_bytes().is_none() =>
            {
                source.remember(envelope, 0);
            }
            Some(source) if envelope.request_key.is_some() => {
                let bounds = AnswerBounds::of(most, Some(source));
                let (refusal, bytes) = measured(registry, envelope, bounds);
                source.remember(refusal.as_ref().unwrap_or(envelope), bytes);
            }
            _ => {
                unclaimed.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Serves the waits of every source that has one, or every source when a person approved a
    /// call: their answers go to their connections.
    fn serve_waits(&mut self) {
        let approved = self.registry.approved_calls_to_take() > 0;
        let mut answered = Vec::new();
        for connection in self.connections.iter_mut().flatten() {
            let due = approved
                || connection
                    .nearest
                    .as_ref()
                    .is_some_and(|nearest| nearest.time_left(&self.registry).is_some());
            if let (true, Some(source)) = (due, connection.source.as_mut()) {
                answered.extend(self.registry.service_waits(source));
            }
        }
        for envelope in answered {
            self.route(&envelope);
        }
    }

    /// Writes what waits on every connection; closes those gone, those refused once their
    /// refusal is written, those whose client left an answer unread too long, and those that
    /// did not greet in time.
    fn flush_all(&mut self, now: Instant) {
        let unread = self.hot.write_timeout();
        for slot in 0..self.connections.len() {
            self.write_then_read(slot, now);
            let Some(connection) = self.connections[slot].as_mut() else {
                continue;
            };
            let slow = !connection.gone
                && connection
                    .blocked_since
                    .is_some_and(|since| now.saturating_duration_since(since) >= unread);
            if slow {
                self.shared
                    .counters
                    .cut_slow
                    .fetch_add(1, Ordering::Relaxed);
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "a connection was cut: its client left an answer unread for {} ms",
                    self.hot.write_timeout_ms
                );
            }
            // A cut read as a last byte: she would accept what nobody waits for any more.
            let done = (connection.closing
                || (connection.input_ended
                    && connection.pending.iter().all(|awaited| awaited.for_person)))
                && connection.outbox.is_empty();
            let late = !connection.gone
                && !done
                && connection.source.is_none()
                && now >= connection.greeting_due;
            if late && let Some(count) = count_one(&self.shared.counters.greetings_late) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "{} connections were closed: they did not greet within {} ms",
                    count,
                    self.hot.greeting_timeout_ms
                );
            }
            // A refusal that ended it, written whole: its socket drains so that it is read.
            let refused = done && connection.closing && !connection.gone && !slow;
            if refused {
                self.close_after_refusal(slot, now);
            } else if connection.gone || done || slow || late {
                self.close(slot);
            }
        }
    }

    /// Closes the connection in `slot`: its source gives back its subscriptions and its waits,
    /// and is kept for its keys of request, among the last `link.max_connections` gone.
    fn close(&mut self, slot: usize) {
        if let Some(mut stream) = self.take_out(slot) {
            // A socket that cannot leave the loop leaves it when it closes, now.
            let _left = self.poll.registry().deregister(&mut stream);
        }
    }

    /// Closes the connection in `slot`, its refusal written, as [`Endpoint::close`] does: its
    /// socket drains, at `now`, up to the bound of its messages at the refusal, so that its
    /// client reads the refusal on any socket.
    fn close_after_refusal(&mut self, slot: usize, now: Instant) {
        let bounds = self.message_bounds();
        let Some(most) = self
            .connections
            .get(slot)
            .and_then(Option::as_ref)
            .map(|connection| bounds.of(connection))
        else {
            return;
        };
        if let Some(stream) = self.take_out(slot) {
            self.drain_after_refusal(stream, now, most);
        }
    }

    /// Takes the connection in `slot` out of its place: its source given back and kept, its
    /// socket given to the caller.
    fn take_out(&mut self, slot: usize) -> Option<Stream> {
        let mut connection = self.connections.get_mut(slot).and_then(Option::take)?;
        self.shared.counters.open.fetch_sub(1, Ordering::Relaxed);
        // Its calls that wait go with it.
        self.pending_bounded -= connection.pending_bounded;
        if let Some(mut source) = connection.source.take() {
            self.registry.cut_source(&mut source);
            self.retired.push_back(Retired {
                source,
                gone_at: self.turned_at,
                terminal: connection.terminal,
            });
            self.forget_past_the_places();
        }
        Some(connection.stream)
    }

    /// Drains `stream`, whose refusal is written, from `now`: its side of writing closed, which
    /// sends the end of the stream after the refusal; then what its client sends is read without
    /// waiting and thrown away, and it is closed at the end of the stream, past `most` bytes
    /// thrown away — the bound of its messages at the refusal, `link.greeting_max_bytes` before
    /// its greeting, `link.max_message_bytes` after —, or at its deadline,
    /// `link.greeting_timeout_ms` after the refusal. A socket closed with bytes unread is cut on
    /// some systems (TCP), and its client would read the cut before the refusal; a client that
    /// sends past the bound it knew may read the cut. At most `link.max_connections` drain: past
    /// them, the oldest is closed now. The thread of the link never waits for one.
    fn drain_after_refusal(&mut self, mut stream: Stream, now: Instant, most: u64) {
        let registry = self.poll.registry();
        let _left = registry.deregister(&mut stream);
        // A socket that refuses to end its writing is closed now: its client reads what came.
        if stream.end_writing().is_err() || self.places() == 0 {
            return;
        }
        while self.draining.len() >= self.places() {
            if let Some(oldest) = self.draining.pop_front() {
                oldest.close(registry);
            }
        }
        self.drains_started = self.drains_started.wrapping_add(1) % DRAINS_APART;
        let token = Token(FIRST_DRAINING + self.drains_started);
        if registry
            .register(&mut stream, token, Interest::READABLE)
            .is_err()
        {
            return;
        }
        let due = now + self.hot.greeting_timeout();
        // Kept by deadline, the nearest first: a deadline set shorter since comes earlier.
        let at = self
            .draining
            .iter()
            .rposition(|draining| draining.due <= due)
            .map_or(0, |before| before + 1);
        self.draining.insert(
            at,
            Draining {
                stream,
                token,
                due,
                drained: 0,
                most,
            },
        );
        // What its client sent already is read now: the loop says only what comes after.
        self.drain(token);
    }

    /// Reads and throws away what the draining socket of `token` holds, without waiting; closes
    /// it at the end of its stream, past the bound of its messages thrown away, or on a failure.
    fn drain(&mut self, token: Token) {
        let Some(at) = self
            .draining
            .iter()
            .position(|draining| draining.token == token)
        else {
            return;
        };
        let mut thrown = [0_u8; DRAIN_ROOM];
        let draining = &mut self.draining[at];
        let over = loop {
            match draining.stream.read(&mut thrown) {
                Ok(0) => break true,
                Ok(read) => {
                    draining.drained = draining
                        .drained
                        .saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
                    if draining.drained >= draining.most {
                        break true;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break false,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break true,
            }
        };
        if over && let Some(ended) = self.draining.remove(at) {
            ended.close(self.poll.registry());
        }
    }

    /// Closes the draining sockets whose deadline `now` reached: the nearest are first.
    fn close_drained_past(&mut self, now: Instant) {
        while self
            .draining
            .front()
            .is_some_and(|draining| draining.due <= now)
        {
            if let Some(past) = self.draining.pop_front() {
                past.close(self.poll.registry());
            }
        }
    }

    /// Forgets the oldest sources kept past `link.max_connections`: one forgotten leaves the tracks it
    /// played on, since no client takes it back any more.
    fn forget_past_the_places(&mut self) {
        let past = self.retired.len().saturating_sub(self.places());
        for mut retired in self.retired.drain(..past) {
            self.registry.leave_tracks(&mut retired.source);
        }
    }

    /// The sources gone whose client did not come back within `link.greeting_timeout_ms` leave the
    /// tracks they played on; one taken back before keeps the places of the buttons it holds. They
    /// stay kept for their keys of request.
    fn leave_past_the_time(&mut self, now: Instant) {
        let back = self.hot.greeting_timeout();
        for retired in &mut self.retired {
            if retired.source.plays() && retired.gone_at + back <= now {
                self.registry.leave_tracks(&mut retired.source);
            }
        }
    }

    /// Closes every connection and forgets every source: the end of the loop. The answers given
    /// already, and those the calls left in a track got as it closed, are written first, as far as
    /// each socket takes them now: a client whose call was applied reads its answer, not that the
    /// link was cut. Nothing is read any more: no call starts here.
    pub(crate) fn close_all(&mut self) {
        self.route_outbound();
        let now = Instant::now();
        for connection in self.connections.iter_mut().flatten() {
            if !connection.gone && !connection.outbox.is_empty() {
                connection.flush(now, self.poll.registry());
            }
        }
        for slot in 0..self.connections.len() {
            self.close(slot);
        }
        for draining in self.draining.drain(..) {
            draining.close(self.poll.registry());
        }
        for mut retired in self.retired.drain(..) {
            self.registry.leave_tracks(&mut retired.source);
        }
    }
}

/// A socket closed after a refusal, draining until its client reads it.
struct Draining {
    stream: Stream,
    /// Its token in the loop, among those of the draining sockets.
    token: Token,
    /// When it is closed, read to its end or not.
    due: Instant,
    /// The bytes read and thrown away.
    drained: u64,
    /// The bytes it is read to at most: the bound of its messages at the refusal.
    most: u64,
}

impl Draining {
    /// Closes it: out of the loop, then its socket closed as it goes. A socket that cannot leave
    /// the loop leaves it when it closes, now.
    fn close(mut self, registry: &mio::Registry) {
        let _left = registry.deregister(&mut self.stream);
    }
}

/// The source of a connection gone, kept for its keys of request until a client of the same
/// kind takes it back.
struct Retired {
    source: Box<CallSource>,
    /// When its connection closed.
    gone_at: Instant,
    /// Whether it was a terminal's.
    terminal: bool,
}

/// The bytes a key counts for an answer written whole, of `length` past its prefix, `head` its
/// prefix and its header: its envelope, with the widest head of an answer, as a measure after a
/// cut counts it (`measured`), so that one answer counts alike on every path.
pub(crate) fn kept_measure(length: usize, head: usize) -> u64 {
    let prefix = u64::try_from(wire::LENGTH_PREFIX_BYTES).unwrap_or(u64::MAX);
    let at = |bytes: usize| u64::try_from(bytes).unwrap_or(u64::MAX);
    at(length)
        .saturating_add(prefix)
        .saturating_sub(at(head))
        .saturating_add(wire::widest_answer_head())
}

/// What a key of request keeps of `envelope`, which no call waits for on a connection, and the
/// bytes it counts: the envelope itself (`None`) when the message that would answer it, its head
/// the widest, holds in both bounds; otherwise the short refusal kept in its place, at its own
/// measure. Measured without being written, and no further than the lower bound.
pub(crate) fn measured(
    registry: &Registry,
    envelope: &Envelope,
    bounds: AnswerBounds,
) -> (Option<Envelope>, u64) {
    envelope.kept_measure(registry, bounds.lower(), wire::widest_answer_head())
}

/// The room a connection keeps once empty: `asked` (`link.socket_buffer_bytes`), or, at 0, the
/// buffer the system holds for its socket when read; at least the least the setting asks.
fn room_of(asked: u64, system: Option<u64>) -> usize {
    let bytes = if asked == 0 {
        system.unwrap_or(crate::SOCKET_BUFFER_LEAST)
    } else {
        asked
    };
    usize::try_from(bytes.max(crate::SOCKET_BUFFER_LEAST)).unwrap_or(usize::MAX)
}

/// The bounds of a message read: `link.greeting_max_bytes` until a connection greeted,
/// `link.max_message_bytes` after.
#[derive(Clone, Copy)]
struct MessageBounds {
    greeting: u64,
    greeted: u64,
}

impl MessageBounds {
    /// The bound of the next message of `connection`.
    fn of(self, connection: &Connection) -> u64 {
        if connection.source.is_some() {
            self.greeted
        } else {
            self.greeting
        }
    }
}

/// Counts one more in `counter`: the count when it reaches a power of two (1, 2, 4…), to be
/// said in the journal, so that a client that loops does not fill it.
fn count_one(counter: &AtomicU64) -> Option<u64> {
    let count = counter.fetch_add(1, Ordering::Relaxed).saturating_add(1);
    count.is_power_of_two().then_some(count)
}

/// Whether `path` fits the address of a socket of the Unix domain, as the system bounds it.
#[cfg(unix)]
fn socket_fits(path: &Path) -> bool {
    nix::sys::socket::UnixAddr::new(path).is_ok()
}

/// No socket of the Unix domain joins the loop outside the systems of Unix.
#[cfg(not(unix))]
fn socket_fits(_path: &Path) -> bool {
    true
}

/// The listening socket `transport` asks: the socket of the Unix domain in the private folder,
/// or the loopback of TCP, in fallback when allowed.
fn listen(
    transport: LocalTransport,
    files: &HostFiles,
    made: &mut MadeFiles,
) -> Result<(Listener, AnnouncedTransport), LinkError> {
    if transport != LocalTransport::Tcp {
        match listen_unix(files, made) {
            Ok(found) => return Ok(found),
            Err(why) if transport == LocalTransport::Unix => {
                return Err(LinkError::LocalTransportUnavailable { why });
            }
            Err(why) => loopback_taken(&why),
        }
    }
    // The literal address of the loopback, never one of every interface nor a name to
    // resolve; a port the system chooses, written in the announcement.
    let loopback = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let listener =
        TcpListener::bind(loopback).map_err(LinkError::io("listening on the loopback"))?;
    let port = listener
        .local_addr()
        .map_err(LinkError::io("reading the port of the loopback"))?
        .port();
    Ok((Listener::Tcp(listener), AnnouncedTransport::Tcp(port)))
}

/// Says that the loopback of TCP is taken in fallback: a failure where the system offers a
/// socket of the Unix domain.
#[cfg(unix)]
fn loopback_taken(why: &str) {
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the socket of the Unix domain is not available, the loopback of TCP is taken: {}",
        why
    );
}

/// Says that the loopback of TCP is taken: the path this system serves, not a failure.
#[cfg(not(unix))]
fn loopback_taken(why: &str) {
    t3dd_journal::journal!(
        info,
        crate::CHANNEL,
        "this system serves the loopback of TCP, with the token: {}",
        why
    );
}

/// The socket of the Unix domain in the private folder, in 0600; a socket left by a process
/// gone with the same number is replaced.
#[cfg(unix)]
fn listen_unix(
    files: &HostFiles,
    made: &mut MadeFiles,
) -> Result<(Listener, AnnouncedTransport), String> {
    use std::os::unix::fs::PermissionsExt as _;

    made.takes(&files.socket);
    private::remove_if_there(&files.socket).map_err(|error| error.to_string())?;
    let listener =
        mio::net::UnixListener::bind(&files.socket).map_err(|error| error.to_string())?;
    std::fs::set_permissions(
        &files.socket,
        std::fs::Permissions::from_mode(private::PRIVATE_FILE_MODE),
    )
    .map_err(|error| error.to_string())?;
    Ok((
        Listener::Unix(listener),
        AnnouncedTransport::Unix(files.socket.clone()),
    ))
}

/// The socket of the Unix domain outside the systems of Unix: it cannot join the loop of
/// `mio`, whose sockets of the Unix domain exist on the systems of Unix alone.
#[cfg(not(unix))]
fn listen_unix(
    _files: &HostFiles,
    _made: &mut MadeFiles,
) -> Result<(Listener, AnnouncedTransport), String> {
    Err(String::from(
        "a socket of the Unix domain cannot join the loop of the entry point on this system",
    ))
}
