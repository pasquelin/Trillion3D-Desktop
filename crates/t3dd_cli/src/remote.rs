//! The host the tool is attached to, through the link (docs/design/commandes.md §3.1, §3.12;
//! amendment 27 point 2; amendment 43 point 9): connections made on demand and kept idle, one per
//! call in flight, so that no lock is held while a call waits for its answer; the catalogue read
//! once per fingerprint and kept on the disk; the bound of the host compared to the tool's.

use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use t3dd_link::{
    ClientCall, ClientIdentity, HostAnnouncement, LinkClient, LinkError, SessionToken,
};

/// Fixed (format): the command that gives the catalogue of a host, by its name in the catalogue
/// (§9.1).
const COMMAND_GET_CATALOG: &str = "command.get_catalog";
/// Fixed (format): the arguments of `command.get_catalog` that ask only the fingerprint.
const FINGERPRINT_ONLY: &str = r#"{"format":"index","fingerprint_only":true}"#;
/// Fixed (format): the arguments of `command.get_catalog` that ask the whole catalogue.
const FULL_CATALOG: &str = r#"{"format":"full"}"#;
/// Fixed (format): the start of the name of a catalogue kept on the disk, followed by its
/// fingerprint.
const CACHED_PREFIX: &str = "catalog-";
/// Fixed (format): the end of the name of a catalogue kept on the disk.
const CACHED_SUFFIX: &str = ".json";

/// A host reached through the link.
pub struct RemoteHost {
    announcement: HostAnnouncement,
    token: SessionToken,
    identity: ClientIdentity,
    /// How long a call waits for its answer.
    timeout: Duration,
    /// The connections not in use: a call takes one, or makes one, and gives it back.
    idle: Mutex<Vec<LinkClient>>,
    /// The generation of the catalogue of the host, as its last welcome said it.
    generation: AtomicU64,
}

impl std::fmt::Debug for RemoteHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteHost")
            .field("pid", &self.announcement.pid)
            .field("generation", &self.generation.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

impl RemoteHost {
    /// Reaches the host of `announcement` as `identity`: its token read, a first connection made
    /// and kept, which proves the host answers. A call waits `timeout` for its answer.
    ///
    /// # Errors
    ///
    /// The token cannot be read, or the host does not welcome the tool.
    pub fn attach(
        announcement: HostAnnouncement,
        identity: ClientIdentity,
        timeout: Duration,
    ) -> Result<Self, LinkError> {
        let token = announcement.read_token()?;
        let first = LinkClient::attach_as(&announcement, &token, &identity)?;
        let generation = AtomicU64::new(first.generation());
        Ok(Self {
            announcement,
            token,
            identity,
            timeout,
            idle: Mutex::new(vec![first]),
            generation,
        })
    }

    /// What the host announced.
    pub fn announcement(&self) -> &HostAnnouncement {
        &self.announcement
    }

    /// The generation of the catalogue of the host, as its last welcome said it.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// The longest message the host reads (`link.max_message_bytes`).
    pub fn max_message_bytes(&self) -> u64 {
        self.announcement.max_message_bytes
    }

    /// One call, alone on a connection: the envelope `t3dd.result.v1` it answers, as JSON. A
    /// connection that broke is not given back; one whose read ran out is not either, since its
    /// answer would come to the next call.
    ///
    /// # Errors
    ///
    /// What the link says: the host not reached, the link broken (`Interrupted`), no answer in
    /// time (`TimedOut`), a call too long for the host (`TooLarge`, nothing sent).
    pub fn call(&self, call: &ClientCall<'_>) -> Result<Vec<u8>, LinkError> {
        let taken = self
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let mut client = match taken {
            Some(client) => client,
            None => {
                let client =
                    LinkClient::attach_as(&self.announcement, &self.token, &self.identity)?;
                self.generation
                    .fetch_max(client.generation(), Ordering::AcqRel);
                client
            }
        };
        client.set_read_timeout(Some(self.timeout))?;
        let answered = client.call(call);
        match &answered {
            Ok(_) | Err(LinkError::TooLarge { .. } | LinkError::Refused { .. }) => self
                .idle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(client),
            Err(_) => {}
        }
        answered.map(|envelope| envelope.bytes().to_vec())
    }

    /// The whole catalogue of the host, `t3dd.catalog.v1`, as JSON: read from `cache` when a
    /// catalogue of the same fingerprint is kept there, else asked of the host and kept.
    ///
    /// # Errors
    ///
    /// The host does not answer, or its answer holds no catalogue.
    pub fn catalog(&self, cache: Option<&Path>) -> Result<Vec<u8>, LinkError> {
        let fingerprint = catalog_field(
            &self.call(&ClientCall::new(COMMAND_GET_CATALOG, FINGERPRINT_ONLY))?,
            "fingerprint",
        )?;
        let kept = cache.map(|dir| kept_catalog(dir, &fingerprint));
        if let Some(Ok(bytes)) = kept.as_ref().map(std::fs::read) {
            return Ok(bytes);
        }
        let catalog = catalog_field(
            &self.call(&ClientCall::new(COMMAND_GET_CATALOG, FULL_CATALOG))?,
            "catalog",
        )?
        .into_bytes();
        if let Some(path) = kept {
            // A catalogue not kept is read again next time: never an error of the call.
            let _kept = keep(&path, &catalog);
        }
        Ok(catalog)
    }
}

/// The path of the catalogue of `fingerprint` kept in `dir`.
fn kept_catalog(dir: &Path, fingerprint: &str) -> PathBuf {
    dir.join(format!("{CACHED_PREFIX}{fingerprint}{CACHED_SUFFIX}"))
}

/// Writes `bytes` at `path`, its folder made, by a file beside it renamed over it: a reader never
/// sees half a catalogue.
fn keep(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(".{}", std::process::id()));
    let beside = PathBuf::from(beside);
    std::fs::write(&beside, bytes)?;
    std::fs::rename(&beside, path)
}

/// The text field `field` of the result of an envelope of `command.get_catalog`; a malformed
/// message when the envelope failed or holds none.
fn catalog_field(envelope: &[u8], field: &'static str) -> Result<String, LinkError> {
    let read = t3dd_command::WrittenEnvelope::read(envelope).ok_or(LinkError::Malformed {
        why: "the answer of command.get_catalog is not an envelope",
    })?;
    read.result_text(field)
        .map(str::to_owned)
        .ok_or(LinkError::Malformed {
            why: "the answer of command.get_catalog holds no catalogue",
        })
}

/// The name of the command a call reaches: the one `command.call` names in its arguments, or
/// its own name.
pub(crate) fn called_name<'a>(name: &'a str, args: &str) -> Cow<'a, str> {
    if name != t3dd_command::CALL_BY_NAME {
        return Cow::Borrowed(name);
    }
    serde_json::from_str::<serde_json::Value>(args)
        .ok()
        .and_then(|value| {
            value
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .map_or(Cow::Borrowed(name), Cow::Owned)
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::TestFolder;

    use super::*;

    #[test]
    fn a_catalogue_is_kept_by_its_fingerprint() -> io::Result<()> {
        let folder = TestFolder::new("cli-catalogue");
        let path = kept_catalog(folder.path(), "abc");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("catalog-abc.json")
        );
        keep(&path, b"{}")?;
        assert_eq!(std::fs::read(&path)?, b"{}");
        Ok(())
    }

    #[test]
    fn a_call_by_name_reaches_the_command_it_names() {
        assert_eq!(called_name("session.info", "{}"), "session.info");
        assert_eq!(
            called_name("command.call", r#"{"name":"host.list","args":{}}"#),
            "host.list"
        );
        assert_eq!(called_name("command.call", "not json"), "command.call");
    }
}
