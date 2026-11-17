//! Form B: `mio` alone. One thread waits in `Poll::poll` for the listener and every
//! connection; each connection reads as much as its socket holds into its own buffer, and
//! writes a whole message back before it reads the next. The buffer of a connection grows to
//! its largest message, once.

use crate::{Config, Endpoint, HEADER, answer_empty, frame_length};
use mio::net::{TcpListener, TcpStream, UnixListener, UnixStream};
use mio::{Events, Interest, Poll, Token};
use std::io::{self, ErrorKind, Read, Write};

/// The token of the listener; a connection's token is its place in the table.
const LISTENER: Token = Token(usize::MAX);

enum Listener {
    Unix(UnixListener),
    Tcp(TcpListener),
}

enum Stream {
    Unix(UnixStream),
    Tcp(TcpStream),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Unix(s) => s.read(buf),
            Self::Tcp(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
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

/// One connection: its buffer holds `have` bytes read; `frame` is the length of the message
/// at its head, header included, once its header is read (0 before); while `writing`, the
/// message is being sent back, `written` bytes of it so far.
struct Connection {
    stream: Stream,
    buffer: Vec<u8>,
    have: usize,
    frame: usize,
    writing: bool,
    written: usize,
}

pub fn serve(config: &Config) -> io::Result<()> {
    (config.on_thread_start)("poll");
    let own_uid = nix::unistd::getuid();
    let mut poll = Poll::new()?;
    let mut listener = match &config.endpoint {
        Endpoint::Unix(path) => Listener::Unix(UnixListener::bind(path)?),
        Endpoint::Tcp(address) => Listener::Tcp(TcpListener::bind(*address)?),
    };
    match &mut listener {
        Listener::Unix(l) => {
            poll.registry().register(l, LISTENER, Interest::READABLE)?;
            (config.on_ready)(&config.endpoint);
        }
        Listener::Tcp(l) => {
            poll.registry().register(l, LISTENER, Interest::READABLE)?;
            (config.on_ready)(&Endpoint::Tcp(l.local_addr()?));
        }
    }
    let mut connections: Vec<Option<Connection>> =
        (0..config.max_connections).map(|_| None).collect();
    // Room for an event of each connection and of the listener, in one wait.
    let mut events = Events::with_capacity(config.max_connections + 1);
    loop {
        if let Err(e) = poll.poll(&mut events, None) {
            if e.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        for event in &events {
            if event.token() == LISTENER {
                accept(&mut listener, &poll, &mut connections, own_uid, config)?;
                continue;
            }
            let slot = event.token().0;
            let Some(Some(connection)) = connections.get_mut(slot) else {
                continue;
            };
            if !drive(connection, config).unwrap_or(false)
                && let Some(mut gone) = connections[slot].take()
            {
                let _ = match &mut gone.stream {
                    Stream::Unix(s) => poll.registry().deregister(s),
                    Stream::Tcp(s) => poll.registry().deregister(s),
                };
            }
        }
    }
}

/// Accepts every connection waiting; past the table's room, a connection is closed.
fn accept(
    listener: &mut Listener,
    poll: &Poll,
    connections: &mut [Option<Connection>],
    own_uid: nix::unistd::Uid,
    config: &Config,
) -> io::Result<()> {
    loop {
        let accepted = match listener {
            Listener::Unix(l) => l.accept().map(|(s, _)| {
                let ours = nix::unistd::getpeereid(&s).is_ok_and(|(uid, _)| uid == own_uid);
                ours.then_some(Stream::Unix(s))
            }),
            Listener::Tcp(l) => l.accept().and_then(|(s, _)| {
                s.set_nodelay(true)?;
                Ok(Some(Stream::Tcp(s)))
            }),
        };
        let mut stream = match accepted {
            Ok(Some(stream)) => stream,
            Ok(None) => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let Some(slot) = connections.iter().position(Option::is_none) else {
            continue;
        };
        let interest = Interest::READABLE | Interest::WRITABLE;
        match &mut stream {
            Stream::Unix(s) => poll.registry().register(s, Token(slot), interest)?,
            Stream::Tcp(s) => poll.registry().register(s, Token(slot), interest)?,
        }
        connections[slot] = Some(Connection {
            stream,
            buffer: vec![0; config.read_buffer_bytes.max(HEADER)],
            have: 0,
            frame: 0,
            writing: false,
            written: 0,
        });
    }
}

/// Reads and writes what the socket allows (the readiness of `mio` is edge-triggered: until
/// it would block). False when the connection is to be closed.
fn drive(c: &mut Connection, config: &Config) -> io::Result<bool> {
    loop {
        if c.writing {
            while c.written < c.frame {
                match c.stream.write(&c.buffer[c.written..c.frame]) {
                    Ok(0) => return Ok(false),
                    Ok(n) => c.written += n,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(true),
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            // The message is sent; what was read past it moves to the head.
            c.buffer.copy_within(c.frame..c.have, 0);
            c.have -= c.frame;
            c.frame = 0;
            c.writing = false;
            c.written = 0;
        }
        if c.frame == 0 && c.have >= HEADER {
            let mut header = [0u8; HEADER];
            header.copy_from_slice(&c.buffer[..HEADER]);
            let length = frame_length(header);
            if length > config.max_frame_bytes {
                return Ok(false);
            }
            c.frame = HEADER + length;
            if c.buffer.len() < c.frame {
                c.buffer.resize(c.frame, 0);
            }
        }
        if c.frame != 0 && c.have >= c.frame {
            if c.frame == HEADER {
                answer_empty_in_place(c);
            }
            c.writing = true;
            continue;
        }
        // The buffer always has room here: a message not whole is shorter than the buffer.
        match c.stream.read(&mut c.buffer[c.have..]) {
            Ok(0) => return Ok(false),
            Ok(n) => c.have += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(true),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// The answer to a message of length 0 put at the head of the buffer, what follows it kept.
fn answer_empty_in_place(c: &mut Connection) {
    let mut answer = c.buffer[..HEADER].to_vec();
    answer_empty(&mut answer);
    if answer.len() == HEADER {
        return;
    }
    let rest = c.buffer[HEADER..c.have].to_vec();
    c.buffer.clear();
    c.buffer.extend_from_slice(&answer);
    c.buffer.extend_from_slice(&rest);
    c.frame = answer.len();
    c.have = c.buffer.len();
    let room = c.have + HEADER;
    if c.buffer.len() < room {
        c.buffer.resize(room, 0);
    }
}
