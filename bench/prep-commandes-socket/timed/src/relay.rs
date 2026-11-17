//! The relay of the `t3dd` tool: a second process between the client and the host, under
//! `tokio` `current_thread` as the tool is. For each client it opens one connection to the host;
//! it reads a whole message from the client, writes it to the host, reads the whole answer and
//! writes it back. The buffer of a connection grows to its largest message, once, and never
//! shrinks.

use prep_commandes_echo::{Endpoint, HEADER, announce, frame_length};
use prep_commandes_probe::{Args, set_class};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UnixListener, UnixStream};

pub fn main(args: &Args) -> Result<(), String> {
    set_class(args.text("class")?)?;
    let listen = Endpoint::parse(args.text("listen")?)?;
    let host = Endpoint::parse(args.text("to")?)?;
    // The relay waits on sockets only: the driver of the timers is left off.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .map_err(|e| format!("runtime: {e}"))?;
    runtime
        .block_on(serve(listen, host))
        .map_err(|e| format!("relay: {e}"))
}

async fn serve(listen: Endpoint, host: Endpoint) -> std::io::Result<()> {
    match (&listen, &host) {
        (Endpoint::Unix(path), Endpoint::Unix(to)) => {
            let listener = UnixListener::bind(path)?;
            announce(&listen);
            loop {
                let (client, _) = listener.accept().await?;
                let to = to.clone();
                tokio::spawn(async move {
                    if let Ok(host) = UnixStream::connect(&to).await {
                        relay(client, host).await;
                    }
                });
            }
        }
        (Endpoint::Tcp(address), Endpoint::Tcp(to)) => {
            let listener = TcpListener::bind(address).await?;
            announce(&Endpoint::Tcp(listener.local_addr()?));
            loop {
                let (client, _) = listener.accept().await?;
                client.set_nodelay(true)?;
                let to = *to;
                tokio::spawn(async move {
                    if let Ok(host) = TcpStream::connect(to).await
                        && host.set_nodelay(true).is_ok()
                    {
                        relay(client, host).await;
                    }
                });
            }
        }
        _ => Err(std::io::Error::other(
            "the relay listens and connects on the same transport",
        )),
    }
}

/// Reads a whole message from `from` at the head of `frame`, its header included, `frame`
/// grown when it lacks room; its length, header included, or `None` at the end.
async fn read_frame<S: AsyncRead + Unpin>(from: &mut S, frame: &mut Vec<u8>) -> Option<usize> {
    let mut header = [0u8; HEADER];
    from.read_exact(&mut header).await.ok()?;
    let size = HEADER + frame_length(header);
    if frame.len() < size {
        frame.resize(size, 0);
    }
    frame[..HEADER].copy_from_slice(&header);
    from.read_exact(&mut frame[HEADER..size]).await.ok()?;
    Some(size)
}

async fn relay<C, H>(mut client: C, mut host: H)
where
    C: AsyncRead + AsyncWrite + Unpin,
    H: AsyncRead + AsyncWrite + Unpin,
{
    let mut frame = Vec::new();
    loop {
        let Some(size) = read_frame(&mut client, &mut frame).await else {
            return;
        };
        if host.write_all(&frame[..size]).await.is_err() {
            return;
        }
        let Some(size) = read_frame(&mut host, &mut frame).await else {
            return;
        };
        if client.write_all(&frame[..size]).await.is_err() {
            return;
        }
    }
}
