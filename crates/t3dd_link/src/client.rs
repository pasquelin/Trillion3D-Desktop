//! The client of the link (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4): blocking, for the tool `t3dd` and
//! the tests. It reaches a host by its announcement, greets it with the token, and sends calls
//! numbered by itself; each answer carries the number of its call.
//!
//! A link that breaks before an answer gives [`LinkError::Interrupted`]: the call may have been
//! applied. Calling it again with the same key of request is safe only on a new connection that
//! took the source back (`ClientIdentity::resume`, then [`LinkClient::resumed`]): its keys came
//! back with it. A source the host did not take back gives [`LinkError::ResumeRefused`], with
//! the connection, so that the caller cannot miss it: the keys are lost, and the state is read
//! before a call that writes is called again. A read that runs out of time before an answer
//! begins gives [`LinkError::TimedOut`] and keeps the connection: the answer is received later,
//! never asked again.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use crate::announce::{AnnouncedTransport, HostAnnouncement};
use crate::error::LinkError;
use crate::token::SessionToken;
use crate::wire::{self, Hello, LENGTH_PREFIX_BYTES, ToClient, WIRE};

/// What a client says of itself when it greets a host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientIdentity {
    /// Its name: written in the journal of the host, never taken as an identity.
    pub client: String,
    /// Whether its input and output are a terminal: a person at the keyboard, presumed.
    pub terminal: bool,
    /// The number of a source it held before a cut, to take its keys of request back.
    pub resume: Option<u32>,
    /// What tells it from another client, the same on each of its connections: the accord a person
    /// gives it for the session follows it.
    pub session: Option<t3dd_command::ClientSession>,
    /// The scopes it asks the host to hold it to: never wider than those the host gives. A host
    /// that shows a person its confirmations then holds a call that waits for her until she
    /// answers ([`LinkClient::person_wait`]).
    pub scopes: Option<t3dd_command::Grants>,
    /// How long the attach waits for the host — to connect over the loopback of TCP, to send
    /// the greeting, to read the welcome —; `None`: for ever. Past it, a host that does not
    /// answer (stopped in a debugger, for one) gives [`LinkError::NotWelcomed`]; a connection
    /// over the loopback of TCP that is not made in time gives [`LinkError::Io`]. The reads
    /// after the attach wait as [`LinkClient::set_read_timeout`] says.
    pub wait: Option<Duration>,
}

/// A call, as a client sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientCall<'a> {
    /// The name of the command.
    pub name: &'a str,
    /// Its arguments, as JSON.
    pub args: &'a str,
    /// The track; the main track when absent.
    pub track: Option<u16>,
    /// Whether it is a dry run.
    pub dry_run: bool,
    /// How long the caller waits for a job, in milliseconds.
    pub wait_ms: u32,
    /// The key of request.
    pub request_key: Option<&'a str>,
    /// The name of the program the call comes from, for the person asked to confirm it; never an
    /// identity. That of the greeting when absent.
    pub client: Option<&'a str>,
    /// What tells the client the call comes from, when one connection carries the calls of several
    /// (the server of HTTP of the tool). That of the greeting when absent.
    pub session: Option<&'a t3dd_command::ClientSession>,
}

impl<'a> ClientCall<'a> {
    /// A call of `name` with the arguments `args`, nothing else asked.
    pub fn new(name: &'a str, args: &'a str) -> Self {
        Self {
            name,
            args,
            track: None,
            dry_run: false,
            wait_ms: 0,
            request_key: None,
            client: None,
            session: None,
        }
    }
}

/// An answer the host gave.
#[derive(Debug)]
pub struct ClientAnswer {
    /// The number of the call it answers; `None` for a refusal of no call.
    pub id: Option<u64>,
    /// The envelope `t3dd.result.v1`, as JSON; or the refusal of the host.
    pub outcome: Result<ClientEnvelope, LinkError>,
}

/// A message of the host past its welcome.
enum Said {
    /// An answer.
    Answer(ClientAnswer),
    /// A person has a request in front of her while this call waits for her.
    OnScreen(u64),
}

/// The envelope `t3dd.result.v1` of an answer, as JSON: read in the room of its message and
/// never copied out of it. It reads as its bytes.
pub struct ClientEnvelope {
    /// The message, its header first.
    message: Vec<u8>,
    /// Where the envelope starts in it.
    start: usize,
}

impl ClientEnvelope {
    /// The bytes of the envelope.
    pub fn bytes(&self) -> &[u8] {
        self.message.get(self.start..).unwrap_or_default()
    }
}

impl std::ops::Deref for ClientEnvelope {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.bytes()
    }
}

impl PartialEq for ClientEnvelope {
    fn eq(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
    }
}

impl Eq for ClientEnvelope {}

impl std::fmt::Debug for ClientEnvelope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ClientEnvelope")
            .field(&String::from_utf8_lossy(self.bytes()))
            .finish()
    }
}

/// The socket of a client.
enum ClientStream {
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    Tcp(TcpStream),
}

impl ClientStream {
    fn reader(&mut self) -> &mut dyn io::Read {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream,
            Self::Tcp(stream) => stream,
        }
    }

    /// Another handle on the same socket, for a cutter.
    fn try_clone(&self) -> io::Result<Self> {
        Ok(match self {
            #[cfg(unix)]
            Self::Unix(stream) => Self::Unix(stream.try_clone()?),
            Self::Tcp(stream) => Self::Tcp(stream.try_clone()?),
        })
    }

    /// Closes the connection both ways; a socket already closed stays so.
    fn shut(&self) {
        let _closed = match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.shutdown(std::net::Shutdown::Both),
            Self::Tcp(stream) => stream.shutdown(std::net::Shutdown::Both),
        };
    }

    fn writer(&mut self) -> &mut dyn io::Write {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream,
            Self::Tcp(stream) => stream,
        }
    }

    /// Bounds how long a read waits; `None`: for ever.
    fn bound_reads(&self, timeout: Option<Duration>) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_read_timeout(timeout),
            Self::Tcp(stream) => stream.set_read_timeout(timeout),
        }
    }

    /// Bounds how long a write waits; `None`: for ever.
    fn bound_writes(&self, timeout: Option<Duration>) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_write_timeout(timeout),
            Self::Tcp(stream) => stream.set_write_timeout(timeout),
        }
    }

    /// Has every read and write give what the socket holds, never waiting.
    fn never_wait(&self) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_nonblocking(true),
            Self::Tcp(stream) => stream.set_nonblocking(true),
        }
    }
}

/// A connection to a host.
pub struct LinkClient {
    stream: ClientStream,
    /// The longest message either side writes: the host's `link.max_message_bytes`.
    most: u64,
    next_id: u64,
    source: u32,
    resumed: bool,
    generation: u64,
    /// As its welcome said it ([`LinkClient::person_wait`]).
    person_wait: Option<Duration>,
}

impl std::fmt::Debug for LinkClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkClient")
            .field("source", &self.source)
            .field("resumed", &self.resumed)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

impl LinkClient {
    /// Reaches the host of `announcement` and greets it with `token`, nameless, not a terminal.
    pub fn attach(
        announcement: &HostAnnouncement,
        token: &SessionToken,
    ) -> Result<Self, LinkError> {
        Self::attach_as(announcement, token, &ClientIdentity::default())
    }

    /// Reaches the host of `announcement` and greets it with `token`, as `identity`. A source
    /// asked back and not taken back gives [`LinkError::ResumeRefused`], which carries the
    /// connection, open on a new source. A wait of zero bounds nothing: refused before any
    /// connection, on every transport alike, as an error of reaching the host.
    pub fn attach_as(
        announcement: &HostAnnouncement,
        token: &SessionToken,
        identity: &ClientIdentity,
    ) -> Result<Self, LinkError> {
        if !announcement.speaks_our_wire() {
            return Err(LinkError::Malformed {
                why: "the host speaks another wire than t3dd.link.v1",
            });
        }
        if identity.wait.is_some_and(|wait| wait.is_zero()) {
            return Err(LinkError::io(REACHING_THE_HOST)(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a wait of zero bounds no attach",
            )));
        }
        // The greeting is written before the connection, so that it follows the connection at
        // once, in one write: a host takes a greeting already there when it accepts. Its bound
        // is the host's, which refuses a greeting too long.
        let mut hello = Vec::new();
        let greeting = Hello {
            wire: WIRE.to_owned(),
            token: token.to_text(),
            client: identity.client.clone(),
            terminal: identity.terminal,
            resume: identity.resume,
            session: identity
                .session
                .as_ref()
                .map(|session| session.key.to_string()),
            scopes: identity.scopes,
            hears_on_screen: true,
        };
        if !wire::write_hello(&mut hello, &greeting, u64::MAX) {
            return Err(LinkError::Malformed {
                why: "the greeting is longer than a message of the wire can say",
            });
        }
        let stream = connect(&announcement.transport, identity.wait)?;
        Self::greet(stream, announcement.max_message_bytes, &hello, identity)
    }

    /// [`LinkClient::greet`] on a socket of the Unix domain a test made, its greeting `hello`.
    #[cfg(all(test, unix))]
    pub(crate) fn greet_on(
        stream: std::os::unix::net::UnixStream,
        hello: &[u8],
        identity: &ClientIdentity,
    ) -> Result<Self, LinkError> {
        Self::greet(ClientStream::Unix(stream), u64::MAX, hello, identity)
    }

    /// Greets the host on `stream` with `hello`, as `identity`, its messages bounded by `most`,
    /// and reads its welcome.
    fn greet(
        stream: ClientStream,
        most: u64,
        hello: &[u8],
        identity: &ClientIdentity,
    ) -> Result<Self, LinkError> {
        let mut client = Self {
            stream,
            most,
            next_id: 0,
            source: 0,
            resumed: false,
            generation: 0,
            person_wait: None,
        };
        // A socket its host closed already: what the host said before closing is all in the
        // socket, read without waiting. Any other refusal of the bound is an error.
        let mut host_gone = false;
        if let Some(wait) = identity.wait
            && let Err(error) = client.bound_attach(Some(wait))
        {
            if !closed_by_its_host(Some(wait), &error) {
                return Err(LinkError::io("bounding the attach")(error));
            }
            client
                .stream
                .never_wait()
                .map_err(|_| LinkError::NotWelcomed)?;
            host_gone = true;
        }
        // A host that refused the connection (every place taken) may have closed it before the
        // greeting came: what it said before closing is read all the same, the connection left
        // open to be read when the greeting cannot be written. Whatever breaks before the
        // welcome, no call was made.
        if !host_gone {
            let _sent = client.stream.writer().write_all(hello);
        }
        let welcome = client.read_message().map_err(|_| LinkError::NotWelcomed)?;
        match wire::read_to_client(&welcome) {
            Ok(ToClient::Welcome {
                source,
                resumed,
                generation,
                confirm_ms,
            }) => {
                if identity.wait.is_some() {
                    let freed = client.bound_attach(None);
                    client.bounded(None, freed, "bounding the attach")?;
                }
                client.source = source;
                client.resumed = resumed;
                client.generation = generation;
                client.person_wait = confirm_ms.map(|wait| Duration::from_millis(u64::from(wait)));
                match identity.resume {
                    Some(asked) if !resumed => Err(LinkError::ResumeRefused {
                        asked,
                        client: Box::new(client),
                    }),
                    _ => Ok(client),
                }
            }
            Ok(ToClient::Refused { code, message, .. }) => {
                Err(LinkError::Refused { code, message })
            }
            Ok(ToClient::Answer { .. } | ToClient::OnScreen { .. }) => Err(LinkError::Malformed {
                why: "the host answered before it welcomed",
            }),
            Err(fault) => Err(LinkError::Malformed { why: fault.why() }),
        }
    }

    /// Bounds the writes and the reads of the attach by `wait`; `None`: for ever.
    fn bound_attach(&self, wait: Option<Duration>) -> io::Result<()> {
        self.stream
            .bound_writes(wait)
            .and_then(|()| self.stream.bound_reads(wait))
    }

    /// The number of the source of the connection: given back in `ClientIdentity::resume` after
    /// a cut, it takes back the keys of request.
    pub fn source(&self) -> u32 {
        self.source
    }

    /// Whether the host took back a source held before a cut: calling again with a key of
    /// request of a call made before the cut is safe then, and only then.
    pub fn resumed(&self) -> bool {
        self.resumed
    }

    /// The generation of the catalogue of the host when it welcomed the client.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// How long a call may wait for the person in front of the host, when the host holds the
    /// client to the scopes it asked and shows a person its confirmations; `None`: such a call is
    /// answered `command.needs_confirmation` at once. [`LinkClient::answer_within`] waits that long
    /// only once the host said that a request is in front of her.
    pub fn person_wait(&self) -> Option<Duration> {
        self.person_wait
    }

    /// Whether the connection sends at once on the loopback of TCP, for the tests that read it.
    #[cfg(all(test, unix))]
    pub(crate) fn sends_at_once(&self) -> bool {
        match &self.stream {
            ClientStream::Tcp(stream) => stream.nodelay().unwrap_or(false),
            ClientStream::Unix(_) => false,
        }
    }

    /// Bounds how long a read waits for the host; `None`: for ever. A read that runs out before
    /// an answer begins gives [`LinkError::TimedOut`] and keeps the connection; one that runs
    /// out within an answer breaks it ([`LinkError::Interrupted`]).
    ///
    /// A connection its host closed already takes the bound all the same: the reads then give what
    /// the host said before, never waiting, then [`LinkError::Interrupted`].
    ///
    /// # Errors
    ///
    /// A wait of zero, or a bound the system refuses on an open connection.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), LinkError> {
        self.bounded(timeout, self.stream.bound_reads(timeout), "bounding a read")
    }

    /// What `bound`, asked of the socket for `wait` while doing `what`, comes to. macOS refuses it on
    /// a socket its host closed: what the host said before is all in the socket, read without waiting.
    fn bounded(
        &self,
        wait: Option<Duration>,
        bound: io::Result<()>,
        what: &'static str,
    ) -> Result<(), LinkError> {
        match bound {
            Err(error) if closed_by_its_host(wait, &error) => {
                self.stream.never_wait().map_err(|_| LinkError::Interrupted)
            }
            bound => bound.map_err(broken(what)),
        }
    }

    /// What cuts this connection from another thread: a call that waits on it ends
    /// `Interrupted`.
    ///
    /// # Errors
    ///
    /// The system gives no second handle on the socket.
    pub fn cutter(&self) -> Result<LinkCutter, LinkError> {
        self.stream
            .try_clone()
            .map(LinkCutter)
            .map_err(LinkError::io(
                "taking a second handle on the socket of the host",
            ))
    }

    /// Sends `call`; its number comes back, which its answer carries.
    pub fn send(&mut self, call: &ClientCall<'_>) -> Result<u64, LinkError> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let mut bytes = Vec::new();
        if let Err(length) = wire::write_call(&mut bytes, id, call, self.most) {
            return Err(LinkError::TooLarge {
                bytes: u64::try_from(length).unwrap_or(u64::MAX),
                most: self.most,
            });
        }
        self.send_bytes(&bytes)?;
        Ok(id)
    }

    /// The next answer of the host, whichever call it answers.
    pub fn receive(&mut self) -> Result<ClientAnswer, LinkError> {
        loop {
            if let Said::Answer(answer) = self.hear()? {
                return Ok(answer);
            }
        }
    }

    /// The next message of the host.
    fn hear(&mut self) -> Result<Said, LinkError> {
        let message = self.read_message()?;
        let answer = match wire::read_to_client(&message) {
            Ok(ToClient::Answer { id, envelope }) => {
                // The envelope ends the message.
                let start = message.len() - envelope.len();
                ClientAnswer {
                    id: Some(id),
                    outcome: Ok(ClientEnvelope { message, start }),
                }
            }
            Ok(ToClient::Refused { id, code, message }) => ClientAnswer {
                id,
                outcome: Err(LinkError::Refused { code, message }),
            },
            Ok(ToClient::OnScreen { id }) => return Ok(Said::OnScreen(id)),
            Ok(ToClient::Welcome { .. }) => {
                return Err(LinkError::Malformed {
                    why: "the host welcomed twice",
                });
            }
            Err(fault) => return Err(LinkError::Malformed { why: fault.why() }),
        };
        Ok(Said::Answer(answer))
    }

    /// Sends `call` and waits for its answer, alone on the connection: the envelope, as JSON.
    pub fn call(&mut self, call: &ClientCall<'_>) -> Result<ClientEnvelope, LinkError> {
        let id = self.send(call)?;
        self.answer_of(id, None)
    }

    /// The answer to the call `id`, sent already, alone on the connection, `within` at most: a host
    /// that does not answer gives [`LinkError::TimedOut`] then. Once the host says that a person has
    /// a request in front of her, the time she has to answer it is added
    /// ([`LinkClient::person_wait`]).
    pub fn answer_within(
        &mut self,
        id: u64,
        within: Duration,
    ) -> Result<ClientEnvelope, LinkError> {
        self.set_read_timeout(Some(within))?;
        self.answer_of(id, Some(within))
    }

    /// The answer to the call `id`; `within` bounds the reads, lengthened while a person decides.
    fn answer_of(
        &mut self,
        id: u64,
        within: Option<Duration>,
    ) -> Result<ClientEnvelope, LinkError> {
        loop {
            match self.hear()? {
                // A refusal of no call ends the connection.
                Said::Answer(answer) if answer.id.is_none_or(|answered| answered == id) => {
                    return answer.outcome;
                }
                Said::OnScreen(told) if told == id => {
                    if let (Some(within), Some(person)) = (within, self.person_wait) {
                        self.set_read_timeout(Some(within.saturating_add(person)))?;
                    }
                }
                Said::Answer(_) | Said::OnScreen(_) => {}
            }
        }
    }

    /// Writes `bytes`; a link that broke is said `Interrupted`. A write that failed may have
    /// left a part of a message: the connection is closed, since what would follow could not be
    /// told apart.
    fn send_bytes(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        let written = self
            .stream
            .writer()
            .write_all(bytes)
            .map_err(broken("writing to the host"));
        if written.is_err() {
            self.stream.shut();
        }
        written
    }

    /// Reads one message, its prefix removed, bounded by `most`: a longer one is never read,
    /// and the connection is closed, since what follows cannot be told apart. A read that runs
    /// out of time before the first byte of the message keeps the connection; once a byte of it
    /// came, any failure closes it, the message cut. Each message has a room of its own, of its
    /// length: nothing of a long answer stays held.
    fn read_message(&mut self) -> Result<Vec<u8>, LinkError> {
        let mut prefix = [0_u8; LENGTH_PREFIX_BYTES];
        let mut got = 0;
        while got < prefix.len() {
            match self.stream.reader().read(&mut prefix[got..]) {
                Ok(0) => return Err(self.cut()),
                Ok(read) => got += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) if got > 0 => return Err(self.cut()),
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Err(LinkError::TimedOut);
                }
                Err(error) => return Err(broken("reading from the host")(error)),
            }
        }
        let bytes = u64::from(u32::from_be_bytes(prefix));
        let Some(length) = usize::try_from(bytes).ok().filter(|_| bytes <= self.most) else {
            self.stream.shut();
            return Err(LinkError::AnswerTooLarge {
                bytes,
                most: self.most,
            });
        };
        let mut message = vec![0_u8; length];
        match self.stream.reader().read_exact(&mut message) {
            Ok(()) => Ok(message),
            Err(_) => Err(self.cut()),
        }
    }

    /// The link broke within a message, or the host closed it: closed here too, `Interrupted`.
    fn cut(&self) -> LinkError {
        self.stream.shut();
        LinkError::Interrupted
    }
}

/// Fixed (format): what an error of input or output of the connection to the host says was
/// being done.
const REACHING_THE_HOST: &str = "reaching the host";

/// A connection to the socket or the port of `transport`; a connection over the loopback of TCP
/// waits `wait` at most (`None`: as the system waits) and sends each write at once.
fn connect(
    transport: &AnnouncedTransport,
    wait: Option<Duration>,
) -> Result<ClientStream, LinkError> {
    match transport {
        #[cfg(unix)]
        AnnouncedTransport::Unix(path) => Ok(ClientStream::Unix(
            std::os::unix::net::UnixStream::connect(path)
                .map_err(LinkError::io(REACHING_THE_HOST))?,
        )),
        #[cfg(not(unix))]
        AnnouncedTransport::Unix(_) => Err(LinkError::LocalTransportUnavailable {
            why: String::from("a socket of the Unix domain is not reached on this system"),
        }),
        AnnouncedTransport::Tcp(port) => {
            let host = SocketAddr::from((Ipv4Addr::LOCALHOST, *port));
            let stream = match wait {
                Some(wait) => TcpStream::connect_timeout(&host, wait),
                None => TcpStream::connect(host),
            }
            .map_err(LinkError::io(REACHING_THE_HOST))?;
            // A call is small and its answer awaited: sent at once, never held back to join
            // what follows.
            stream
                .set_nodelay(true)
                .map_err(LinkError::io("setting the socket of the host"))?;
            Ok(ClientStream::Tcp(stream))
        }
    }
}

/// Whether the socket or the port of `transport` takes a connection: what tells a host that
/// answers from the announcement a killed host left behind. Nothing is sent; a host closes a
/// connection that never greets.
pub fn answers(transport: &AnnouncedTransport) -> bool {
    connect(transport, None).is_ok()
}

/// What cuts a connection of a client from another thread ([`LinkClient::cutter`]): a call that
/// waits on it ends `Interrupted`, the connection closed both ways.
pub struct LinkCutter(ClientStream);

impl std::fmt::Debug for LinkCutter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkCutter").finish_non_exhaustive()
    }
}

impl LinkCutter {
    /// Closes the connection both ways; one closed already stays so.
    pub fn cut(&self) {
        self.0.shut();
    }

    /// Gives up the call `id`, sent whole already ([`LinkClient::send`] gave its number): what it
    /// still asks a person is taken away from her, and it is answered `command.cancelled`; one she
    /// accepted, or that asked nothing, is answered as it ends. The connection stays.
    ///
    /// # Errors
    ///
    /// The link broke.
    pub fn give_up(&mut self, id: u64) -> Result<(), LinkError> {
        let mut bytes = Vec::new();
        wire::write_give_up(&mut bytes, id);
        self.0
            .writer()
            .write_all(&bytes)
            .map_err(broken("writing to the host"))
    }
}

/// An error of the socket while doing `what`: a link that broke (`Interrupted`), or another
/// error of input or output.
fn broken(what: &'static str) -> impl FnOnce(io::Error) -> LinkError {
    move |error| match error.kind() {
        io::ErrorKind::UnexpectedEof
        | io::ErrorKind::NotConnected
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe => LinkError::Interrupted,
        _ => LinkError::Io { what, error },
    }
}

/// Whether `refusal`, of bounding a socket by `wait`, is the one of a socket its host closed
/// already, which some systems refuse as an input not valid. A wait of zero is refused the same
/// way, before any call to the system: that one is an error of the caller.
pub(crate) fn closed_by_its_host(wait: Option<Duration>, refusal: &io::Error) -> bool {
    !wait.is_some_and(|wait| wait.is_zero()) && refusal.kind() == io::ErrorKind::InvalidInput
}
