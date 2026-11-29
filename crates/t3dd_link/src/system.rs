//! What the endpoint asks of the system for a connection (docs/design/commandes.md §3.1.1,
//! §3.9.1): who the peer of a socket of the Unix domain is, and the size of the buffers of a
//! socket. Every call goes through `nix`, a safe interface; nothing here is `unsafe`.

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
            .and_then(|text| text.trim().parse::<u64>().ok())
    };
    BufferCeilings {
        send: read(LINUX_CEILINGS.0),
        receive: read(LINUX_CEILINGS.1),
    }
}

/// The ceilings of the buffers: not read on this system yet (the key of the kernel of the
/// systems of Apple asks a dependency this crate does not take); a size the system refuses is
/// said in the journal and the connection keeps the buffers of the system.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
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

/// Asks the buffers `wanted` of the socket, bounded by `ceilings`; 0 keeps those of the
/// system. A refusal is the caller's to write in the journal; the socket stays usable.
#[cfg(unix)]
pub(crate) fn set_buffers(
    socket: &impl std::os::fd::AsFd,
    wanted: u64,
    ceilings: BufferCeilings,
) -> BuffersSet {
    use nix::sys::socket::{setsockopt, sockopt};

    if wanted == 0 {
        return BuffersSet::Kept;
    }
    let send = bounded(wanted, ceilings.send);
    let receive = bounded(wanted, ceilings.receive);
    let (Ok(send_bytes), Ok(receive_bytes)) = (usize::try_from(send), usize::try_from(receive))
    else {
        return BuffersSet::Refused;
    };
    match (
        setsockopt(socket, sockopt::SndBuf, &send_bytes),
        setsockopt(socket, sockopt::RcvBuf, &receive_bytes),
    ) {
        (Ok(()), Ok(())) => BuffersSet::Asked { send, receive },
        _ => BuffersSet::Refused,
    }
}

/// The buffers of a socket outside the systems of Unix: the interfaces this crate takes there
/// do not set them; those of the system are kept, and the caller says so in the journal.
#[cfg(not(unix))]
pub(crate) fn set_buffers<S>(_socket: &S, wanted: u64, _ceilings: BufferCeilings) -> BuffersSet {
    if wanted == 0 {
        BuffersSet::Kept
    } else {
        BuffersSet::Refused
    }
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
        let (ours, theirs) = UnixStream::pair()?;
        let before = send_size(&ours)?;
        // 0 keeps those of the system.
        assert_eq!(
            set_buffers(&ours, 0, BufferCeilings::default()),
            BuffersSet::Kept
        );
        assert_eq!(send_size(&ours)?, before);
        // A size asked is set (Linux doubles it), bounded by a ceiling read.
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
        // A refusal of the system is said, never a failure: what is not a socket refuses any
        // size, and a socket asked a size keeps working.
        let scratch = crate::private::Scratch::new("buf")?;
        let file = std::fs::File::create(scratch.0.join("not-a-socket"))?;
        assert_eq!(
            set_buffers(&file, wanted, BufferCeilings::default()),
            BuffersSet::Refused
        );
        use std::io::{Read as _, Write as _};
        (&ours).write_all(b"still")?;
        let mut read = [0_u8; 5];
        (&theirs).read_exact(&mut read)?;
        assert_eq!(&read, b"still");
        Ok(())
    }

    #[test]
    fn the_peer_of_our_own_socket_is_us() -> Result<(), Box<dyn std::error::Error>> {
        let (ours, _theirs) = UnixStream::pair()?;
        assert_eq!(peer_user(&ours), Some(our_user()));
        Ok(())
    }
}
