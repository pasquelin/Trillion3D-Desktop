//! Form C: `tokio` with its `current_thread` runtime: the calling thread runs the runtime, a
//! task accepts, one task per connection reads a whole message and writes it back. The buffer
//! of a connection grows to its largest message, once, and never shrinks.
//!
//! `tokio` registers each socket for reading and writing at once: that is its own way, the form
//! as its users write it, and it is left so (form B, written by hand, waits to write only when
//! a write would block).

use crate::{Config, Endpoint, HEADER, answer_empty, frame_length};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, UnixListener};

pub fn serve(config: &Config) -> io::Result<()> {
    (config.on_thread_start)("runtime");
    // The sockets alone: no timer is used, and an enabled one is looked at on every wait.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()?;
    let active = Arc::new(AtomicUsize::new(0));
    let (max_connections, max_frame) = (config.max_connections, config.max_frame_bytes);
    runtime.block_on(async move {
        match &config.endpoint {
            Endpoint::Unix(path) => {
                let listener = UnixListener::bind(path)?;
                // The socket file is ours: its owner is the user a peer must be.
                let own_uid = std::fs::metadata(path)?.uid();
                (config.on_ready)(&config.endpoint);
                loop {
                    let (stream, _) = listener.accept().await?;
                    let ours = stream.peer_cred().is_ok_and(|c| c.uid() == own_uid);
                    if !ours || active.load(Ordering::Acquire) >= max_connections {
                        continue;
                    }
                    active.fetch_add(1, Ordering::AcqRel);
                    tokio::spawn(echo(stream, max_frame, Arc::clone(&active)));
                }
            }
            Endpoint::Tcp(address) => {
                let listener = TcpListener::bind(address).await?;
                (config.on_ready)(&Endpoint::Tcp(listener.local_addr()?));
                loop {
                    let (stream, _) = listener.accept().await?;
                    stream.set_nodelay(true)?;
                    if active.load(Ordering::Acquire) >= max_connections {
                        continue;
                    }
                    active.fetch_add(1, Ordering::AcqRel);
                    tokio::spawn(echo(stream, max_frame, Arc::clone(&active)));
                }
            }
        }
    })
}

async fn echo<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    max_frame: usize,
    active: Arc<AtomicUsize>,
) {
    let mut frame = Vec::new();
    loop {
        let mut header = [0u8; HEADER];
        if stream.read_exact(&mut header).await.is_err() {
            break;
        }
        let length = frame_length(header);
        if length > max_frame {
            break;
        }
        let mut size = HEADER + length;
        if frame.len() < size {
            frame.resize(size, 0);
        }
        frame[..HEADER].copy_from_slice(&header);
        if stream.read_exact(&mut frame[HEADER..size]).await.is_err() {
            break;
        }
        if length == 0 {
            size = answer_empty(&mut frame, HEADER, None);
        }
        if stream.write_all(&frame[..size]).await.is_err() {
            break;
        }
    }
    active.fetch_sub(1, Ordering::AcqRel);
}
