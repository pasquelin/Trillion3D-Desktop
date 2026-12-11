//! What the endpoint asks of the system for a connection (docs/design/commandes.md §3.1.1,
//! §3.9.1): who the peer of a socket of the Unix domain is, and the size of the buffers of a
//! socket. Every call goes through a safe interface — `nix` on the systems of Unix, `socket2`
//! on Windows —; nothing here is `unsafe`.

/// The user of the peer of a socket of the Unix domain, as the system says it; `None` when the
/// system cannot say, which refuses the peer.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
))]
pub(crate) fn peer_user(socket: &impl std::os::fd::AsFd) -> Option<u32> {
    nix::unistd::getpeereid(socket)
        .ok()
        .map(|(uid, _gid)| uid.as_raw())
}

/// The user of the peer of a socket of the Unix domain, as the system says it (`SO_PEERCRED`).
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn peer_user(socket: &impl std::os::fd::AsFd) -> Option<u32> {
    nix::sys::socket::getsockopt(socket, nix::sys::socket::sockopt::PeerCredentials)
        .ok()
        .map(|credentials| credentials.uid())
}

/// The user of the peer: no system of Unix outside those above says it through `nix`; the peer
/// is refused.
#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly",
        target_os = "linux",
        target_os = "android"
    ))
))]
pub(crate) fn peer_user(_socket: &impl std::os::fd::AsFd) -> Option<u32> {
    None
}

/// The user this process runs as.
#[cfg(unix)]
pub(crate) fn our_user() -> u32 {
    nix::unistd::geteuid().as_raw()
}

/// The most the system allows for the buffers of a socket, sending and receiving, read once
/// when the endpoint opens; `None` when it is not read on this system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct BufferCeilings {
    /// For sending.
    pub(crate) send: Option<u64>,
    /// For receiving.
    pub(crate) receive: Option<u64>,
}

/// A whole number the system writes as text, as `/proc` and the kernel keys give it.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
fn whole_number(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Fixed (standard): where Linux says the most a socket may ask for sending, and for receiving
/// (`socket(7)`).
#[cfg(any(target_os = "linux", target_os = "android"))]
const LINUX_CEILINGS: (&str, &str) = ("/proc/sys/net/core/wmem_max", "/proc/sys/net/core/rmem_max");

/// The ceilings of the buffers, read from the system: `net.core.wmem_max` and `rmem_max`.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn buffer_ceilings() -> BufferCeilings {
    let read = |path: &str| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| whole_number(&text))
    };
    BufferCeilings {
        send: read(LINUX_CEILINGS.0),
        receive: read(LINUX_CEILINGS.1),
    }
}

/// Fixed (standard): the key of the kernel of the systems of Apple that says the most a socket
/// may ask, for sending and for receiving alike.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
const APPLE_CEILING_KEY: &str = "kern.ipc.maxsockbuf";

/// The ceilings of the buffers, read from the key of the kernel `kern.ipc.maxsockbuf`.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub(crate) fn buffer_ceilings() -> BufferCeilings {
    use sysctl::Sysctl as _;

    let most = sysctl::Ctl::new(APPLE_CEILING_KEY)
        .and_then(|key| key.value_string())
        .ok()
        .and_then(|text| whole_number(&text));
    BufferCeilings {
        send: most,
        receive: most,
    }
}

/// The ceilings of the buffers: none published on this system; a size asked is asked as set,
/// and a size the system refuses is said in the journal while the connection keeps its own.
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
)))]
pub(crate) fn buffer_ceilings() -> BufferCeilings {
    BufferCeilings::default()
}

/// What became of the buffers asked for a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuffersSet {
    /// None asked: those of the system kept.
    Kept,
    /// Asked, bounded by the ceilings: these sizes.
    Asked {
        /// For sending.
        send: u64,
        /// For receiving.
        receive: u64,
    },
    /// The system refused one: the buffers it holds are kept.
    Refused,
}

/// The size to ask: `wanted`, bounded by `ceiling` when one was read.
fn bounded(wanted: u64, ceiling: Option<u64>) -> u64 {
    ceiling.map_or(wanted, |ceiling| wanted.min(ceiling))
}

/// Asks the buffers `wanted`, bounded by `ceilings`, through `ask` (the size for sending, the
/// size for receiving; whether the system took both); 0 asks nothing and keeps those of the
/// system. `Refused` is said only when the system was asked and refused.
fn ask_buffers(
    wanted: u64,
    ceilings: BufferCeilings,
    ask: impl FnOnce(usize, usize) -> bool,
) -> BuffersSet {
    if wanted == 0 {
        return BuffersSet::Kept;
    }
    let send = bounded(wanted, ceilings.send);
    let receive = bounded(wanted, ceilings.receive);
    // Never past the most the setting admits, far under what `usize` and the integer of the
    // system say.
    let bytes = |size: u64| usize::try_from(size).unwrap_or(usize::MAX);
    if ask(bytes(send), bytes(receive)) {
        BuffersSet::Asked { send, receive }
    } else {
        BuffersSet::Refused
    }
}

/// Asks the buffers `wanted` of the socket, bounded by `ceilings`; 0 keeps those of the
/// system. A refusal is the caller's to write in the journal; the socket stays usable.
#[cfg(unix)]
pub(crate) fn set_buffers(
    socket: &impl std::os::fd::AsFd,
    wanted: u64,
    ceilings: BufferCeilings,
) -> BuffersSet {
    use nix::sys::socket::{setsockopt, sockopt};

    ask_buffers(wanted, ceilings, |send, receive| {
        // Both asked, whatever the system said of the first.
        let sent = setsockopt(socket, sockopt::SndBuf, &send).is_ok();
        let received = setsockopt(socket, sockopt::RcvBuf, &receive).is_ok();
        sent && received
    })
}

/// Asks the buffers `wanted` of the socket, bounded by `ceilings`; 0 keeps those of the
/// system. A refusal is the caller's to write in the journal; the socket stays usable.
#[cfg(windows)]
pub(crate) fn set_buffers(
    socket: &impl std::os::windows::io::AsSocket,
    wanted: u64,
    ceilings: BufferCeilings,
) -> BuffersSet {
    let socket = socket2::SockRef::from(socket);
    ask_buffers(wanted, ceilings, |send, receive| {
        // Both asked, whatever the system said of the first.
        let sent = socket.set_send_buffer_size(send).is_ok();
        let received = socket.set_recv_buffer_size(receive).is_ok();
        sent && received
    })
}

/// The buffer of sending the system holds for the socket, when it says.
#[cfg(unix)]
pub(crate) fn send_buffer_bytes(socket: &impl std::os::fd::AsFd) -> Option<u64> {
    use nix::sys::socket::{getsockopt, sockopt};

    getsockopt(socket, sockopt::SndBuf)
        .ok()
        .and_then(|size| u64::try_from(size).ok())
}

/// The buffer of sending the system holds for the socket, when it says.
#[cfg(windows)]
pub(crate) fn send_buffer_bytes(socket: &impl std::os::windows::io::AsSocket) -> Option<u64> {
    socket2::SockRef::from(socket)
        .send_buffer_size()
        .ok()
        .and_then(|size| u64::try_from(size).ok())
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::net::UnixStream;

    use nix::sys::socket::{getsockopt, sockopt};

    use super::*;

    /// The size of the buffer of sending the system holds for `socket`.
    fn send_size(socket: &UnixStream) -> Result<u64, Box<dyn std::error::Error>> {
        Ok(u64::try_from(getsockopt(socket, sockopt::SndBuf)?)?)
    }

    #[test]
    fn socket_buffers_follow_setting() -> Result<(), Box<dyn std::error::Error>> {
        use std::io::{Read as _, Write as _};

        let (ours, theirs) = UnixStream::pair()?;
        let before = send_size(&ours)?;
        // A size asked is set (Linux doubles it), bounded by a ceiling.
        let wanted = before * 4;
        let ceilings = BufferCeilings {
            send: Some(before * 2),
            receive: None,
        };
        assert_eq!(
            set_buffers(&ours, wanted, ceilings),
            BuffersSet::Asked {
                send: before * 2,
                receive: wanted
            }
        );
        let set = send_size(&ours)?;
        assert!(set >= before * 2, "{set} after asking {}", before * 2);
        // The ceiling is read from the system where it publishes one, and bounds what is asked:
        // under Linux and Android, where `/proc` lets it be read (Android keeps it from an
        // application; then the size is asked as set).
        let read = buffer_ceilings();
        let published = if cfg!(any(target_os = "linux", target_os = "android")) {
            linux_ceilings_readable()
        } else {
            cfg!(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "tvos",
                target_os = "visionos"
            ))
        };
        if published {
            let (Some(send), Some(receive)) = (read.send, read.receive) else {
                return Err(format!("no ceiling read: {read:?}").into());
            };
            let past = send.max(receive).saturating_add(1);
            assert_eq!(
                set_buffers(&ours, past, read),
                BuffersSet::Asked { send, receive }
            );
        }
        // A socket asked a size keeps working.
        (&ours).write_all(b"still")?;
        let mut got = [0_u8; 5];
        (&theirs).read_exact(&mut got)?;
        assert_eq!(&got, b"still");
        Ok(())
    }

    /// Whether `/proc` lets the ceilings of Linux be read here.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn linux_ceilings_readable() -> bool {
        std::fs::read_to_string(LINUX_CEILINGS.0).is_ok()
            && std::fs::read_to_string(LINUX_CEILINGS.1).is_ok()
    }

    /// No ceiling of Linux on this system.
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    fn linux_ceilings_readable() -> bool {
        false
    }

    #[test]
    fn a_buffer_never_asked_is_never_said_refused() -> Result<(), Box<dyn std::error::Error>> {
        // What is not a socket refuses any size asked of it: a refusal says the system was
        // asked, and 0 asks nothing.
        let scratch = t3dd_base::test_support::TestFolder::new("tl-never");
        let file = std::fs::File::create(scratch.path().join("not-a-socket"))?;
        assert_eq!(
            set_buffers(&file, 0, BufferCeilings::default()),
            BuffersSet::Kept
        );
        assert_eq!(
            set_buffers(&file, crate::SOCKET_BUFFER_LEAST, BufferCeilings::default()),
            BuffersSet::Refused
        );
        Ok(())
    }

    #[test]
    fn the_peer_of_our_own_socket_is_us() -> Result<(), Box<dyn std::error::Error>> {
        let (ours, _theirs) = UnixStream::pair()?;
        assert_eq!(peer_user(&ours), Some(our_user()));
        Ok(())
    }
}
