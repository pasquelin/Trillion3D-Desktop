//! Form A: the standard library alone, blocking sockets. The calling thread accepts; one
//! reader thread per connection reads a whole message and hands it to the one writer thread
//! through a queue, then wakes it by `Thread::unpark`; the writer, asleep in `park` when it has
//! nothing to write, sends each message back and returns its buffer to the reader, so that a
//! connection allocates its buffer once.

use crate::{Config, Endpoint, HEADER, answer_empty, frame_length};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, Thread};

enum Stream {
    Unix(UnixStream),
    Tcp(TcpStream),
}

impl Stream {
    fn try_clone(&self) -> io::Result<Self> {
        Ok(match self {
            Self::Unix(s) => Self::Unix(s.try_clone()?),
            Self::Tcp(s) => Self::Tcp(s.try_clone()?),
        })
    }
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

/// What a reader or the thread that accepts tells the writer.
enum Message {
    /// A connection opened: its writing half, and where its buffers go back.
    Open(u64, Stream, Sender<Vec<u8>>),
    /// A whole message to send back, its header included.
    Frame(u64, Vec<u8>),
    /// The connection closed.
    Close(u64),
}

enum Listener {
    Unix(UnixListener),
    Tcp(TcpListener),
}

pub fn serve(config: &Config) -> io::Result<()> {
    (config.on_thread_start)("accept");
    let own_uid = nix::unistd::getuid();
    let listener = match &config.endpoint {
        Endpoint::Unix(path) => Listener::Unix(UnixListener::bind(path)?),
        Endpoint::Tcp(address) => Listener::Tcp(TcpListener::bind(address)?),
    };
    let (queue, inbox) = channel();
    let hook = config.on_thread_start;
    let writer = thread::Builder::new()
        .name("echo-a-writer".into())
        .spawn(move || write_loop(&inbox, hook))?;
    let writer = writer.thread().clone();
    let active = Arc::new(AtomicUsize::new(0));
    match &listener {
        Listener::Unix(_) => (config.on_ready)(&config.endpoint),
        Listener::Tcp(l) => (config.on_ready)(&Endpoint::Tcp(l.local_addr()?)),
    }
    let mut next_id = 0u64;
    loop {
        let stream = match &listener {
            Listener::Unix(l) => {
                let (s, _) = l.accept()?;
                match nix::unistd::getpeereid(&s) {
                    Ok((uid, _)) if uid == own_uid => Stream::Unix(s),
                    _ => continue,
                }
            }
            Listener::Tcp(l) => {
                let (s, _) = l.accept()?;
                s.set_nodelay(true)?;
                Stream::Tcp(s)
            }
        };
        if active.load(Ordering::Acquire) >= config.max_connections {
            continue;
        }
        active.fetch_add(1, Ordering::AcqRel);
        next_id += 1;
        let id = next_id;
        let (back, buffers) = channel();
        if queue
            .send(Message::Open(id, stream.try_clone()?, back))
            .is_err()
        {
            return Err(io::Error::other("the writer stopped"));
        }
        writer.unpark();
        let (queue, writer, active) = (queue.clone(), writer.clone(), Arc::clone(&active));
        let max_frame_bytes = config.max_frame_bytes;
        thread::Builder::new()
            .name("echo-a-reader".into())
            .spawn(move || {
                hook("reader");
                read_loop(id, stream, &queue, &buffers, &writer, max_frame_bytes);
                let _ = queue.send(Message::Close(id));
                writer.unpark();
                active.fetch_sub(1, Ordering::AcqRel);
            })?;
    }
}

fn read_loop(
    id: u64,
    mut stream: Stream,
    queue: &Sender<Message>,
    buffers: &Receiver<Vec<u8>>,
    writer: &Thread,
    max_frame_bytes: usize,
) {
    loop {
        let mut header = [0u8; HEADER];
        if stream.read_exact(&mut header).is_err() {
            return;
        }
        let length = frame_length(header);
        if length > max_frame_bytes {
            return;
        }
        let mut frame = buffers.try_recv().unwrap_or_default();
        frame.clear();
        frame.extend_from_slice(&header);
        frame.resize(HEADER + length, 0);
        if stream.read_exact(&mut frame[HEADER..]).is_err() {
            return;
        }
        if length == 0 {
            answer_empty(&mut frame);
        }
        if queue.send(Message::Frame(id, frame)).is_err() {
            return;
        }
        writer.unpark();
    }
}

fn write_loop(inbox: &Receiver<Message>, on_thread_start: fn(&str)) {
    on_thread_start("writer");
    let mut connections: HashMap<u64, (Stream, Sender<Vec<u8>>)> = HashMap::new();
    loop {
        loop {
            match inbox.try_recv() {
                Ok(Message::Open(id, stream, back)) => {
                    connections.insert(id, (stream, back));
                }
                Ok(Message::Frame(id, frame)) => {
                    if let Some((stream, back)) = connections.get_mut(&id) {
                        if stream.write_all(&frame).is_err() {
                            connections.remove(&id);
                        } else {
                            let _ = back.send(frame);
                        }
                    }
                }
                Ok(Message::Close(id)) => {
                    connections.remove(&id);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        thread::park();
    }
}
