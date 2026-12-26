//! A box of files asked of the portal of the desktop, by `ashpd` over the connection of this box alone.
//!
//! `ashpd` gives the request, which has a call to close it, only once the person answered. The portal
//! takes a box off the screen as soon as the one that asked it leaves the bus: closing the connection of
//! the box closes the box.

use core::future::poll_fn;
use core::pin::pin;
use core::task::Poll;
use core::time::Duration;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ashpd::desktop::ResponseError;
use ashpd::desktop::file_chooser::{
    FileChooserProxy, FileFilter as ShownFilter, OpenFileOptions, SaveFileOptions, SelectedFiles,
};
use ashpd::{Error, FilePath, PortalError, WindowIdentifier};
use raw_window_handle::{HasDisplayHandle as _, HasWindowHandle as _};
use t3dd_base::ErrorCode;
use t3dd_platform::WindowKeepAlive;
use zbus::Connection;
use zbus::connection::Builder;
use zbus::export::futures_core::Stream as _;
use zbus::fdo::{self, DBusProxy};
use zbus::names::WellKnownName;
use zbus::wire::serialized::Context;
use zbus::wire::{LE, to_bytes};

use super::{Closing, Ended, Shown, shown_filter, whole_path};
use crate::codes;
use crate::drawn::portal::SERVICE;
use crate::file_dialog::{FileDialogKind, FileDialogRequest, FileFilter};
use crate::sleeper::{Sleeper, ended_within};

/// Fixed (format): the first version of the portal that lets a person choose a folder.
const FOLDERS_SINCE: u32 = 3;

/// Whether the bus of the session has a portal, or can start one, each question answered `within`; asks
/// nothing of the portal, and does not start it. A bus that does not say it leaves the portal to be asked.
/// None once `over`, read again after each wake of `sleeper`.
pub(super) fn is_here(
    sleeper: &Sleeper,
    over: impl Fn() -> bool,
    within: Duration,
) -> Option<bool> {
    let connection = match connection(Builder::session(), sleeper, &over, within)? {
        Ok(connection) => connection,
        Err(error) => return Some(refusal_of_bus(&error) == codes::FILE_DIALOG_PORTAL_SILENT),
    };
    let here = async {
        let here = named(&connection).await;
        let _closed = connection.close().await;
        here.unwrap_or(true)
    };
    zbus::block_on(sleeper.unless(over, here))
}

/// Whether a program has the name of the portal on `connection`, or the bus may start one.
async fn named(connection: &Connection) -> fdo::Result<bool> {
    let bus = DBusProxy::new(connection).await?;
    let name = WellKnownName::try_from(SERVICE)?;
    if bus.name_has_owner(name.into()).await? {
        return Ok(true);
    }
    let startable = bus.list_activatable_names().await?;
    Ok(startable.iter().any(|name| name.as_str() == SERVICE))
}

/// The connection to `bus`, made `within`, as each question it asks then is answered; none once `over`,
/// read again after each wake of `sleeper`.
///
/// `zbus` bounds the questions alone: a bus that takes the connection and never speaks would hold it for
/// ever. Polled out of `zbus::block_on`, a connection is read by a thread of `zbus`, one for the process.
pub(super) fn connection(
    bus: Builder<'_>,
    sleeper: &Sleeper,
    over: impl Fn() -> bool,
    within: Duration,
) -> Option<zbus::Result<Connection>> {
    let made = sleeper.unless(over, bus.method_timeout(within).build());
    ended_within(within, made).unwrap_or_else(|| {
        let late = std::io::Error::from(ErrorKind::TimedOut);
        Some(Err(zbus::Error::InputOutput(Arc::new(late))))
    })
}

/// Asks `dialog` of the portal over the window `hold`, each question answered `within`, and waits for
/// the person; none once the box is closed.
pub(super) fn ask(
    dialog: &FileDialogRequest,
    hold: &WindowKeepAlive,
    closing: &Closing,
    within: Duration,
) -> Option<Shown> {
    let closed = || closing.closed();
    let connection = match connection(Builder::session(), &closing.sleeper, closed, within)? {
        Ok(connection) => connection,
        // Without a bus of the session, no desktop to ask.
        Err(error) => {
            let why = refusal_of_bus(&error);
            let silent = why == codes::FILE_DIALOG_PORTAL_SILENT;
            return Some(Err(if silent {
                why
            } else {
                codes::FILE_DIALOG_NO_DESKTOP_BOX
            }));
        }
    };
    zbus::block_on(async {
        // Never given up half way: under Wayland, `ashpd` asks the handle on a short thread of its own,
        // which ends the program when nobody takes its answer.
        let parent = parent_of(hold).await;
        let shown = shown(dialog, parent.as_ref(), &connection);
        let ended = closing.sleeper.unless(closed, shown).await;
        // Closed already, or the bus is gone: the box went with it.
        let _closed = connection.close().await;
        ended
    })
}

/// The window `hold` as the portal names it; none where the desktop cannot say it, and the box is
/// attached to no window.
async fn parent_of(hold: &WindowKeepAlive) -> Option<WindowIdentifier> {
    let window = hold.window_handle().ok()?.as_raw();
    let display = hold.display_handle().ok().map(|display| display.as_raw());
    WindowIdentifier::from_raw_handle(&window, display.as_ref()).await
}

/// Shows `dialog` and waits for its end, or for the end of the portal.
async fn shown(
    dialog: &FileDialogRequest,
    parent: Option<&WindowIdentifier>,
    connection: &Connection,
) -> Shown {
    let of_bus = |error: zbus::Error| refusal_of_bus(&error);
    let of_answer = |error: fdo::Error| refusal_of_bus(&zbus::Error::FDO(Box::new(error)));
    let bus = DBusProxy::new(connection).await.map_err(of_bus)?;
    let name = WellKnownName::try_from(SERVICE).map_err(of_bus)?;
    let here = bus.name_has_owner(name.clone().into()).await;
    if !here.map_err(of_answer)? {
        // The desktop starts its portal at the first question. One that runs is not asked to start: the
        // bus refuses that for a portal it could not start itself.
        bus.start_service_by_name(name.clone(), 0)
            .await
            .map_err(of_answer)?;
    }
    let chooser = FileChooserProxy::with_connection(connection.clone())
        .await
        .map_err(|error| refusal_of(&error))?;
    let mut owners = pin!(chooser.receive_owner_changed().await.map_err(of_bus)?);
    let owner = bus.get_name_owner(name.into()).await.map_err(of_answer)?;
    if dialog.kind == FileDialogKind::Folder && chooser.version() < FOLDERS_SINCE {
        // It would let the person choose a file in its place.
        return Err(codes::FILE_DIALOG_PORTAL_REFUSED);
    }
    let mut chosen = pin!(chosen(&chooser, parent, dialog));
    let ended = poll_fn(|context| {
        if let Poll::Ready(chosen) = chosen.as_mut().poll(context) {
            return Poll::Ready(Some(chosen));
        }
        while let Poll::Ready(change) = owners.as_mut().poll_next(context) {
            if change
                .flatten()
                .is_none_or(|now| now.as_str() != owner.as_str())
            {
                return Poll::Ready(None);
            }
        }
        Poll::Pending
    })
    .await;
    match ended {
        // The portal left with the box.
        None => Ok(Ended::Lost(codes::FILE_DIALOG_PORTAL_ENDED)),
        Some(Ok(files)) => Ok(
            paths_of(files.uris().iter().map(ashpd::Uri::as_str)).map_or(
                Ended::Lost(codes::FILE_DIALOG_PORTAL_REFUSED),
                Ended::Chosen,
            ),
        ),
        Some(Err(Error::Response(ResponseError::Cancelled))) => Ok(Ended::GivenUp),
        // Without an answer, the bus left with the box, which no other way shows again.
        Some(Err(Error::Response(ResponseError::Other) | Error::NoResponse)) => {
            Ok(Ended::Lost(codes::FILE_DIALOG_PORTAL_ENDED))
        }
        Some(Err(error)) => Err(refusal_of(&error)),
    }
}

/// The files the person chooses in the box `dialog` asks of `chooser`.
async fn chosen(
    chooser: &FileChooserProxy,
    parent: Option<&WindowIdentifier>,
    dialog: &FileDialogRequest,
) -> Result<SelectedFiles, Error> {
    let filters = dialog.filters.iter().map(of_portal);
    let folder = dialog.start_dir.as_deref().map(on_the_bus).transpose()?;
    let request = if dialog.kind == FileDialogKind::Save {
        let name = Some(dialog.name.as_str()).filter(|name| !name.is_empty());
        let options = SaveFileOptions::default()
            .set_filters(filters)
            .set_current_folder(folder)
            .set_current_name(name);
        chooser.save_file(parent, &dialog.title, options).await
    } else {
        let options = OpenFileOptions::default()
            .set_filters(filters)
            .set_current_folder(folder)
            .set_multiple(dialog.many)
            .set_directory(dialog.kind == FileDialogKind::Folder);
        chooser.open_file(parent, &dialog.title, options).await
    };
    request?.response()
}

/// `folder` as the bus carries it: its bytes, then a zero. `ashpd` makes such a path of what the bus gives
/// alone.
fn on_the_bus(folder: &Path) -> Result<FilePath, Error> {
    let mut bytes = folder.as_os_str().as_bytes().to_vec();
    bytes.push(0);
    let carried = to_bytes(Context::new(LE, 0), &bytes)?;
    let (folder, _read) = carried.deserialize()?;
    Ok(folder)
}

/// `filter` as the portal shows it.
fn of_portal(filter: &FileFilter) -> ShownFilter {
    let (name, patterns) = shown_filter(filter);
    let empty = ShownFilter::new(&name);
    patterns.iter().fold(empty, |shown, one| shown.glob(one))
}

/// The paths `files` name, whole; none when there is no file, or one is not a path of this machine.
pub(super) fn paths_of<'a>(files: impl Iterator<Item = &'a str>) -> Option<Vec<PathBuf>> {
    let paths = files.map(path_of).collect::<Option<Vec<_>>>()?;
    (!paths.is_empty()).then_some(paths)
}

/// The path the address `file` names (RFC 8089); none for one that is no file of this machine.
fn path_of(file: &str) -> Option<PathBuf> {
    /// Fixed (format): the start of the address of a file, and the name of this machine in one.
    const SCHEME: &str = "file://";
    const THIS_MACHINE: &str = "localhost";
    let place = file.strip_prefix(SCHEME)?;
    let coded = place.strip_prefix(THIS_MACHINE).unwrap_or(place);
    let mut bytes = Vec::with_capacity(coded.len());
    let mut rest = coded.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [rest.next()?, rest.next()?];
        let digits = core::str::from_utf8(&digits).ok()?;
        /// Fixed (format): a byte is written by two digits of base sixteen.
        const BASE: u32 = 16;
        bytes.push(u8::from_str_radix(digits, BASE).ok()?);
    }
    whole_path(bytes)
}

/// Why the portal showed no box, by its name.
fn refusal_of(error: &Error) -> ErrorCode {
    match error {
        Error::PortalNotFound(_) => codes::FILE_DIALOG_NO_DESKTOP_BOX,
        Error::Zbus(error) | Error::Portal(PortalError::ZBus(error)) => refusal_of_bus(error),
        _ => codes::FILE_DIALOG_PORTAL_REFUSED,
    }
}

/// As [`refusal_of`], for a refusal of the bus.
pub(super) fn refusal_of_bus(error: &zbus::Error) -> ErrorCode {
    match error {
        zbus::Error::InputOutput(error) if error.kind() == ErrorKind::TimedOut => {
            codes::FILE_DIALOG_PORTAL_SILENT
        }
        zbus::Error::FDO(error) => match **error {
            fdo::Error::ZBus(ref error) => refusal_of_bus(error),
            fdo::Error::NoReply(_) | fdo::Error::Timeout(_) | fdo::Error::TimedOut(_) => {
                codes::FILE_DIALOG_PORTAL_SILENT
            }
            // Nobody serves the portal, it could not start, or it has no part for the files.
            fdo::Error::ServiceUnknown(_)
            | fdo::Error::NameHasNoOwner(_)
            | fdo::Error::UnknownObject(_)
            | fdo::Error::UnknownInterface(_)
            | fdo::Error::UnknownMethod(_)
            | fdo::Error::SpawnExecFailed(_)
            | fdo::Error::SpawnChildExited(_)
            | fdo::Error::SpawnChildSignaled(_)
            | fdo::Error::SpawnFailed(_)
            | fdo::Error::SpawnServiceNotFound(_) => codes::FILE_DIALOG_NO_DESKTOP_BOX,
            _ => codes::FILE_DIALOG_PORTAL_REFUSED,
        },
        _ => codes::FILE_DIALOG_PORTAL_REFUSED,
    }
}
