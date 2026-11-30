//! The client of the link (docs/design/commandes.md §4): blocking, for the tool `t3dd` and
//! the tests. It reaches a host by its announcement, greets it with the token, and sends calls
//! numbered by itself; each answer carries the number of its call. A link that breaks before an
//! answer gives [`LinkError::Interrupted`]: a call that writes is called again with the same
//! key of request, after a new greeting that takes the source back (`ClientIdentity::resume`).

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use crate::announce::{AnnouncedTransport, HostAnnouncement};
use crate::error::LinkError;
use crate::token::SessionToken;
use crate::wire::{self, CallHeader, Hello, LENGTH_PREFIX_BYTES, ToClient, WIRE};

/// What a client says of itself when it greets a host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientIdentity {
    /// Its name: written in the journal of the host, never taken as an identity.
    pub client: String,
    /// Whether its input and output are a terminal: a person at the keyboard, presumed.
    pub terminal: bool,
    /// The number of a source it held before a cut, to take its keys of request back.
    pub resume: Option<u32>,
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
        }
    }
}

/// An answer the host gave.
#[derive(Debug)]
pub struct ClientAnswer {
    /// The number of the call it answers; `None` for a refusal of no call.
    pub id: Option<u64>,
    /// The envelope `t3dd.result.v1`, as JSON; or the refusal of the host.
    pub outcome: Result<Vec<u8>, LinkError>,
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
    /// The bytes of the last message read.
    message: Vec<u8>,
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

    /// Reaches the host of `announcement` and greets it with `token`, as `identity`.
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
        // The greeting is written before the connection, so that it follows the connection at
        // once, in one write: a host takes a greeting already there when it accepts.
        let most = announcement.max_message_bytes;
        let mut hello = Vec::new();
        let greeting = Hello {
            wire: WIRE.to_owned(),
            token: token.to_text(),
            client: identity.client.clone(),
            terminal: identity.terminal,
            resume: identity.resume,
        };
        // Written whole, then measured: a greeting too long is said with its length.
        let _whole = wire::write_hello(&mut hello, &greeting, u64::MAX);
        let bytes =
            u64::try_from(hello.len().saturating_sub(LENGTH_PREFIX_BYTES)).unwrap_or(u64::MAX);
        if bytes > most {
            return Err(LinkError::TooLarge { bytes, most });
        }
        let stream = match &announcement.transport {
            #[cfg(unix)]
            AnnouncedTransport::Unix(path) => ClientStream::Unix(
                std::os::unix::net::UnixStream::connect(path)
                    .map_err(LinkError::io("reaching the host"))?,
            ),
            #[cfg(not(unix))]
            AnnouncedTransport::Unix(_) => {
                return Err(LinkError::LocalTransportUnavailable {
                    why: String::from("a socket of the Unix domain is not reached on this system"),
                });
            }
            AnnouncedTransport::Tcp(port) => {
                let stream = TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, *port)))
                    .map_err(LinkError::io("reaching the host"))?;
                // A call is small and its answer awaited: sent at once, never held back to join
                // what follows.
                stream
                    .set_nodelay(true)
                    .map_err(LinkError::io("setting the socket of the host"))?;
                ClientStream::Tcp(stream)
            }
        };
        let mut client = Self {
            stream,
            most,
            next_id: 0,
            source: 0,
            resumed: false,
            generation: 0,
            message: Vec::new(),
        };
        let unsent = match client.send_bytes(&hello) {
            Ok(()) => None,
            // A host that refused the connection (every place taken) may have closed it before
            // the greeting came: what it said before closing is read all the same.
            Err(LinkError::Interrupted) => Some(LinkError::Interrupted),
            Err(other) => return Err(other),
        };
        if let Err(error) = client.read_message() {
            return Err(unsent.unwrap_or(error));
        }
        match wire::read_to_client(&client.message) {
            Ok(ToClient::Welcome {
                source,
                resumed,
                generation,
            }) => {
                client.source = source;
                client.resumed = resumed;
                client.generation = generation;
                Ok(client)
            }
            Ok(ToClient::Refused { code, message, .. }) => {
                Err(LinkError::Refused { code, message })
            }
            Ok(ToClient::Answer { .. }) => Err(LinkError::Malformed {
                why: "the host answered before it welcomed",
            }),
            Err(fault) => Err(LinkError::Malformed { why: fault.why() }),
        }
    }

    /// The number of the source of the connection: given back in `ClientIdentity::resume` after
    /// a cut, it takes back the keys of request.
    pub fn source(&self) -> u32 {
        self.source
    }

    /// Whether the host took back a source held before a cut.
    pub fn resumed(&self) -> bool {
        self.resumed
    }

    /// The generation of the catalogue of the host when it welcomed the client.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the connection sends at once on the loopback of TCP, for the tests that read it.
    #[cfg(all(test, unix))]
    pub(crate) fn sends_at_once(&self) -> bool {
        match &self.stream {
            ClientStream::Tcp(stream) => stream.nodelay().unwrap_or(false),
            ClientStream::Unix(_) => false,
        }
    }

    /// Bounds how long a read waits for the host; `None`: for ever.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), LinkError> {
        match &self.stream {
            #[cfg(unix)]
            ClientStream::Unix(stream) => stream.set_read_timeout(timeout),
            ClientStream::Tcp(stream) => stream.set_read_timeout(timeout),
        }
        .map_err(LinkError::io("bounding a read"))
    }

    /// Sends `call`; its number comes back, which its answer carries.
    pub fn send(&mut self, call: &ClientCall<'_>) -> Result<u64, LinkError> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let header = CallHeader {
            id,
            name: call.name.to_owned(),
            track: call.track,
            dry_run: call.dry_run,
            wait_ms: call.wait_ms,
            request_key: call.request_key.map(str::to_owned),
        };
        let mut bytes = Vec::new();
        if !wire::write_call(&mut bytes, &header, call.args, self.most) {
            return Err(LinkError::TooLarge {
                bytes: u64::try_from(call.args.len()).unwrap_or(u64::MAX),
                most: self.most,
            });
        }
        self.send_bytes(&bytes)?;
        Ok(id)
    }

    /// The next answer of the host, whichever call it answers.
    pub fn receive(&mut self) -> Result<ClientAnswer, LinkError> {
        self.read_message()?;
        match wire::read_to_client(&self.message) {
            Ok(ToClient::Answer { id, envelope }) => Ok(ClientAnswer {
                id: Some(id),
                outcome: Ok(envelope.to_vec()),
            }),
            Ok(ToClient::Refused { id, code, message }) => Ok(ClientAnswer {
                id,
                outcome: Err(LinkError::Refused { code, message }),
            }),
            Ok(ToClient::Welcome { .. }) => Err(LinkError::Malformed {
                why: "the host welcomed twice",
            }),
            Err(fault) => Err(LinkError::Malformed { why: fault.why() }),
        }
    }

    /// Sends `call` and waits for its answer, alone on the connection: the envelope, as JSON.
    pub fn call(&mut self, call: &ClientCall<'_>) -> Result<Vec<u8>, LinkError> {
        let id = self.send(call)?;
        loop {
            let answer = self.receive()?;
            match answer.id {
                Some(answered) if answered == id => return answer.outcome,
                // A refusal of no call ends the connection.
                None => return answer.outcome,
                Some(_) => {}
            }
        }
    }

    /// Writes `bytes`; a link that broke is said `Interrupted`.
    fn send_bytes(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.stream
            .writer()
            .write_all(bytes)
            .map_err(broken("writing to the host"))
    }

    /// Reads one message into `message`, its prefix removed, bounded by `most`: a longer one is
    /// never read, and the connection is closed, since what follows cannot be told apart.
    fn read_message(&mut self) -> Result<(), LinkError> {
        let mut prefix = [0_u8; LENGTH_PREFIX_BYTES];
        self.stream
            .reader()
            .read_exact(&mut prefix)
            .map_err(broken("reading from the host"))?;
        let bytes = u64::from(u32::from_be_bytes(prefix));
        let Some(length) = usize::try_from(bytes).ok().filter(|_| bytes <= self.most) else {
            self.stream.shut();
            return Err(LinkError::TooLarge {
                bytes,
                most: self.most,
            });
        };
        self.message.clear();
        self.message.resize(length, 0);
        self.stream
            .reader()
            .read_exact(&mut self.message)
            .map_err(broken("reading from the host"))
    }
}

/// An error of the socket while doing `what`: a link that broke (`Interrupted`), or another
/// error of input or output, a read that ran out of time among them.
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
