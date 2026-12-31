//! The host-side echo server of the preparatory benches of `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, in the three forms
//! of the host's entry point (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.1.1), and the blocking client of the `t3dd` tool.
//!
//! The wire: a message is its length (4 bytes, little endian), then that many bytes; the server
//! sends it back as it came. With the feature `report`, a message of length 0 is answered by the
//! resources the server process has used so far (five `u64`, little endian: user and system CPU
//! time in ns, voluntary and involuntary context switches, and the wakes of the server's wait
//! for events, counted by form B only and `u64::MAX` in the others).
//!
//! The forms, each in its module, each compiled only with its feature:
//! - A (`form-a`): the standard library; blocking sockets; a thread that accepts, one reader
//!   thread per connection, one writer thread for every connection, asleep in `park` and woken
//!   by `Thread::unpark`; the reader hands each message to the writer through a bounded queue
//!   (`std::sync::mpsc::sync_channel`), as the design hands it through the frame;
//! - B (`form-b`): `mio` alone, one thread, every connection in one `Poll`;
//! - C (`form-c`): `tokio` `current_thread`, one thread, a task per connection.
//!
//! On a socket of the Unix domain, each form checks the identity of the peer as the design
//! does: `nix` (`getpeereid`) in A and B, `tokio` (`peer_cred`) in C; a peer of another user
//! is closed.

use std::fmt;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(feature = "form-a")]
mod form_a;
#[cfg(feature = "form-b")]
mod form_b;
#[cfg(feature = "form-c")]
mod form_c;

/// Bytes of the length that prefixes a message.
pub const HEADER: usize = 4;
/// The values of the resources of the process that open the answer to a message of length 0
/// under `report`: user and system time, voluntary and involuntary context switches.
pub const REPORT_USAGE_VALUES: usize = 4;
/// The place, among the values of that answer, of the wakes of the server's wait for events:
/// after those of the resources of the process.
pub const REPORT_POLL_WAKES: usize = REPORT_USAGE_VALUES;
/// The values of the answer to a message of length 0 under `report`: the resources, then the
/// wakes.
pub const REPORT_VALUES: usize = REPORT_POLL_WAKES + 1;
/// Bytes of the answer to a message of length 0 under `report`: one `u64` per value.
pub const REPORT_BYTES: usize = 8 * REPORT_VALUES;
/// Bytes of the answer to a message of length 0, its header included: the report under
/// `report`, the empty message itself otherwise.
const EMPTY_ANSWER_BYTES: usize = if cfg!(feature = "report") {
    HEADER + REPORT_BYTES
} else {
    HEADER
};

/// Default of `--max-connections`: `link.max_connections` of the design (§9.4).
pub const DEFAULT_MAX_CONNECTIONS: usize = 4;
/// Default of `--max-frame-bytes`: past it, a connection is closed. Above the largest message
/// the benches send (4 MiB).
pub const DEFAULT_MAX_FRAME_BYTES: usize = 64 << 20;
/// Default of `--read-buffer-bytes`: the first buffer of a connection in form B, which reads
/// as much as the socket holds.
pub const DEFAULT_READ_BUFFER_BYTES: usize = 64 << 10;

/// A form of the host's entry point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// The standard library alone.
    A,
    /// `mio` alone.
    B,
    /// `tokio` `current_thread`.
    C,
}

impl Form {
    /// The form named `name` (`a`, `b`, `c`).
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "a" | "A" => Ok(Self::A),
            "b" | "B" => Ok(Self::B),
            "c" | "C" => Ok(Self::C),
            _ => Err(format!("unknown form '{name}'")),
        }
    }

    /// The refusal of this form in a build that does not have it.
    fn not_compiled(self) -> String {
        format!("form {self:?} is not compiled in this build")
    }

    /// The forms this build has.
    pub fn compiled() -> Vec<Self> {
        let mut forms = Vec::new();
        if cfg!(feature = "form-a") {
            forms.push(Self::A);
        }
        if cfg!(feature = "form-b") {
            forms.push(Self::B);
        }
        if cfg!(feature = "form-c") {
            forms.push(Self::C);
        }
        forms
    }
}

/// Where the server listens: a socket of the Unix domain, or TCP (on the local loop).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Endpoint {
    /// A socket of the Unix domain at this path.
    Unix(PathBuf),
    /// A TCP socket at this address.
    Tcp(SocketAddr),
}

impl Endpoint {
    /// `unix:<path>` or `tcp:<address>`.
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(path) = text.strip_prefix("unix:") {
            return Ok(Self::Unix(PathBuf::from(path)));
        }
        if let Some(address) = text.strip_prefix("tcp:") {
            return address
                .parse()
                .map(Self::Tcp)
                .map_err(|e| format!("'{address}': {e}"));
        }
        Err(format!("'{text}': unix:<path> or tcp:<address> expected"))
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unix(path) => write!(f, "unix:{}", path.display()),
            Self::Tcp(address) => write!(f, "tcp:{address}"),
        }
    }
}

/// What a server is given.
pub struct Config {
    /// The form.
    pub form: Form,
    /// Where it listens (`tcp:` with port 0: a port the system chooses).
    pub endpoint: Endpoint,
    /// Connections served at once; past it, a new one is closed.
    pub max_connections: usize,
    /// Largest message; past it, the connection is closed.
    pub max_frame_bytes: usize,
    /// First buffer of a connection in form B.
    pub read_buffer_bytes: usize,
    /// Called first by every thread of the server, with its role (`accept`, `reader`,
    /// `writer`, `poll`, `runtime`): where a bench poses a thread class.
    pub on_thread_start: fn(&str),
    /// Called once the server listens, with where it listens (the port chosen, for TCP).
    pub on_ready: fn(&Endpoint),
}

/// Serves until the process ends, or an error.
pub fn serve(config: &Config) -> io::Result<()> {
    match config.form {
        #[cfg(feature = "form-a")]
        Form::A => form_a::serve(config),
        #[cfg(feature = "form-b")]
        Form::B => form_b::serve(config),
        #[cfg(feature = "form-c")]
        Form::C => form_c::serve(config),
        #[cfg(not(all(feature = "form-a", feature = "form-b", feature = "form-c")))]
        form => Err(io::Error::other(form.not_compiled())),
    }
}

/// The length a header announces.
pub fn frame_length(header: [u8; HEADER]) -> usize {
    u32::from_le_bytes(header) as usize
}

/// Makes `frame` ready to receive the message `header` announces: grown when it lacks room
/// (it never shrinks), the header put at its head. Returns the message's length, its header
/// included; its bytes go to `frame[HEADER..length]`. The same for every form and the relay.
#[inline]
pub fn prepare_frame(frame: &mut Vec<u8>, header: [u8; HEADER]) -> usize {
    let size = HEADER + frame_length(header);
    if frame.len() < size {
        frame.resize(size, 0);
    }
    frame[..HEADER].copy_from_slice(&header);
    size
}

/// Puts the answer to a message of length 0 at the head of `buffer`, in place of the message's
/// header, and moves the bytes read after that header (`have` bytes read in all, the header
/// among them) to follow the answer. `buffer` grows when it lacks room and never shrinks: the
/// round trips after a report find it as large as before. `poll_wakes`: the wakes of the
/// server's wait for events, when its form counts them. Returns the answer's length, its
/// header included.
pub fn answer_empty(buffer: &mut Vec<u8>, have: usize, poll_wakes: Option<u64>) -> usize {
    let answer = empty_answer(poll_wakes);
    if answer.len() == HEADER {
        return HEADER;
    }
    let room = have - HEADER + answer.len();
    if buffer.len() < room {
        buffer.resize(room, 0);
    }
    buffer.copy_within(HEADER..have, answer.len());
    buffer[..answer.len()].copy_from_slice(&answer);
    answer.len()
}

/// The answer to a message of length 0, its header included, in a fixed array: under
/// `report`, the resources of the process and `poll_wakes` (`u64::MAX` when not counted);
/// otherwise the empty message.
fn empty_answer(poll_wakes: Option<u64>) -> [u8; EMPTY_ANSWER_BYTES] {
    #[cfg(feature = "report")]
    {
        let mut answer = [0u8; EMPTY_ANSWER_BYTES];
        let mut values = [0u64; REPORT_VALUES];
        values[..REPORT_USAGE_VALUES].copy_from_slice(&usage());
        values[REPORT_POLL_WAKES] = poll_wakes.unwrap_or(u64::MAX);
        answer[..HEADER].copy_from_slice(&(REPORT_BYTES as u32).to_le_bytes());
        for (k, value) in values.iter().enumerate() {
            let at = HEADER + 8 * k;
            answer[at..at + 8].copy_from_slice(&value.to_le_bytes());
        }
        answer
    }
    #[cfg(not(feature = "report"))]
    {
        let _ = poll_wakes;
        [0u8; EMPTY_ANSWER_BYTES]
    }
}

/// The resources of the process: user and system time in ns, voluntary and involuntary
/// context switches.
#[cfg(feature = "report")]
fn usage() -> [u64; REPORT_USAGE_VALUES] {
    use nix::sys::resource::{UsageWho, getrusage};
    let Ok(usage) = getrusage(UsageWho::RUSAGE_SELF) else {
        return [u64::MAX; REPORT_USAGE_VALUES];
    };
    let ns = |t: nix::sys::time::TimeVal| {
        u64::try_from(t.tv_sec()).unwrap_or(0) * 1_000_000_000
            + u64::try_from(t.tv_usec()).unwrap_or(0) * 1_000
    };
    [
        ns(usage.user_time()),
        ns(usage.system_time()),
        u64::try_from(usage.voluntary_context_switches()).unwrap_or(0),
        u64::try_from(usage.involuntary_context_switches()).unwrap_or(0),
    ]
}

/// The program of a host-side echo server: `--endpoint <unix:path|tcp:address>`, and
/// optionally `--form <a|b|c>` (default: the only form of the build), `--max-connections`,
/// `--max-frame-bytes`, `--read-buffer-bytes`. It writes `ready <endpoint>` on its output once
/// it listens, then serves until it is stopped.
pub fn host_main() -> ExitCode {
    host_main_with(|_| {})
}

/// [`host_main`], with `on_thread_start` called first by every thread of the server.
pub fn host_main_with(on_thread_start: fn(&str)) -> ExitCode {
    match host_config(std::env::args().skip(1), on_thread_start)
        .and_then(|config| serve(&config).map_err(|e| format!("{}: {e}", config.endpoint)))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("echo: {message}");
            ExitCode::FAILURE
        }
    }
}

/// The configuration a command line gives.
pub fn host_config(
    words: impl IntoIterator<Item = String>,
    on_thread_start: fn(&str),
) -> Result<Config, String> {
    let mut endpoint = None;
    let compiled = Form::compiled();
    let mut form = match compiled.as_slice() {
        [only] => Some(*only),
        _ => None,
    };
    let mut max_connections = DEFAULT_MAX_CONNECTIONS;
    let mut max_frame_bytes = DEFAULT_MAX_FRAME_BYTES;
    let mut read_buffer_bytes = DEFAULT_READ_BUFFER_BYTES;
    let mut words = words.into_iter();
    while let Some(name) = words.next() {
        let value = words
            .next()
            .ok_or_else(|| format!("{name} needs a value"))?;
        let number = || {
            value
                .parse::<usize>()
                .map_err(|_| format!("{name}: cannot read '{value}'"))
        };
        match name.as_str() {
            "--endpoint" => endpoint = Some(Endpoint::parse(&value)?),
            "--form" => form = Some(Form::parse(&value)?),
            "--max-connections" => max_connections = number()?.max(1),
            "--max-frame-bytes" => max_frame_bytes = number()?,
            "--read-buffer-bytes" => read_buffer_bytes = number()?.max(HEADER),
            _ => return Err(format!("unknown option {name}")),
        }
    }
    let form = form.ok_or("--form is needed: this build has several forms")?;
    if !compiled.contains(&form) {
        return Err(form.not_compiled());
    }
    Ok(Config {
        form,
        endpoint: endpoint.ok_or("--endpoint is needed")?,
        max_connections,
        max_frame_bytes,
        read_buffer_bytes,
        on_thread_start,
        on_ready: announce,
    })
}

/// Writes `ready <endpoint>` on the output, flushed.
pub fn announce(endpoint: &Endpoint) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "ready {endpoint}");
    let _ = out.flush();
}

/// A blocking stream: the client's, and the one form A serves on the host's side.
pub enum ClientStream {
    /// Unix domain.
    Unix(UnixStream),
    /// TCP, with `TCP_NODELAY`.
    Tcp(TcpStream),
}

impl ClientStream {
    /// Connects to `endpoint`.
    pub fn connect(endpoint: &Endpoint) -> io::Result<Self> {
        Ok(match endpoint {
            Endpoint::Unix(path) => Self::Unix(UnixStream::connect(path)?),
            Endpoint::Tcp(address) => {
                let stream = TcpStream::connect(address)?;
                stream.set_nodelay(true)?;
                Self::Tcp(stream)
            }
        })
    }

    /// A second handle on the same socket.
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(match self {
            Self::Unix(s) => Self::Unix(s.try_clone()?),
            Self::Tcp(s) => Self::Tcp(s.try_clone()?),
        })
    }
}

impl Read for ClientStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Unix(s) => s.read(buf),
            Self::Tcp(s) => s.read(buf),
        }
    }
}

impl Write for ClientStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Unix(s) => s.write(buf),
            Self::Tcp(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The client of the `t3dd` tool towards the host: the standard library, blocking sockets. A
/// round trip allocates nothing: the message and its answer live in buffers made once.
pub struct Client {
    stream: ClientStream,
    sent: Vec<u8>,
    received: Vec<u8>,
}

impl Client {
    /// Connects to `endpoint`, with buffers for messages of `largest` bytes.
    pub fn connect(endpoint: &Endpoint, largest: usize) -> io::Result<Self> {
        Ok(Self {
            stream: ClientStream::connect(endpoint)?,
            sent: Vec::with_capacity(HEADER + largest),
            received: vec![0; HEADER + largest.max(REPORT_BYTES)],
        })
    }

    /// The message of the next round trips: `size` bytes drawn from `seed`.
    pub fn set_message(&mut self, size: usize, seed: u64) {
        self.sent.clear();
        self.sent
            .extend_from_slice(&u32::try_from(size).unwrap_or(u32::MAX).to_le_bytes());
        let mut x = seed | 1;
        self.sent.extend((0..size).map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x.to_le_bytes()[0]
        }));
        if self.received.len() < self.sent.len() {
            self.received.resize(self.sent.len(), 0);
        }
    }

    /// Sends the message and reads its answer whole.
    pub fn round_trip(&mut self) -> io::Result<()> {
        self.stream.write_all(&self.sent)?;
        let length = self.read_answer()?;
        if length + HEADER != self.sent.len() {
            return Err(io::Error::other(format!(
                "an answer of {length} bytes to a message of {}",
                self.sent.len() - HEADER
            )));
        }
        Ok(())
    }

    /// Whether the last answer is the message, byte for byte.
    pub fn answer_matches(&self) -> bool {
        self.received.get(..self.sent.len()) == Some(&self.sent[..])
    }

    /// The resources of the server process, and the wakes of its wait for events (`report`):
    /// a message of length 0.
    pub fn report(&mut self) -> io::Result<[u64; REPORT_VALUES]> {
        self.stream.write_all(&0u32.to_le_bytes())?;
        let length = self.read_answer()?;
        if length != REPORT_BYTES {
            return Err(io::Error::other("the server does not report"));
        }
        let mut values = [0u64; REPORT_VALUES];
        for (k, value) in values.iter_mut().enumerate() {
            let at = HEADER + 8 * k;
            let mut bytes = [0u8; 8];
            bytes.copy_from_slice(&self.received[at..at + 8]);
            *value = u64::from_le_bytes(bytes);
        }
        Ok(values)
    }

    fn read_answer(&mut self) -> io::Result<usize> {
        let mut header = [0u8; HEADER];
        self.stream.read_exact(&mut header)?;
        let length = frame_length(header);
        if HEADER + length > self.received.len() {
            return Err(io::Error::other(format!("an answer of {length} bytes")));
        }
        self.received[..HEADER].copy_from_slice(&header);
        self.stream
            .read_exact(&mut self.received[HEADER..HEADER + length])?;
        Ok(length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    #[test]
    fn endpoints_are_read_and_written() {
        let unix = Endpoint::parse("unix:/tmp/x.sock");
        assert_eq!(unix, Ok(Endpoint::Unix(PathBuf::from("/tmp/x.sock"))));
        let tcp = Endpoint::parse("tcp:127.0.0.1:0");
        assert!(tcp.is_ok());
        assert!(Endpoint::parse("udp:x").is_err());
        if let Ok(tcp) = tcp {
            assert_eq!(tcp.to_string(), "tcp:127.0.0.1:0");
        }
    }

    #[test]
    fn a_command_line_gives_a_configuration() {
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        let forms = Form::compiled();
        let config = host_config(
            words(&["--endpoint", "tcp:127.0.0.1:0", "--max-connections", "2"]),
            |_| {},
        );
        if forms.len() == 1 {
            assert!(config.is_ok_and(|c| c.max_connections == 2));
        } else {
            assert!(config.is_err());
        }
        assert!(host_config(words(&["--form", "z"]), |_| {}).is_err());
        assert!(host_config(words(&["--bad", "1"]), |_| {}).is_err());
    }

    /// The answer to an empty message takes its place, keeps what follows, and never shrinks
    /// the buffer.
    #[test]
    fn an_empty_message_is_answered_in_place() {
        let mut buffer = vec![0u8; 64];
        buffer[HEADER..HEADER + 3].copy_from_slice(&[7, 8, 9]);
        let answer = answer_empty(&mut buffer, HEADER + 3, Some(5));
        assert_eq!(buffer.len(), 64);
        assert_eq!(answer, EMPTY_ANSWER_BYTES);
        assert_eq!(&buffer[answer..answer + 3], &[7, 8, 9]);
        if cfg!(feature = "report") {
            let mut header = [0u8; HEADER];
            header.copy_from_slice(&buffer[..HEADER]);
            assert_eq!(frame_length(header), REPORT_BYTES);
            let last = HEADER + REPORT_BYTES - 8;
            assert_eq!(buffer[last..last + 8], 5u64.to_le_bytes());
        }
        let mut small = vec![0u8; HEADER];
        assert_eq!(answer_empty(&mut small, HEADER, None), EMPTY_ANSWER_BYTES);
        assert_eq!(small.len(), EMPTY_ANSWER_BYTES);
    }

    static PORT: AtomicU32 = AtomicU32::new(0);

    fn note_ready(endpoint: &Endpoint) {
        if let Endpoint::Tcp(address) = endpoint {
            PORT.store(u32::from(address.port()), Ordering::SeqCst);
        }
    }

    fn config(form: Form, endpoint: Endpoint) -> Config {
        Config {
            form,
            endpoint,
            max_connections: 2,
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
            read_buffer_bytes: 16,
            on_thread_start: |_| {},
            on_ready: note_ready,
        }
    }

    fn sizes_come_back(form: Form, endpoint: &Endpoint) {
        let mut client = None;
        for _ in 0..500 {
            if let Ok(c) = Client::connect(endpoint, 1 << 20) {
                client = Some(c);
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(client.is_some(), "{form:?} {endpoint}");
        let Some(mut client) = client else { return };
        for size in [1, 256, 4096, 70_000, 1 << 20] {
            client.set_message(size, size as u64);
            assert!(client.round_trip().is_ok(), "{form:?} {size}");
            assert!(client.answer_matches(), "{form:?} {size}");
        }
        let report = client.report();
        if cfg!(feature = "report") {
            // Only form B counts the wakes of its wait.
            let counted = |wakes: u64| (wakes != u64::MAX) == (form == Form::B);
            assert!(
                report.is_ok_and(|r| r[0] > 0 && counted(r[REPORT_POLL_WAKES])),
                "{form:?}"
            );
            for size in [3, 1 << 20] {
                client.set_message(size, size as u64);
                assert!(client.round_trip().is_ok() && client.answer_matches());
            }
        }
    }

    /// Every form of the build echoes over a socket of the Unix domain.
    #[test]
    fn every_compiled_form_echoes_over_unix() {
        for form in Form::compiled() {
            let path = std::env::temp_dir().join(format!(
                "t3dd-echo-test-{}-{form:?}.sock",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&path);
            let endpoint = Endpoint::Unix(path.clone());
            let served = config(form, endpoint.clone());
            std::thread::spawn(move || serve(&served));
            sizes_come_back(form, &endpoint);
            let _ = std::fs::remove_file(&path);
        }
    }

    /// Every form of the build echoes over TCP: a message of each size comes back whole.
    #[test]
    fn every_compiled_form_echoes_over_tcp() {
        for form in Form::compiled() {
            PORT.store(0, Ordering::SeqCst);
            let served = config(form, Endpoint::Tcp(SocketAddr::from(([127, 0, 0, 1], 0))));
            std::thread::spawn(move || serve(&served));
            let mut port = 0;
            for _ in 0..500 {
                port = PORT.load(Ordering::SeqCst);
                if port != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_ne!(port, 0, "{form:?} never listened");
            let endpoint = Endpoint::Tcp(SocketAddr::from(([127, 0, 0, 1], port as u16)));
            sizes_come_back(form, &endpoint);
        }
    }
}
