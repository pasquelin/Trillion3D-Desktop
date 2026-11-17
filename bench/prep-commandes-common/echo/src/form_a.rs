//! Form A: the standard library alone, blocking sockets. The calling thread accepts; one
//! reader thread per connection reads a whole message and hands it to the one writer thread
//! through a bounded queue, then wakes it by `Thread::unpark`; the writer, asleep in `park` when
//! it has nothing to write, sends each message back and returns its buffer to the reader. A
//! connection has two buffers from its opening, so that the reader never waits for the one the
//! writer still sends; each grows to the connection's largest message, once, and never shrinks.

use crate::{ClientStream, Config, Endpoint, HEADER, answer_empty, frame_length};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::thread::{self, Thread};

/// The buffers of a connection: one the reader fills while the writer sends the other.
const BUFFERS_PER_CONNECTION: usize = 2;
/// What one connection can have in the writer's queue at once: its opening, a message in each
/// of its buffers, its closing. The queue holds that much for every connection served at once
/// (made once, at its creation: a message sent allocates nothing); full, a sender waits.
const QUEUED_PER_CONNECTION: usize = 2 + BUFFERS_PER_CONNECTION;

/// What a reader or the thread that accepts tells the writer.
enum Message {
    /// A connection opened: its writing half, and where its buffers go back.
    Open(u64, ClientStream, SyncSender<Vec<u8>>),
    /// A whole message to send back: its buffer and its length, header included.
    Frame(u64, Vec<u8>, usize),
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
    let (queue, inbox) = sync_channel(config.max_connections * QUEUED_PER_CONNECTION);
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
                    Ok((uid, _)) if uid == own_uid => ClientStream::Unix(s),
                    _ => continue,
                }
            }
            Listener::Tcp(l) => {
                let (s, _) = l.accept()?;
                s.set_nodelay(true)?;
                ClientStream::Tcp(s)
            }
        };
        if active.load(Ordering::Acquire) >= config.max_connections {
            continue;
        }
        active.fetch_add(1, Ordering::AcqRel);
        next_id += 1;
        let id = next_id;
        let (back, buffers) = sync_channel(BUFFERS_PER_CONNECTION);
        for _ in 0..BUFFERS_PER_CONNECTION {
            // Room for each: the channel holds every buffer of the connection.
            let _ = back.try_send(Vec::new());
        }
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
    mut stream: ClientStream,
    queue: &SyncSender<Message>,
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
        // One of the two buffers is always back by now: the client waits for each answer.
        let Ok(mut frame) = buffers.recv() else {
            return;
        };
        let mut size = HEADER + length;
        if frame.len() < size {
            frame.resize(size, 0);
        }
        frame[..HEADER].copy_from_slice(&header);
        if stream.read_exact(&mut frame[HEADER..size]).is_err() {
            return;
        }
        if length == 0 {
            size = answer_empty(&mut frame, HEADER, None);
        }
        if queue.send(Message::Frame(id, frame, size)).is_err() {
            return;
        }
        writer.unpark();
    }
}

fn write_loop(inbox: &Receiver<Message>, on_thread_start: fn(&str)) {
    on_thread_start("writer");
    let mut connections: HashMap<u64, (ClientStream, SyncSender<Vec<u8>>)> = HashMap::new();
    loop {
        loop {
            match inbox.try_recv() {
                Ok(Message::Open(id, stream, back)) => {
                    connections.insert(id, (stream, back));
                }
                Ok(Message::Frame(id, frame, size)) => {
                    if let Some((stream, back)) = connections.get_mut(&id) {
                        if stream.write_all(&frame[..size]).is_err() {
                            connections.remove(&id);
                        } else {
                            // Room for it: it came out of this channel.
                            let _ = back.try_send(frame);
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
