//! The standard streams of the tool, kept from the programs it launches, under Windows
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §10).
//!
//! Windows gives a program launched every handle its launcher may pass on, whatever streams the
//! launcher chose for it. A host outlives the tool: it would keep the pipe the output of the tool
//! goes to, and whoever reads that pipe would wait for the end of the host. The streams are
//! therefore replaced by copies that are not passed on. A stream given to a program on purpose
//! still reaches it: the standard library makes a copy to pass on as it launches.

use std::io;
use std::net::{Ipv4Addr, UdpSocket};
use std::os::windows::io::{AsHandle, AsRawHandle, IntoRawHandle};

use filedescriptor::{FileDescriptor, StdioDescriptor};

/// Replaces each standard stream of the tool by a copy that no program launched receives, then
/// closes the streams it was started with. Called first of all: no other thread reads or writes a
/// stream while it is replaced.
///
/// A stream that cannot be copied is left as it is: the tool still answers.
///
/// # Errors
///
/// A stream was copied but could not be replaced: it is closed, and the tool cannot go on.
pub(crate) fn keep_from_launched_programs() -> filedescriptor::Result<()> {
    // `filedescriptor` asks the sockets of the system whether an original is a socket, to close it
    // the right way. The standard library starts them with its first socket: before that, the
    // question fails, a pipe it cannot tell is taken for a socket, and stays open.
    let _sockets_started = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0));
    let mut originals = Vec::new();
    for (stream, copy) in [
        (
            StdioDescriptor::Stdin,
            io::stdin().as_handle().try_clone_to_owned(),
        ),
        (
            StdioDescriptor::Stdout,
            io::stdout().as_handle().try_clone_to_owned(),
        ),
        (
            StdioDescriptor::Stderr,
            io::stderr().as_handle().try_clone_to_owned(),
        ),
    ] {
        // Copied here first: `redirect_stdio` closes the original when its own copy fails.
        if let Ok(copy) = copy {
            originals.push(FileDescriptor::redirect_stdio(&copy, stream)?);
        }
    }
    // Every stream is replaced before any original is closed: two streams may be one handle, which
    // is closed once.
    while let Some(original) = originals.pop() {
        if originals
            .iter()
            .any(|other| other.as_raw_handle() == original.as_raw_handle())
        {
            let _closed_by_the_other = original.into_raw_handle();
        }
    }
    Ok(())
}
