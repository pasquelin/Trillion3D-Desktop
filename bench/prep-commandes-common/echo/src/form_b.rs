//! Form B: `mio` alone. One thread waits in `Poll::poll` for the listener and every
//! connection; each connection reads as much as its socket holds into its own buffer, and
//! writes a whole message back before it reads the next. The buffer of a connection grows to
//! its largest message, once, and never shrinks. A connection waits only to read; it waits to
//! write only while a message it sends back does not fit in its socket, and stops once sent:
//! no wake for a socket that can take what is never sent.

use crate::{Config, Endpoint, HEADER, answer_empty, frame_length};
use mio::net::{TcpListener, TcpStream, UnixListener, UnixStream};
use mio::{Events, Interest, Poll, Registry, Token};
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
/// message is being sent back, `written` bytes of it so far; `waits_to_write` while the
/// connection is registered for writing too.
struct Connection {
    stream: Stream,
    token: Token,
    buffer: Vec<u8>,
    have: usize,
    frame: usize,
    writing: bool,
    written: usize,
    waits_to_write: bool,
}

impl Connection {
    /// Registers the connection for reading, and for writing when `write` says so.
    fn wait_for(&mut self, registry: &Registry, write: bool) -> io::Result<()> {
        let interest = if write {
            Interest::READABLE | Interest::WRITABLE
        } else {
            Interest::READABLE
        };
        match &mut self.stream {
            Stream::Unix(s) => registry.reregister(s, self.token, interest)?,
            Stream::Tcp(s) => registry.reregister(s, self.token, interest)?,
        }
        self.waits_to_write = write;
        Ok(())
    }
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
    // Room, in one wait, for the events of every connection (reading and writing are two
    // events under kqueue) and of the listener.
    let mut events = Events::with_capacity(2 * config.max_connections + 1);
    // The returns of `Poll::poll`, for the report: a count, never timed.
    let mut wakes = 0u64;
    loop {
        if let Err(e) = poll.poll(&mut events, None) {
            if e.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        wakes += 1;
        for event in &events {
            if event.token() == LISTENER {
                accept(&mut listener, &poll, &mut connections, own_uid, config)?;
                continue;
            }
            let slot = event.token().0;
            let Some(Some(connection)) = connections.get_mut(slot) else {
                continue;
            };
            if !drive(connection, poll.registry(), config, wakes).unwrap_or(false)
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
        let token = Token(slot);
        match &mut stream {
            Stream::Unix(s) => poll.registry().register(s, token, Interest::READABLE)?,
            Stream::Tcp(s) => poll.registry().register(s, token, Interest::READABLE)?,
        }
        connections[slot] = Some(Connection {
            stream,
            token,
            buffer: vec![0; config.read_buffer_bytes.max(HEADER)],
            have: 0,
            frame: 0,
            writing: false,
            written: 0,
            waits_to_write: false,
        });
    }
}

/// Reads and writes what the socket allows (the readiness of `mio` is edge-triggered: until
/// it would block). A write that would block registers the connection for writing until the
/// message is sent. `wakes`: the returns of the wait so far, for the report. False when the
/// connection is to be closed.
fn drive(c: &mut Connection, registry: &Registry, config: &Config, wakes: u64) -> io::Result<bool> {
    loop {
        if c.writing {
            while c.written < c.frame {
                match c.stream.write(&c.buffer[c.written..c.frame]) {
                    Ok(0) => return Ok(false),
                    Ok(n) => c.written += n,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        if !c.waits_to_write {
                            c.wait_for(registry, true)?;
                        }
                        return Ok(true);
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            if c.waits_to_write {
                c.wait_for(registry, false)?;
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
                // The answer takes the message's place; what was read past it follows it.
                let answer = answer_empty(&mut c.buffer, c.have, Some(wakes));
                c.have += answer - HEADER;
                c.frame = answer;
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
