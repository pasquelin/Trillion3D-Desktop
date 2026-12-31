//! The host the tool is attached to, through the link (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md §3.1, §3.12;
//! docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2): connections made on demand and kept idle, one per
//! call in flight, so that no lock is held while a call waits for its answer; the catalogue read
//! once per fingerprint and kept on the disk; the bound of the host compared to the tool's. When
//! the tool stops, every call in flight is cut ([`RemoteHost::cut`]): none waits for its answer
//! past the stop. A process that opened its entry point again (an editor whose project changed) is
//! reached again by itself.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_command::persist::{
    FileWrite, StorageBackend, StorageCalls, StoragePath, StorageRoot, put_by_temporary,
};
use t3dd_command::{Grants, NativeFiles, StorageError};
use t3dd_link::{
    ClientCall, ClientIdentity, HostAnnouncement, LinkClient, LinkCutter, LinkError, SessionToken,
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
/// Fixed (format): the end of the name of a catalogue kept on the disk: a file of JSON.
const CACHED_SUFFIX: &str = t3dd_base::JSON_EXTENSION;

/// A host reached through the link.
pub(crate) struct RemoteHost {
    /// Where it is reached today: replaced when its process opened its entry point again.
    reach: Mutex<Arc<Reach>>,
    /// How long a call waits for its answer.
    timeout: Duration,
    /// The connections not in use, each with what cuts it, made once with it: a call takes one,
    /// or makes one, and gives it back.
    idle: Mutex<Vec<(LinkClient, LinkCutter)>>,
    /// The generation of the catalogue of the host, as its last welcome said it.
    generation: AtomicU64,
    /// How long a call may wait for the person in front of the host, as a welcome said it last
    /// ([`LinkClient::person_wait`]).
    person_wait: Mutex<Option<Duration>>,
    /// The calls in flight.
    in_flight: Mutex<Vec<InFlight>>,
    /// The number of the next call.
    next_call: AtomicU64,
    /// Cut: every call in flight was cut, every call after is refused `Interrupted`.
    cut: AtomicBool,
}

/// An entry point of the host: what it announced, its token, and as whom the tool greets it.
struct Reach {
    announcement: HostAnnouncement,
    token: SessionToken,
    identity: ClientIdentity,
    /// The generations of the catalogue the entry points before it had reached: one opened after
    /// counts from nothing again, and the generation the tool reads never goes back.
    before: u64,
}

impl Reach {
    /// A connection welcomed here, and what cuts it.
    fn connected(&self) -> Result<(LinkClient, LinkCutter), LinkError> {
        let client = LinkClient::attach_as(&self.announcement, &self.token, &self.identity)?;
        let cutter = client.cutter()?;
        Ok((client, cutter))
    }

    /// The generation of the catalogue the welcome of `client` said.
    fn generation(&self, client: &LinkClient) -> u64 {
        self.before.saturating_add(client.generation())
    }
}

/// A call in flight.
struct InFlight {
    /// The number it took.
    number: u64,
    /// Where the flag of its cancellation is, which tells it from any other; none for a call
    /// nobody cancels.
    caller: Option<usize>,
    /// What cuts it, or gives it up.
    cutter: LinkCutter,
    /// Its number on its connection, once it is sent whole.
    sent: Option<u64>,
}

impl InFlight {
    /// Tells the host that its client gave the call `id` up; a connection that takes nothing is cut.
    fn give_up(&mut self, id: u64) {
        if self.cutter.give_up(id).is_err() {
            self.cutter.cut();
        }
    }
}

/// Where the flag `cancelled` is.
fn place_of(cancelled: &AtomicBool) -> usize {
    std::ptr::from_ref(cancelled).addr()
}

/// Whether the client of a call gave it up by its flag `cancelled`.
fn given_up(cancelled: Option<&AtomicBool>) -> bool {
    cancelled.is_some_and(|flag| flag.load(Ordering::Acquire))
}

/// Whether a connection serves another call after one that ended by `answered`. One refused once
/// given up (`given_up`) does not: a host of before the message that gives a call up refuses that
/// message and asks the person still; it forgets her question with the connection.
fn is_whole<T>(answered: &Result<T, LinkError>, given_up: bool) -> bool {
    match answered {
        Ok(_) | Err(LinkError::TooLarge { .. }) => true,
        Err(LinkError::Refused { .. }) => !given_up,
        Err(_) => false,
    }
}

/// What the process of `known` announces now: another entry point, or the same; none once it
/// announces nothing.
pub(crate) fn announced_now(known: &HostAnnouncement) -> Option<HostAnnouncement> {
    let folder = known.token_file.parent()?;
    let file = folder.join(t3dd_link::announcement_file_name(known.pid));
    HostAnnouncement::read(&file).ok()
}

impl std::fmt::Debug for RemoteHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteHost")
            .field("pid", &self.announcement().pid)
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
    pub(crate) fn attach(
        announcement: HostAnnouncement,
        identity: ClientIdentity,
        timeout: Duration,
    ) -> Result<Self, LinkError> {
        let token = announcement.read_token()?;
        let reach = Reach {
            announcement,
            token,
            identity,
            before: 0,
        };
        let (first, first_cutter) = reach.connected()?;
        let generation = AtomicU64::new(reach.generation(&first));
        let person_wait = Mutex::new(first.person_wait());
        Ok(Self {
            reach: Mutex::new(Arc::new(reach)),
            timeout,
            idle: Mutex::new(vec![(first, first_cutter)]),
            generation,
            person_wait,
            in_flight: Mutex::new(Vec::new()),
            next_call: AtomicU64::new(0),
            cut: AtomicBool::new(false),
        })
    }

    /// Cuts every call in flight, and every call after: each ends `Interrupted` at once, none
    /// waits for its answer. What the tool does when it stops.
    pub(crate) fn cut(&self) {
        self.cut.store(true, Ordering::Release);
        // Cut once the lock is given back.
        let in_flight = std::mem::take(&mut *self.in_flight.locked());
        for call in in_flight {
            call.cutter.cut();
        }
        self.idle.locked().clear();
    }

    /// Gives up the call whose flag is `cancelled`, if it is in flight: the host forgets what that
    /// call still asks a person, so that nothing is done for a client that gave it up. A call she
    /// accepted already is not cut: its answer names its job, which its client cancels.
    pub(crate) fn cancel(&self, cancelled: &AtomicBool) {
        let caller = Some(place_of(cancelled));
        let mut in_flight = self.in_flight.locked();
        // One not sent whole yet is given up as it is ([`Self::sent`]): its flag says so already.
        if let Some(call) = in_flight.iter_mut().find(|call| call.caller == caller)
            && let Some(id) = call.sent
        {
            call.give_up(id);
        }
    }

    /// The call `number` is sent whole, under the number `id` of its connection: given up at once
    /// when `cancelled` was raised meanwhile.
    fn sent(&self, number: u64, id: u64, cancelled: Option<&AtomicBool>) {
        let mut in_flight = self.in_flight.locked();
        if let Some(call) = in_flight.iter_mut().find(|call| call.number == number) {
            call.sent = Some(id);
            if given_up(cancelled) {
                call.give_up(id);
            }
        }
    }

    /// The host holds the tool to `scopes` from the next call on: those of the surface, which a
    /// setting may have changed since the connections in hand were made, or those of a terminal,
    /// which says none before a call that may wait for a person.
    pub(crate) fn hold_to(&self, scopes: Grants) {
        // In the order a connection is given back: none made before is in hand after.
        let mut idle = self.idle.locked();
        let mut reach = self.reach.locked();
        if reach.identity.scopes == Some(scopes) {
            return;
        }
        let identity = ClientIdentity {
            scopes: Some(scopes),
            ..reach.identity.clone()
        };
        *reach = Arc::new(Reach {
            announcement: reach.announcement.clone(),
            token: reach.token.clone(),
            identity,
            before: reach.before,
        });
        idle.clear();
    }

    /// Where the host is reached today.
    fn reach(&self) -> Arc<Reach> {
        Arc::clone(&self.reach.locked())
    }

    /// What the host announced last.
    pub(crate) fn announcement(&self) -> HostAnnouncement {
        self.reach().announcement.clone()
    }

    /// Whether the tool stopped its calls ([`Self::cut`]).
    pub(crate) fn is_cut(&self) -> bool {
        self.cut.load(Ordering::Acquire)
    }

    /// A connection made now, and where. Refused where the host was reached last, its process may
    /// have opened its entry point again, under the same name with another token: its announcement
    /// is read again, once, and the connections made before are let go of.
    ///
    /// # Errors
    ///
    /// The host is reached neither where it was nor where it announces itself now: the first
    /// refusal.
    fn connected(&self) -> Result<(Arc<Reach>, LinkClient, LinkCutter), LinkError> {
        let known = self.reach();
        let refused = match known.connected() {
            Ok((client, cutter)) => {
                self.welcomed(&known, &client);
                return Ok((known, client, cutter));
            }
            Err(refused) => refused,
        };
        let Some((reach, (client, cutter))) = self.announced_again(&known) else {
            return Err(refused);
        };
        let reach = Arc::new(reach);
        *self.reach.locked() = Arc::clone(&reach);
        self.idle.locked().clear();
        *self.person_wait.locked() = client.person_wait();
        self.welcomed(&reach, &client);
        Ok((reach, client, cutter))
    }

    /// Where the process of `known` announces itself now, and a connection made there.
    fn announced_again(&self, known: &Reach) -> Option<(Reach, (LinkClient, LinkCutter))> {
        let announcement = announced_now(&known.announcement)?;
        let token = announcement.read_token().ok()?;
        let reach = Reach {
            announcement,
            token,
            identity: known.identity.clone(),
            before: self.generation().saturating_add(1),
        };
        let connected = reach.connected().ok()?;
        Some((reach, connected))
    }

    /// The generation of the catalogue of the host, as its last welcome said it.
    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// The longest message the host reads (`link.max_message_bytes`).
    pub(crate) fn max_message_bytes(&self) -> u64 {
        self.reach().announcement.max_message_bytes
    }

    /// How long a call may wait for the person in front of the host; `None` when the host asks no
    /// person, or does not hold the tool to its scopes.
    pub(crate) fn person_wait(&self) -> Option<Duration> {
        *self.person_wait.locked()
    }

    /// [`Self::person_wait`], asked again of a host that showed its requests to nobody: an editor
    /// may be reached before its window is open. Once it shows them, the connections made before are
    /// let go of; until then they are kept, since what they asked waits there for her token.
    pub(crate) fn person_wait_now(&self) -> Option<Duration> {
        if let Some(wait) = self.person_wait() {
            return Some(wait);
        }
        let (_, fresh, cutter) = self.connected().ok()?;
        let wait = fresh.person_wait();
        let mut idle = self.idle.locked();
        if wait.is_some() {
            idle.clear();
        }
        if idle.is_empty() && !self.cut.load(Ordering::Acquire) {
            idle.push((fresh, cutter));
        }
        wait
    }

    /// Keeps what the welcome of `client`, made at `reach`, said of the host.
    fn welcomed(&self, reach: &Reach, client: &LinkClient) {
        self.generation
            .fetch_max(reach.generation(client), Ordering::AcqRel);
        if let Some(wait) = client.person_wait() {
            *self.person_wait.locked() = Some(wait);
        }
    }

    /// How long a call waits for its answer.
    pub(crate) fn timeout(&self) -> Duration {
        self.timeout
    }

    /// [`Self::call_waiting`], nothing waited for but the answer.
    pub(crate) fn call(&self, call: &ClientCall<'_>) -> Result<Vec<u8>, LinkError> {
        self.call_waiting(call, Duration::ZERO, None)
    }

    /// One call, alone on a connection: the envelope `t3dd.result.v1` it answers, as JSON. A
    /// connection that broke is not given back; one whose read ran out is not either, since its
    /// answer would come to the next call. `more` is what the host itself may wait before it
    /// answers (the end of a job), past the time an answer takes. The time a person may take is
    /// added once the host says that a request is in front of her, never before: a host that is
    /// stuck fails the call in the time of any other. `cancelled` is the flag its client gives it up
    /// by ([`Self::cancel`]), if it has one.
    ///
    /// # Errors
    ///
    /// What the link says: the host not reached, the link broken (`Interrupted`), no answer in
    /// time (`TimedOut`), a call too long for the host (`TooLarge`, nothing sent).
    pub(crate) fn call_waiting(
        &self,
        call: &ClientCall<'_>,
        more: Duration,
        cancelled: Option<&AtomicBool>,
    ) -> Result<Vec<u8>, LinkError> {
        if self.cut.load(Ordering::Acquire) {
            return Err(LinkError::Interrupted);
        }
        let reach = self.reach();
        let taken = self.idle.locked().pop();
        let (reach, mut client, cutter) = match taken {
            Some((client, cutter)) => (reach, client, cutter),
            None => self.connected()?,
        };
        // Known before it waits: a cut that comes while it waits ends it; one that came before
        // it was known is seen just after.
        let number = self.next_call.fetch_add(1, Ordering::Relaxed);
        self.in_flight.locked().push(InFlight {
            number,
            caller: cancelled.map(place_of),
            cutter,
            sent: None,
        });
        if given_up(cancelled) || self.cut.load(Ordering::Acquire) {
            let _cut = self.forget(number);
            return Err(LinkError::Interrupted);
        }
        let within = self.timeout.saturating_add(more);
        let answered = client
            .send(call)
            .inspect(|id| self.sent(number, *id, cancelled))
            .and_then(|id| client.answer_within(id, within));
        // Taken by a cut already: the connection is cut, never given back.
        let cutter = self.forget(number);
        if let Some(cutter) = cutter.filter(|_| is_whole(&answered, given_up(cancelled))) {
            // The mark read under the lock of the idle connections: a cut that comes after
            // empties them once this one is in.
            let mut idle = self.idle.locked();
            // One welcomed before the host showed its requests to a person would never wait for her.
            let outdated = client.person_wait().is_none() && self.person_wait().is_some();
            // Nor would one made at an entry point closed since reach the host.
            let elsewhere = !Arc::ptr_eq(&reach, &self.reach.locked());
            if !outdated && !elsewhere && !self.cut.load(Ordering::Acquire) {
                idle.push((client, cutter));
            }
        }
        answered.map(|envelope| envelope.bytes().to_vec())
    }

    /// The answer of the person at the terminal of the tool to the request `token` of the host, by a
    /// connection of its own that says no scopes: hers alone may answer, that of a call may not.
    ///
    /// # Errors
    ///
    /// The host is not reached, or gives no answer in time.
    pub(crate) fn settle(&self, approved: bool, token: &str) -> Result<Vec<u8>, LinkError> {
        if self.is_cut() {
            return Err(LinkError::Interrupted);
        }
        let known = self.reach();
        let person = ClientIdentity {
            scopes: None,
            ..known.identity.clone()
        };
        let mut client = LinkClient::attach_as(&known.announcement, &known.token, &person)?;
        client.set_read_timeout(Some(self.timeout))?;
        let (name, args) = crate::local_gate::decision(approved, token);
        let answer = client.call(&ClientCall::new(name, &args))?;
        Ok(answer.bytes().to_vec())
    }

    /// The call `number` is no longer in flight: what cuts its connection, unless a cut took it.
    fn forget(&self, number: u64) -> Option<LinkCutter> {
        let mut in_flight = self.in_flight.locked();
        let at = in_flight.iter().position(|call| call.number == number)?;
        Some(in_flight.swap_remove(at).cutter)
    }

    /// The whole catalogue of the host, `t3dd.catalog.v1`, as JSON: read from `cache` when a
    /// catalogue of the same fingerprint is kept there, else asked of the host and kept.
    ///
    /// # Errors
    ///
    /// The host does not answer, or its answer holds no catalogue.
    pub(crate) fn catalog(&self, cache: Option<&Path>) -> Result<Vec<u8>, LinkError> {
        let fingerprint = catalog_field(
            &self.call(&ClientCall::new(COMMAND_GET_CATALOG, FINGERPRINT_ONLY))?,
            "fingerprint",
        )?;
        // A fingerprint is a name of a file of the folder: one that is not hexadecimal is never
        // kept nor read there.
        let kept = cache
            .filter(|_| plain_fingerprint(&fingerprint))
            .map(|dir| kept_catalog(dir, &fingerprint));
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

/// Whether `fingerprint` is hexadecimal, and so a name of file that names nothing else (C10).
fn plain_fingerprint(fingerprint: &str) -> bool {
    !fingerprint.is_empty() && fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit())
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
    write_by_rename(path, bytes, false)
}

/// Writes `bytes` at `path` by a file beside it, named by the process and by the write, renamed
/// over it: a reader finds the whole file or none, and two writes — of two processes, or of two
/// threads of one — never share the file beside. Readable by the user alone, from its creation,
/// when `private`. The file beside is removed when it fails. The bytes reach the disk before the
/// file takes its name, and the name after: a power cut leaves the file as it was or as it is
/// written, never empty.
pub(crate) fn write_by_rename(path: &Path, bytes: &[u8], private: bool) -> io::Result<()> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let files = NativeFiles::new(vec![(StorageRoot::Local, folder.to_path_buf())]);
    write_on(&files, folder, path, bytes, private)
}

/// [`write_by_rename`] in `files`, whose root of the machine is `folder`, that of `path`: by the
/// synced writing of the registry (`put_by_temporary`), but for a private file, which no storage
/// of the registry makes. That one is made, filled and synced by the one writing of a file of the
/// user alone (`t3dd_link::write_private_file`), then renamed and its folder synced by `files`.
fn write_on(
    files: &dyn StorageBackend,
    folder: &Path,
    path: &Path,
    bytes: &[u8],
    private: bool,
) -> io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let refused = || io::Error::new(io::ErrorKind::InvalidInput, "not the path of a file");
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(refused)?;
    let beside = format!("{name}.{}.{write}", std::process::id());
    let named = |name: &str| StoragePath::new(StorageRoot::Local, name).ok_or_else(refused);
    let (file, temporary) = (named(name)?, named(&beside)?);
    let mut calls = StorageCalls::immediate(files);
    if !private {
        let write = FileWrite { path: &file, bytes };
        return put_by_temporary(&mut calls, &write, &temporary, (true, None))
            .map_err(refused_by_storage);
    }
    t3dd_link::write_private_file(&folder.join(&beside), bytes).map_err(io::Error::other)?;
    if let Err(failure) = calls.rename(&temporary, &file, false) {
        let _removed = calls.remove(&temporary);
        return Err(refused_by_storage(failure));
    }
    calls
        .sync_folder(&file.folder())
        .map_err(refused_by_storage)
}

/// An error of the storage of the registry, as an error of the system.
fn refused_by_storage(failure: StorageError) -> io::Error {
    io::Error::other(format!("{}: {}", failure.path, failure.cause))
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

#[cfg(test)]
pub(crate) mod tests {
    use t3dd_base::test_support::TestFolder;
    use t3dd_command::persist::{
        StorageLock, StorageOp, StorageResult, StorageStart, StorageTicket, StorageWake,
    };

    use super::*;

    /// The files of the system, with what is asked of them, in its order.
    struct Asked {
        files: NativeFiles,
        folder: PathBuf,
        asked: Mutex<Vec<&'static str>>,
    }

    impl Asked {
        fn in_folder(folder: &Path) -> Self {
            Self {
                files: NativeFiles::new(vec![(StorageRoot::Local, folder.to_path_buf())]),
                folder: folder.to_path_buf(),
                asked: Mutex::default(),
            }
        }
    }

    /// Whether the user alone may read and write the file at `path`.
    #[cfg(unix)]
    fn of_the_user_alone(path: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|file| file.permissions().mode() & 0o777 == 0o600)
    }

    /// Never said where the system has no such rights: the writing of a private file promises none
    /// there.
    #[cfg(not(unix))]
    fn of_the_user_alone(_path: &Path) -> bool {
        false
    }

    impl StorageBackend for Asked {
        fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
            let named = match op {
                StorageOp::Write { .. } => Some("written in place"),
                StorageOp::Rename { from, .. } => {
                    // A private file is the user's alone before it takes its name.
                    Some(if of_the_user_alone(&self.folder.join(from.file_name())) {
                        "renamed, private"
                    } else {
                        "renamed"
                    })
                }
                StorageOp::SyncFolder(_) => Some("folder synced"),
                _ => None,
            };
            self.asked.locked().extend(named);
            self.files.begin(op, wake)
        }

        fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
            self.files.take(ticket)
        }

        fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
            self.files.woken(out);
        }

        fn answers_at_once(&self) -> bool {
            self.files.answers_at_once()
        }

        fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
            self.files.try_lock(path)
        }

        fn write_locked(
            &self,
            path: &StoragePath,
            bytes: &[u8],
            sync: bool,
        ) -> Result<Option<StorageLock>, StorageError> {
            let named = if sync { "written, synced" } else { "written" };
            self.asked.locked().push(named);
            self.files.write_locked(path, bytes, sync)
        }

        fn create_locked(
            &self,
            path: &StoragePath,
            attempts: u32,
        ) -> Result<StorageLock, StorageError> {
            self.files.create_locked(path, attempts)
        }

        fn holds_root(&self, root: StorageRoot) -> bool {
            self.files.holds_root(root)
        }
        fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError> {
            self.files.link_out_of_project(path)
        }
    }

    /// A file of the terminal is on the disk before it takes its name, and its name after; a
    /// private one is the user's alone before it is named, its bytes synced by the writing of the
    /// link (`t3dd_link::write_private_file`, whose tests hold that sync). Nothing stays beside.
    /// Fault seen failing: the file beside renamed by the system alone, neither it nor its folder
    /// synced, which a power cut left empty under its name.
    #[test]
    fn a_file_is_synced_before_it_takes_its_name_and_its_folder_after() -> io::Result<()> {
        let folder = TestFolder::new("cli-synced-writes");
        let path = folder.path().join("kept");
        let files = Asked::in_folder(folder.path());
        write_on(&files, folder.path(), &path, b"catalogue", false)?;
        assert_eq!(
            std::mem::take(&mut *files.asked.locked()),
            ["written, synced", "renamed", "folder synced"]
        );
        assert_eq!(std::fs::read(&path)?, b"catalogue");
        // Over the file that was readable by all.
        write_on(&files, folder.path(), &path, b"token", true)?;
        // Known to be private where the system has rights to say it.
        let renamed = if cfg!(unix) {
            "renamed, private"
        } else {
            "renamed"
        };
        assert_eq!(
            std::mem::take(&mut *files.asked.locked()),
            [renamed, "folder synced"]
        );
        assert_eq!(std::fs::read(&path)?, b"token");
        assert_eq!(of_the_user_alone(&path), cfg!(unix));
        assert_eq!(std::fs::read_dir(folder.path())?.count(), 1);
        Ok(())
    }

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

    /// An entry point of a registry of its own, served on a thread of its own in `folder`.
    pub(crate) struct Served {
        pub(crate) registry: Arc<t3dd_command::Registry>,
        handle: t3dd_link::EndpointHandle,
        thread: std::thread::JoinHandle<Result<(), LinkError>>,
        pub(crate) announcement: HostAnnouncement,
        _doorbell: t3dd_link::LinkDoorbell,
    }

    impl Served {
        /// The entry point of a registry of the core and of `sets`.
        pub(crate) fn open(
            folder: &Path,
            sets: &[&'static t3dd_command::CommandSet],
        ) -> Result<Self, Box<dyn std::error::Error>> {
            let sets = [&[&t3dd_command::CORE_SET], sets].concat();
            let registry = t3dd_command::test_support::test_registry(&sets, Vec::new())?;
            let registry = Arc::new(registry);
            // The endpoint makes its private folder itself.
            let private = folder.join("run").to_string_lossy().into_owned();
            let settings = t3dd_link::LinkSettings::default().with_socket_dir(private);
            let doorbell = t3dd_link::LinkDoorbell::new()?;
            doorbell.install_in(&registry)?;
            let host = t3dd_link::HostDescription::of(&registry);
            let endpoint =
                t3dd_link::Endpoint::open(Arc::clone(&registry), &settings, &host, &doorbell)?;
            let handle = endpoint.handle();
            let announcement = endpoint.announcement().clone();
            Ok(Self {
                registry,
                handle,
                thread: std::thread::spawn(move || endpoint.serve()),
                announcement,
                _doorbell: doorbell,
            })
        }

        /// A connection of the person in front of it, who answers for programs.
        pub(crate) fn person(&self) -> Result<LinkClient, LinkError> {
            let person = ClientIdentity {
                terminal: true,
                ..ClientIdentity::default()
            };
            let token = self.announcement.read_token()?;
            LinkClient::attach_as(&self.announcement, &token, &person)
        }

        pub(crate) fn stop(self) {
            self.handle.stop();
            assert!(self.thread.join().is_ok_and(|ended| ended.is_ok()));
        }
    }

    /// The token of the first call `person` is asked to confirm, if one waits.
    pub(crate) fn token_shown(person: &mut LinkClient) -> Option<String> {
        let list = person
            .call(&ClientCall::new("confirmation.list", "{}"))
            .ok()?;
        let list = serde_json::from_slice::<serde_json::Value>(list.bytes()).ok()?;
        let token = &list["result"]["confirmations"][0]["token"];
        token.as_str().map(str::to_owned)
    }

    /// Answers the call that waits for `person` by the command `name`, once one is shown to her:
    /// whether she could.
    pub(crate) fn answered_by_person(person: &mut LinkClient, name: &str) -> bool {
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            token_shown(person).is_some_and(|token| {
                let args = serde_json::json!({ "token": token }).to_string();
                person.call(&ClientCall::new(name, &args)).is_ok()
            })
        })
    }

    /// A process that closes its entry point and opens another (an editor whose project changed) is
    /// reached again by itself, its catalogue read again. Fault posed: the token of the first
    /// attach kept for ever → every call after refused.
    #[test]
    fn a_host_that_opens_its_entry_point_again_is_reached_again() -> t3dd_base::test_support::Outcome
    {
        let folder = TestFolder::new("cr");
        let first = Served::open(folder.path(), &[])?;
        let timeout = t3dd_base::test_support::TEST_WAIT_LIMIT;
        let identity = ClientIdentity::default();
        let host = RemoteHost::attach(first.announcement.clone(), identity, timeout)?;
        let read = ClientCall::new(COMMAND_GET_CATALOG, FINGERPRINT_ONLY);
        assert!(host.call(&read).is_ok());
        let generation = host.generation();
        first.stop();
        assert!(host.call(&read).is_err(), "nothing serves");
        let second = Served::open(folder.path(), &[])?;
        // The connections of before are cut: at most one call each finds it out.
        let answered = host.call(&read).or_else(|_| host.call(&read));
        assert!(answered.is_ok(), "{answered:?}");
        assert!(
            host.generation() > generation,
            "its catalogue is read again"
        );
        host.cut();
        second.stop();
        Ok(())
    }

    /// A call held for a person waits past the time of an answer only once the host says that a
    /// request is in front of her: a host that is stuck fails it in that time. Faults this test is
    /// made to see: the time of the person added from the start; what the host says not read.
    #[test]
    fn a_call_waits_for_a_person_only_once_a_request_is_on_her_screen()
    -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        use t3dd_command::test_support::unsaved_work::scenes;
        const ANSWERED_WITHIN: Duration = Duration::from_secs(1);
        let folder = TestFolder::new("cli-person-late");
        let served = Served::open(folder.path(), &[&scenes::SET])?;
        served.registry.say_unsaved_work(Some(1));
        served.registry.show_confirmations(Box::new(|| {}));
        let program = ClientIdentity {
            scopes: Some(Grants::NONE.grant_all()),
            ..ClientIdentity::default()
        };
        let host = RemoteHost::attach(served.announcement.clone(), program, ANSWERED_WITHIN)?;
        let mut person = served.person()?;
        let opens = ClientCall::new("session.scene.open", r#"{"discard":true}"#);
        std::thread::scope(|scope| {
            let ask = || scope.spawn(|| host.call_waiting(&opens, Duration::ZERO, None));
            // Nothing says that she sees it.
            let stuck = ask();
            let ended = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || stuck.is_finished());
            if !ended {
                let _freed = answered_by_person(&mut person, "confirmation.reject");
            }
            let stuck = stuck.join();
            assert!(
                ended && matches!(stuck, Ok(Err(LinkError::TimedOut))),
                "{stuck:?}"
            );
            served.registry.say_request_on_screen(true);
            let read = ask();
            let too_soon =
                until_within(ANSWERED_WITHIN * 2, TEST_PAUSE, &mut || read.is_finished());
            let answered = !too_soon && answered_by_person(&mut person, "confirmation.reject");
            let read = read.join();
            assert!(answered, "she had no time to answer: {read:?}");
            let refused = matches!(&read, Ok(Ok(answer))
                if String::from_utf8_lossy(answer).contains("command.cancelled"));
            assert!(refused, "{read:?}");
        });
        host.cut();
        served.stop();
        Ok(())
    }

    /// A call given up before a person answers is taken away from her, its connection kept; one she
    /// accepted already goes on, and its answer comes back: it names the job its client cancels.
    /// Fault this test is made to see: the connection cut whatever she answered.
    #[test]
    fn a_call_given_up_once_accepted_still_gives_its_answer() -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        use t3dd_command::test_support::{TestServiceLot, unsaved_work::scenes};
        let folder = TestFolder::new("cli-given-up");
        let served = Served::open(folder.path(), &[&scenes::SET])?;
        let mut lot = TestServiceLot::open(&served.registry)?;
        served.registry.say_unsaved_work(Some(1));
        served.registry.show_confirmations(Box::new(|| {}));
        let program = ClientIdentity {
            scopes: Some(Grants::NONE.grant_all()),
            ..ClientIdentity::default()
        };
        let host = RemoteHost::attach(served.announcement.clone(), program, TEST_WAIT_LIMIT)?;
        let mut person = served.person()?;
        let opens = ClientCall::new("session.scene.open", r#"{"discard":true}"#);
        let (early, late) = (AtomicBool::new(false), AtomicBool::new(false));
        let said = |answer: std::thread::Result<Result<Vec<u8>, LinkError>>| match answer {
            Ok(Ok(answer)) => String::from_utf8_lossy(&answer).into_owned(),
            other => format!("{other:?}"),
        };
        std::thread::scope(|scope| {
            let host = &host;
            let ask =
                |flag| scope.spawn(move || host.call_waiting(&opens, Duration::ZERO, Some(flag)));
            let give_up = |flag: &AtomicBool| {
                flag.store(true, Ordering::Release);
                host.cancel(flag);
            };
            let asked = ask(&early);
            let shown = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                token_shown(&mut person).is_some()
            });
            give_up(&early);
            let end = said(asked.join());
            assert!(shown && end.contains("command.cancelled"), "{end}");
            assert_eq!(token_shown(&mut person), None, "her question stays");
            let asked = ask(&late);
            let accepted = answered_by_person(&mut person, "confirmation.approve");
            give_up(&late);
            let played = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                lot.run_boundary(&served.registry) > 0
            });
            let end = said(asked.join());
            assert!(accepted && played, "{end}");
            assert!(end.contains(r#""status":"done""#), "{end}");
        });
        host.cut();
        served.stop();
        Ok(())
    }

    /// A call given up that its host refuses, one that reads no such message, ends its connection:
    /// the question of the person goes with it. Fault this test is made to see: the connection kept
    /// after any refusal → she may accept a call nobody waits for.
    #[test]
    fn a_connection_refused_once_given_up_is_let_go() {
        let refused = || {
            Err::<(), _>(LinkError::Refused {
                code: "command.invalid_arguments".to_owned(),
                message: "unknown kind".to_owned(),
            })
        };
        assert!(is_whole(&refused(), false));
        assert!(!is_whole(&refused(), true));
        assert!(is_whole(&Ok(()), true), "answered: kept");
        assert!(!is_whole(&Err::<(), _>(LinkError::TimedOut), false));
    }

    /// A fingerprint that is not hexadecimal never names a file of the folder (C10).
    #[test]
    fn a_fingerprint_names_a_file_only_when_hexadecimal() {
        assert!(plain_fingerprint("0a1B"));
        assert!(!plain_fingerprint("../../etc/x"));
        assert!(!plain_fingerprint(""));
    }
}
