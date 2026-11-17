//! Form C: `tokio` with its `current_thread` runtime: the calling thread runs the runtime, a
//! task accepts, one task per connection reads a whole message and writes it back. The buffer
//! of a connection grows to its largest message, once.

use crate::{Config, Endpoint, HEADER, answer_empty, frame_length};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, UnixListener};

pub fn serve(config: &Config) -> io::Result<()> {
    (config.on_thread_start)("runtime");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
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
        frame.clear();
        frame.extend_from_slice(&header);
        frame.resize(HEADER + length, 0);
        if stream.read_exact(&mut frame[HEADER..]).await.is_err() {
            break;
        }
        if length == 0 {
            answer_empty(&mut frame);
        }
        if stream.write_all(&frame).await.is_err() {
            break;
        }
    }
    active.fetch_sub(1, Ordering::AcqRel);
}
