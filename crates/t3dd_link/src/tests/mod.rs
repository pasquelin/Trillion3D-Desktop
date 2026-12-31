//! The tests of the endpoint, over a real registry in the process: each serves on a thread of
//! its own, in a folder of its own under the temporary folder of the system, and leaves
//! nothing behind (the endpoint removes its files, the folder goes with the test).

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use t3dd_command::HostFacts;

use t3dd_base::test_support::{Outcome, TestFolder};
use t3dd_base::{HostKind, HostProfile, TrackId};
use t3dd_command::{Registry, RegistryBuilder};
use t3dd_ecs::World;
use t3dd_ecs::test_support::empty_world;
use t3dd_module::{RunningModule, ServiceContext};
use t3dd_settings::FieldBits;

use crate::wire::{self, Hello, ToClient, WIRE};
use crate::{
    AnnouncedTransport, ClientCall, ClientIdentity, Endpoint, EndpointHandle, HostAnnouncement,
    HostDescription, LinkClient, LinkDoorbell, LinkError, LinkSettings, SessionToken,
};

mod answer;
mod client;
mod greeting;
mod loopback;
mod module;
mod probe;
mod resume;
mod scopes;
mod slow;
mod tracks;
mod wire_fuzz;

/// Fixed (structure): a read that never waits for ever: a test that fails fails, it does not
/// hang. Not a measure: every test waits for a fact, this bounds a fact that never comes.
const READ_GUARD: Duration = Duration::from_secs(30);

/// Fixed (structure): how long a call of a job of the tests waits for it: past every deadline
/// the clock of a test reaches, and past the time a test takes, so that its answer is the end
/// of its job.
const WAITS_FOR_ITS_JOB_MS: u32 = 60_000;

/// Fixed (structure): the events one turn of a test takes at most.
const EVENTS_OF_A_TURN: usize = 16;

/// The module running over the endpoint of a test, told of its settings as node S3 tells it:
/// at its installation and at each change of `link.*`, every field marked. Dropped, it stops
/// the endpoint, as the module stopped does.
struct Told {
    running: Box<dyn RunningModule>,
    world: World,
    every: FieldBits,
}

impl Told {
    /// The module running over `endpoint`.
    fn over(endpoint: &Endpoint) -> Outcome<Self> {
        Ok(Self {
            running: crate::module::running_over(endpoint.handle()),
            world: empty_world()?,
            every: FieldBits::all(LinkSettings::DECL.settings.len()),
        })
    }

    /// Tells the module that `link.*` holds `settings`, every field marked.
    fn tell(&mut self, settings: &LinkSettings) {
        let mut ctx = ServiceContext::main(&mut self.world);
        self.running
            .settings_changed(LinkSettings::DECL, &self.every, settings, &mut ctx);
    }
}

use t3dd_command::test_support::{
    test_command_settings as command_settings, test_registry_builder,
};

/// A registry of the foundation alone, its waker of the endpoint to install.
fn registry() -> Outcome<Arc<Registry>> {
    registry_built(|_| Ok(()))
}

/// A registry of the foundation and of what `more` adds, its waker of the endpoint to install.
fn registry_built(more: impl FnOnce(&mut RegistryBuilder) -> Outcome) -> Outcome<Arc<Registry>> {
    let mut builder = test_registry_builder(&[], HostFacts::for_tests());
    builder.add_set(&t3dd_command::CORE_SET)?;
    more(&mut builder)?;
    Ok(Arc::new(builder.freeze()?))
}

/// An endpoint serving on a thread of its own; stopped, waited for and its folder removed
/// when it goes.
struct Served {
    handle: EndpointHandle,
    thread: Option<JoinHandle<Result<(), LinkError>>>,
    announcement: HostAnnouncement,
    token: SessionToken,
    /// The doorbell the loop is borrowed from.
    _doorbell: LinkDoorbell,
    // Declared last: the folder goes once the endpoint stopped.
    _scratch: TestFolder,
}

impl Served {
    /// Stops the endpoint and gives what its loop gave back.
    fn stop(&mut self) -> Outcome {
        self.handle.stop();
        match self.thread.take() {
            Some(thread) => thread
                .join()
                .map_err(|_| "the loop panicked")?
                .map_err(Into::into),
            None => Ok(()),
        }
    }

    /// A client greeted as `identity`.
    fn client_as(&self, identity: &ClientIdentity) -> Result<LinkClient, LinkError> {
        attach_bounded(&self.announcement, &self.token, identity)
    }

    /// A client, nameless.
    fn client(&self) -> Result<LinkClient, LinkError> {
        self.client_as(&ClientIdentity::default())
    }

    /// A raw socket to the host, its reads bounded.
    fn raw(&self) -> Outcome<UnixStream> {
        raw(&self.announcement)
    }

    /// A raw socket to the host that sent its greeting.
    fn raw_greeted(&self) -> Outcome<UnixStream> {
        self.raw_greeted_then(|_| {})
    }

    /// A raw socket to the host that sent its greeting, then the calls `calls` writes after it,
    /// in one write.
    fn raw_greeted_then(&self, calls: impl FnOnce(&mut Vec<u8>)) -> Outcome<UnixStream> {
        raw_greeted_then(&self.announcement, &self.token, calls)
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _stopped = self.stop();
    }
}

/// A raw socket to the host of `announcement` that sent its greeting of `token`, then the calls
/// `calls` writes after it, in one write.
fn raw_greeted_then(
    announcement: &HostAnnouncement,
    token: &SessionToken,
    calls: impl FnOnce(&mut Vec<u8>),
) -> Outcome<UnixStream> {
    let mut raw = raw(announcement)?;
    let mut sent = hello(token);
    calls(&mut sent);
    send_raw(&mut raw, &sent)?;
    Ok(raw)
}

/// A raw socket to the host of `announcement`, its reads bounded.
fn raw(announcement: &HostAnnouncement) -> Outcome<UnixStream> {
    let AnnouncedTransport::Unix(path) = &announcement.transport else {
        return Err("the host of the tests listens on a socket of the Unix domain".into());
    };
    let stream = UnixStream::connect(path)?;
    match stream.set_read_timeout(Some(READ_GUARD)) {
        Ok(()) => Ok(stream),
        // A socket the host already closed refuses a bound on some systems; a read of it ends
        // at once.
        Err(error) if crate::client::closed_by_its_host(Some(READ_GUARD), &error) => Ok(stream),
        Err(error) => Err(error.into()),
    }
}

/// An endpoint opened for a test: the doorbell its loop is borrowed from, and the folder of the
/// test, which goes with it.
struct Opened {
    endpoint: Endpoint,
    doorbell: LinkDoorbell,
    scratch: TestFolder,
}

/// Opens an endpoint of `registry` with `settings`, its folder set to one of the test's own,
/// its loop borrowed from a doorbell of its own, whose waker the registry holds.
fn open(registry: Arc<Registry>, settings: LinkSettings) -> Outcome<Opened> {
    let scratch = new_folder("e");
    let doorbell = LinkDoorbell::new()?;
    doorbell.install_in(&registry)?;
    let endpoint = open_in_folder(registry, settings, &doorbell, &scratch)?;
    Ok(Opened {
        endpoint,
        doorbell,
        scratch,
    })
}

/// Opens an endpoint of `registry` with `settings`, its folder set to `scratch`, its loop
/// borrowed from `doorbell`.
fn open_in_folder(
    registry: Arc<Registry>,
    settings: LinkSettings,
    doorbell: &LinkDoorbell,
    scratch: &TestFolder,
) -> Outcome<Endpoint> {
    Ok(Endpoint::open_in(
        registry,
        &settings_in(scratch, settings)?,
        &description(),
        doorbell,
        scratch.path(),
    )?)
}

/// A new folder of a test, named after `kind`, which goes with the test: a short name, so that
/// the address of a socket in it fits.
pub(crate) fn new_folder(kind: &str) -> TestFolder {
    TestFolder::new(&format!("tl{kind}"))
}

/// `settings`, their folder set to the private folder of the endpoint of a test in `scratch`.
fn settings_in(scratch: &TestFolder, settings: LinkSettings) -> Outcome<LinkSettings> {
    let dir = private_dir(scratch);
    let dir = dir.to_str().ok_or("the temporary folder is not text")?;
    Ok(settings.with_socket_dir(dir.to_owned()))
}

/// The host the endpoints of the tests describe.
fn description() -> HostDescription {
    HostDescription {
        kind: "game".to_owned(),
        project: "demo".to_owned(),
        project_folder: "/work/demo".to_owned(),
    }
}

/// The private folder of the endpoint of a test in `scratch`.
fn private_dir(scratch: &TestFolder) -> PathBuf {
    scratch.path().join(t3dd_user_folders::ENGINE_USER_FOLDER)
}

/// The file of the announcement an endpoint of this process writes in the private folder `dir`.
fn announcement_file(dir: &std::path::Path) -> PathBuf {
    dir.join(crate::announcement_file_name(std::process::id()))
}

/// The announcement an endpoint wrote in the private folder `dir`, read from its file.
fn announced_in(dir: &std::path::Path) -> Outcome<HostAnnouncement> {
    Ok(HostAnnouncement::read(&announcement_file(dir))?)
}

/// Serves `registry` with `settings` (its folder set to one of the test's own), after `adjust`
/// had its say on the endpoint opened.
fn serve_with(
    registry: Arc<Registry>,
    settings: LinkSettings,
    adjust: impl FnOnce(&mut Endpoint),
) -> Outcome<Served> {
    let Opened {
        mut endpoint,
        doorbell,
        scratch,
    } = open(registry, settings)?;
    adjust(&mut endpoint);
    let handle = endpoint.handle();
    let announcement = endpoint.announcement().clone();
    let token = announcement.read_token()?;
    let thread = std::thread::Builder::new()
        .name("t3dd-link-test".to_owned())
        .spawn(move || endpoint.serve())?;
    Ok(Served {
        handle,
        thread: Some(thread),
        announcement,
        token,
        _doorbell: doorbell,
        _scratch: scratch,
    })
}

/// An endpoint the test drives itself, turn by turn, on its own thread and with its own
/// clock: no thread serves it, and a deadline is reached by the time given to a turn.
struct Stepped {
    endpoint: Endpoint,
    events: mio::Events,
    token: SessionToken,
    /// The doorbell the loop is borrowed from: what another thread of the test rings to end
    /// the wait of a turn.
    doorbell: LinkDoorbell,
    // Declared last: the folder goes once the endpoint is gone.
    scratch: TestFolder,
}

impl Stepped {
    /// An endpoint of a registry of the foundation with `settings`, not served.
    fn open(settings: LinkSettings) -> Outcome<Self> {
        Self::open_on(registry()?, settings)
    }

    /// An endpoint of `registry` with `settings`, not served.
    fn open_on(registry: Arc<Registry>, settings: LinkSettings) -> Outcome<Self> {
        let Opened {
            endpoint,
            doorbell,
            scratch,
        } = open(registry, settings)?;
        let token = endpoint.announcement().read_token()?;
        Ok(Self {
            endpoint,
            events: mio::Events::with_capacity(EVENTS_OF_A_TURN),
            token,
            doorbell,
            scratch,
        })
    }

    /// A raw socket to the endpoint, its reads bounded.
    fn raw(&self) -> Outcome<UnixStream> {
        raw(self.endpoint.announcement())
    }

    /// A raw socket to the endpoint that sent its greeting.
    fn raw_greeted(&self) -> Outcome<UnixStream> {
        self.raw_greeted_then(|_| {})
    }

    /// A raw socket to the endpoint that sent its greeting, then the calls `calls` writes after
    /// it, in one write.
    fn raw_greeted_then(&self, calls: impl FnOnce(&mut Vec<u8>)) -> Outcome<UnixStream> {
        raw_greeted_then(self.endpoint.announcement(), &self.token, calls)
    }

    /// The announcement its endpoint wrote, read from its file.
    fn announced(&self) -> Outcome<HostAnnouncement> {
        announced_in(&private_dir(&self.scratch))
    }

    /// The endpoint of the next life, as a switch-on after a switch-off makes it: this one
    /// ended, the next opened with `settings` on `registry`, the same doorbell and folder.
    fn restarted(self, registry: Arc<Registry>, settings: LinkSettings) -> Outcome<Self> {
        let Self {
            endpoint,
            events,
            doorbell,
            scratch,
            ..
        } = self;
        drop(endpoint);
        let endpoint = open_in_folder(registry, settings, &doorbell, &scratch)?;
        let token = endpoint.announcement().read_token()?;
        Ok(Self {
            endpoint,
            events,
            token,
            doorbell,
            scratch,
        })
    }

    /// One turn at `now` that takes what is there, without waiting.
    fn turn_now(&mut self, now: Instant) -> Outcome {
        Ok(self
            .endpoint
            .turn_at(&mut self.events, Some(Duration::ZERO), now)?)
    }

    /// Turns at `now`, each waiting for the next event, until `fact` holds of the endpoint; an
    /// error when it still does not once the guard of a read is spent.
    fn turn_until(&mut self, now: Instant, fact: impl Fn(&Endpoint) -> bool) -> Outcome {
        let give_up = Instant::now() + READ_GUARD;
        while !fact(&self.endpoint) {
            let left = give_up.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("the fact never came".into());
            }
            self.endpoint.turn_at(&mut self.events, Some(left), now)?;
        }
        Ok(())
    }
}

/// The settings of a connection whose buffers are the least the setting admits, cut once its
/// client leaves an answer unread for `write_timeout_ms`.
fn small_buffers(write_timeout_ms: u32) -> LinkSettings {
    LinkSettings {
        write_timeout_ms,
        socket_buffer_bytes: crate::SOCKET_BUFFER_LEAST,
        ..LinkSettings::default()
    }
}

/// Serves a registry of the foundation with `settings`.
fn serve(settings: LinkSettings) -> Outcome<Served> {
    serve_with(registry()?, settings, |_| {})
}

/// The text of an envelope.
fn text(envelope: &[u8]) -> Outcome<&str> {
    Ok(std::str::from_utf8(envelope)?)
}

/// Writes one message to a raw socket.
fn send_raw(stream: &mut impl std::io::Write, message: &[u8]) -> std::io::Result<()> {
    stream.write_all(message)
}

/// Reads one message from a raw socket, its prefix removed.
fn read_raw(stream: &mut impl std::io::Read) -> std::io::Result<Vec<u8>> {
    let mut prefix = [0_u8; wire::LENGTH_PREFIX_BYTES];
    stream.read_exact(&mut prefix)?;
    let length = usize::try_from(u32::from_be_bytes(prefix)).map_err(std::io::Error::other)?;
    let mut message = vec![0_u8; length];
    stream.read_exact(&mut message)?;
    Ok(message)
}

/// A greeting with `token`.
fn hello(token: &SessionToken) -> Vec<u8> {
    hello_with(token, None)
}

/// A greeting with `token`, of an agent, taking back `resume` when it names a source.
fn hello_with(token: &SessionToken, resume: Option<u32>) -> Vec<u8> {
    hello_of(WIRE, token, resume)
}

/// A greeting of the wire `wire`, with `token`, of an agent, taking back `resume` when it names
/// a source.
fn hello_of(wire: &str, token: &SessionToken, resume: Option<u32>) -> Vec<u8> {
    let mut out = Vec::new();
    let greeting = Hello {
        wire: wire.to_owned(),
        token: token.to_text(),
        client: "test".to_owned(),
        terminal: false,
        resume,
        session: None,
        scopes: None,
        hears_on_screen: false,
    };
    assert!(wire::write_hello(&mut out, &greeting, u64::MAX));
    out
}

/// A wire this host does not speak.
fn other_wire() -> String {
    format!("{WIRE}.other")
}

/// Writes after `out` the call `id` of `name` with `args`: on the main track, without a key.
fn push_call(out: &mut Vec<u8>, id: u64, name: &str, args: &str) {
    push_call_with(out, id, name, args, |_| {});
}

/// Writes after `out` the call `id` of `name` with `args`, its header as `adjust` leaves it.
fn push_call_with(
    out: &mut Vec<u8>,
    id: u64,
    name: &str,
    args: &str,
    adjust: impl FnOnce(&mut ClientCall<'_>),
) {
    let mut call = ClientCall::new(name, args);
    adjust(&mut call);
    assert!(wire::write_call(out, id, &call, u64::MAX).is_ok());
}

/// The places of the inbound queue of a track the tests of game actions open: the least.
const TRACK_PLACES: u32 = t3dd_command::settings::bounds::INBOUND_CAPACITY_LEAST;

/// A registry of the foundation and of `probe` whose tracks take `TRACK_PLACES` calls, its
/// jobs held for the test, and its main track open with the track `other`: their queues.
fn two_tracks(
    other: u16,
) -> Outcome<(
    Arc<Registry>,
    t3dd_command::TrackCommands,
    t3dd_command::TrackCommands,
)> {
    let mut settings = command_settings();
    settings.inbound_capacity = TRACK_PLACES;
    let (registry, _jobs) = probe::registry_with(&settings)?;
    let rate =
        core::num::NonZeroU32::new(HostFacts::for_tests().steps_per_second).ok_or("a rate")?;
    let limits = t3dd_command::PlayLimits::with_rules(rate);
    let main = registry.open_track(TrackId::MAIN, &limits)?;
    let second = registry.open_track(t3dd_base::TrackId::from_raw(other), &limits)?;
    Ok((registry, main, second))
}

/// How many game actions the inbound queue of `track` still takes: a new connection asks it
/// `TRACK_PLACES`, and each past the places left is refused `busy` at once.
fn places_left(stepped: &mut Stepped, start: Instant, track: u16) -> Outcome<u64> {
    let asked = u64::from(TRACK_PLACES);
    let mut raw = stepped.raw_greeted_then(|sent| {
        for id in 0..asked {
            push_call_with(sent, id, "probe.step.run", r#"{"bytes":1}"#, |call| {
                call.track = Some(track);
            });
        }
        push_call(sent, asked, "command.status", "{}");
    })?;
    stepped.turn_until(start, |_| readable(&raw))?;
    welcomed(&mut raw)?;
    let mut refused = 0;
    loop {
        match wire::read_to_client(&read_raw(&mut raw)?)? {
            ToClient::Answer { id, .. } if id == asked => break,
            ToClient::Answer { envelope, .. } if text(envelope)?.contains("command.busy") => {
                refused += 1;
            }
            other => return Err(format!("{other:?}").into()),
        }
    }
    Ok(asked - refused)
}

/// A host played by the test itself, on a socket of a folder of its own: it accepts one
/// connection, reads its greeting, then does what the test says.
struct PlayedHost {
    listener: std::os::unix::net::UnixListener,
    announcement: HostAnnouncement,
    token: SessionToken,
    // Declared last: the folder goes once the socket is closed.
    _scratch: TestFolder,
}

impl PlayedHost {
    /// A host whose announcement bounds a message by `most`, in the folder `name`.
    fn new(name: &str, most: u64) -> Outcome<Self> {
        let scratch = new_folder(name);
        let socket = scratch.path().join("h.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket)?;
        let announcement = HostAnnouncement {
            wire: WIRE.to_owned(),
            pid: std::process::id(),
            host: "game".to_owned(),
            project: "demo".to_owned(),
            project_folder: "/work/demo".to_owned(),
            transport: AnnouncedTransport::Unix(socket),
            token_file: scratch.path().join("h.token"),
            max_message_bytes: most,
        };
        Ok(Self {
            listener,
            announcement,
            token: SessionToken::draw()?,
            _scratch: scratch,
        })
    }

    /// Plays the host on a thread of its own: `then` gets the connection, its greeting read.
    fn serve(
        &self,
        then: impl FnOnce(&mut UnixStream) -> std::io::Result<bool> + Send + 'static,
    ) -> JoinHandle<std::io::Result<bool>> {
        self.serve_unread(move |stream| {
            read_raw(stream).map_err(played_at("reading the greeting"))?;
            then(stream)
        })
    }

    /// Plays the host on a thread of its own: `then` gets the connection, nothing of it read.
    fn serve_unread(
        &self,
        then: impl FnOnce(&mut UnixStream) -> std::io::Result<bool> + Send + 'static,
    ) -> JoinHandle<std::io::Result<bool>> {
        let listener = self.listener.try_clone();
        std::thread::spawn(move || {
            let (mut stream, _) = listener
                .map_err(played_at("sharing its listener"))?
                .accept()
                .map_err(played_at("accepting the connection"))?;
            stream
                .set_read_timeout(Some(READ_GUARD))
                .map_err(played_at("bounding its reads"))?;
            then(&mut stream)
        })
    }

    /// A client of the host, attached as `identity`.
    fn attach(&self, identity: &ClientIdentity) -> Result<LinkClient, LinkError> {
        attach_bounded(&self.announcement, &self.token, identity)
    }
}

/// Names `step` in an error of a host played by a test, its kind kept: a failed test says where
/// the host stopped.
fn played_at(step: &'static str) -> impl FnOnce(std::io::Error) -> std::io::Error {
    move |error| std::io::Error::new(error.kind(), format!("the played host, {step}: {error}"))
}

impl Drop for PlayedHost {
    fn drop(&mut self) {
        // A thread of the host still in its acceptance takes this connection, reads its end at
        // once, and ends.
        if let AnnouncedTransport::Unix(socket) = &self.announcement.transport {
            let _woken = UnixStream::connect(socket);
        }
    }
}

/// A client of the host of `announcement`, attached as `identity` with `token`: its attach
/// bounded by the guard of a read when `identity` bounds it not, its reads bounded.
fn attach_bounded(
    announcement: &HostAnnouncement,
    token: &SessionToken,
    identity: &ClientIdentity,
) -> Result<LinkClient, LinkError> {
    let bounded = ClientIdentity {
        wait: identity.wait.or(Some(READ_GUARD)),
        ..identity.clone()
    };
    let client = LinkClient::attach_as(announcement, token, &bounded)?;
    client.set_read_timeout(Some(READ_GUARD))?;
    Ok(client)
}

/// Welcomes a client on a raw socket, on the source 1.
fn welcome(stream: &mut UnixStream) -> std::io::Result<()> {
    let mut out = Vec::new();
    wire::write_welcome(&mut out, 1, false, 1, None);
    send_raw(stream, &out)
}

/// Reads the welcome of a raw socket: the number of its source, and whether it was taken back.
fn welcomed(stream: &mut impl std::io::Read) -> Outcome<(u32, bool)> {
    match wire::read_to_client(&read_raw(stream)?)? {
        ToClient::Welcome {
            source, resumed, ..
        } => Ok((source, resumed)),
        other => Err(format!("{other:?}").into()),
    }
}

/// What `message` says: the call it answers, and its envelope, or the code and the text of its
/// refusal.
fn answer_of(message: &[u8]) -> Outcome<(Option<u64>, String)> {
    match wire::read_to_client(message)? {
        ToClient::Answer { id, envelope } => Ok((Some(id), text(envelope)?.to_owned())),
        ToClient::Refused { id, code, message } => {
            Ok((id, format!("{code}{}{message}", t3dd_base::CODE_SEPARATOR)))
        }
        other => Err(format!("{other:?}").into()),
    }
}

/// Writes `sent` to `raw`, then reads the welcome and `answers` answers, on a thread of its own
/// while the endpoint turns at `start`, which the thread wakes once done: the length of the
/// longest answer. A message longer than the buffers is written while the endpoint reads it.
fn read_while_turning(
    stepped: &mut Stepped,
    raw: &UnixStream,
    sent: Vec<u8>,
    answers: u64,
    start: Instant,
) -> Outcome<usize> {
    read_while_turning_watched(stepped, raw, sent, answers, start, |_| {})
}

/// [`read_while_turning`], `watch` given the endpoint between every two turns.
fn read_while_turning_watched(
    stepped: &mut Stepped,
    raw: &UnixStream,
    sent: Vec<u8>,
    answers: u64,
    start: Instant,
    watch: impl Fn(&Endpoint),
) -> Outcome<usize> {
    while_turning_watched(
        stepped,
        raw,
        start,
        move |raw| {
            send_raw(raw, &sent)?;
            read_raw(raw)?;
            let mut longest = 0;
            for _ in 0..answers {
                longest = longest.max(read_raw(raw)?.len());
            }
            Ok(longest)
        },
        watch,
    )
}

/// Waits on this thread while `still` holds — a fact another thread brings, or one `still`
/// itself moves on, on this thread —: an error that says `never` once the guard of a read is
/// spent.
fn wait_while(mut still: impl FnMut() -> bool, never: &str) -> Outcome {
    // No pause but a yield of the thread between two looks.
    if t3dd_base::test_support::until_within(READ_GUARD, Duration::ZERO, &mut || !still()) {
        Ok(())
    } else {
        Err(never.into())
    }
}

/// The messages of the channel of the link numbered past `after`, read once the journal took
/// every record written so far (other tests of the process write to it too): an error when it
/// has not within the guard of a read, or when records were lost before the read.
fn link_messages_after(after: u64) -> Outcome<Vec<String>> {
    wait_while(
        || t3dd_journal::drain().busy || t3dd_journal::any_ring_pending(),
        "the journal never took every record",
    )?;
    let (messages, read) = t3dd_journal::test_support::messages_after(after, Some(crate::CHANNEL));
    if read.missed > 0 {
        return Err(format!("{} records were lost before the read", read.missed).into());
    }
    Ok(messages)
}

/// Does `exchange` on `raw`, on a thread of its own while the endpoint turns at `start`, which
/// the thread wakes once done: what it gives back. A message longer than the buffers is written
/// or read while the endpoint reads or writes it.
fn while_turning<T: Send + 'static>(
    stepped: &mut Stepped,
    raw: &UnixStream,
    start: Instant,
    exchange: impl FnOnce(&mut UnixStream) -> std::io::Result<T> + Send + 'static,
) -> Outcome<T> {
    while_turning_watched(stepped, raw, start, exchange, |_| {})
}

/// [`while_turning`], `watch` given the endpoint between every two turns.
fn while_turning_watched<T: Send + 'static>(
    stepped: &mut Stepped,
    raw: &UnixStream,
    start: Instant,
    exchange: impl FnOnce(&mut UnixStream) -> std::io::Result<T> + Send + 'static,
    watch: impl Fn(&Endpoint),
) -> Outcome<T> {
    let done = Arc::new(AtomicBool::new(false));
    let thread = {
        let done = Arc::clone(&done);
        let mut raw = raw.try_clone()?;
        let waker = stepped.doorbell.waker();
        std::thread::spawn(move || {
            let outcome = exchange(&mut raw);
            done.store(true, Ordering::Release);
            waker.wake();
            outcome
        })
    };
    let turned = stepped.turn_until(start, |endpoint| {
        watch(endpoint);
        done.load(Ordering::Acquire)
    });
    if turned.is_err() {
        // The thread writes or reads no more once the socket of the host is gone.
        let _shut = raw.shutdown(std::net::Shutdown::Both);
    }
    let outcome = thread
        .join()
        .map_err(|_| "the thread of the exchange panicked")?;
    turned?;
    Ok(outcome?)
}

/// Whether bytes wait to be read on `stream`, without reading them nor waiting.
fn readable(stream: &UnixStream) -> bool {
    use nix::sys::socket::{MsgFlags, recv};
    use std::os::fd::AsRawFd as _;

    let mut byte = [0_u8; 1];
    recv(
        stream.as_raw_fd(),
        &mut byte,
        MsgFlags::MSG_PEEK | MsgFlags::MSG_DONTWAIT,
    )
    .is_ok_and(|read| read > 0)
}

/// Reads a stream to its end: whether nothing more came. A read that fails says how many bytes
/// came before it.
fn ended(stream: &mut impl std::io::Read) -> std::io::Result<bool> {
    let mut rest = Vec::new();
    match stream.read_to_end(&mut rest) {
        Ok(_) => Ok(rest.is_empty()),
        Err(error) => Err(std::io::Error::new(
            error.kind(),
            format!("{} bytes read, then {error}", rest.len()),
        )),
    }
}

/// Fails the test unless `envelope` says its command is done.
#[track_caller]
fn assert_done(envelope: &str) {
    assert!(envelope.contains("\"status\":\"done\""), "{envelope}");
}

/// What the refusal `message` says: the call it names, and its text; an error when it is
/// not a refusal of `code`.
fn refused_with(message: &[u8], code: &str) -> Outcome<(Option<u64>, String)> {
    match wire::read_to_client(message)? {
        ToClient::Refused {
            id,
            code: said,
            message,
        } if said == code => Ok((id, message)),
        other => Err(format!("not a refusal {code}: {other:?}").into()),
    }
}

/// Reads the next message of `stream`, a refusal of `code`, then the end of its writing: what
/// the refusal says, as [`refused_with`] reads it.
#[track_caller]
fn refused_then_ended(
    stream: &mut impl std::io::Read,
    code: &str,
) -> Outcome<(Option<u64>, String)> {
    let refused = refused_with(&read_raw(stream)?, code)?;
    assert!(ended(stream)?, "more after the refusal {code}");
    Ok(refused)
}

/// Ends the writing of the refused client of `stream`, then turns at `start` until the host has
/// read its socket to the end and closed it: no connection drains any more.
fn drained(stepped: &mut Stepped, start: Instant, stream: &impl std::os::fd::AsRawFd) -> Outcome {
    nix::sys::socket::shutdown(stream.as_raw_fd(), nix::sys::socket::Shutdown::Write)?;
    stepped.turn_until(start, |endpoint| endpoint.draining() == 0)
}

#[test]
fn a_greeted_client_calls_and_its_files_are_private_then_removed() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;

    let mut served = serve(LinkSettings::default())?;
    let AnnouncedTransport::Unix(socket) = served.announcement.transport.clone() else {
        return Err("a socket of the Unix domain by default".into());
    };
    let dir = socket
        .parent()
        .ok_or("the socket is in a folder")?
        .to_path_buf();
    let mode = |path: &PathBuf| -> std::io::Result<u32> {
        Ok(std::fs::metadata(path)?.permissions().mode() & 0o777)
    };
    assert_eq!(mode(&dir)?, 0o700);
    let announcement_file = announcement_file(&dir);
    for file in [&socket, &served.announcement.token_file, &announcement_file] {
        assert_eq!(mode(file)?, 0o600, "{}", file.display());
    }
    // The announcement read from its file is the one written, and holds no token.
    let read = HostAnnouncement::read(&announcement_file)?;
    assert_eq!(read, served.announcement);
    assert!(!std::fs::read_to_string(&announcement_file)?.contains(&served.token.to_text()));
    let mut client = served.client()?;
    let envelope = client.call(&ClientCall::new("session.info", "{}"))?;
    assert_done(text(&envelope)?);
    assert_eq!(served.handle.status().open, 1);
    drop(client);
    served.stop()?;
    for file in [&socket, &served.announcement.token_file, &announcement_file] {
        assert!(!file.exists(), "{} left behind", file.display());
    }
    Ok(())
}

#[test]
fn link_rejects_bad_token() -> Outcome {
    let served = serve(LinkSettings::default())?;
    let wrong = SessionToken::draw()?;
    let refused = LinkClient::attach(&served.announcement, &wrong);
    match &refused {
        Err(LinkError::Refused { code, message }) => {
            assert_eq!(code, "command.permission_denied");
            assert!(
                !message.contains(&wrong.to_text()) && !message.contains(&served.token.to_text())
            );
        }
        other => return Err(format!("{other:?}").into()),
    }
    assert!(!format!("{refused:?}").contains(&served.token.to_text()));
    assert_eq!(served.handle.status().tokens_refused, 1);
    // The file of the token holds its text, exactly: 64 digits of base 16, in small letters.
    let held = std::fs::read(&served.announcement.token_file)?;
    assert_eq!(held, served.token.to_text().into_bytes());
    assert!(
        held.len() == crate::TOKEN_TEXT_BYTES
            && held
                .iter()
                .all(|digit| digit.is_ascii_digit() || (b'a'..=b'f').contains(digit))
    );
    // Another wire is refused too, and the right token still opens.
    let mut raw = served.raw()?;
    send_raw(&mut raw, &hello_of(&other_wire(), &served.token, None))?;
    refused_with(&read_raw(&mut raw)?, "command.invalid_arguments")?;
    served
        .client()?
        .call(&ClientCall::new("command.status", "{}"))?;
    Ok(())
}

#[test]
fn link_rejects_foreign_peer() -> Outcome {
    let ours = crate::system::our_user();
    let served = serve_with(registry()?, LinkSettings::default(), |endpoint| {
        endpoint.expect_peer(Some(ours.wrapping_add(1)));
    })?;
    // Closed before any exchange: not a byte comes back, not even a refusal.
    let mut raw = served.raw()?;
    assert!(ended(&mut raw)?);
    assert!(matches!(served.client(), Err(LinkError::NotWelcomed)));
    assert_eq!(served.handle.status().peers_refused, 2);
    assert_eq!(served.handle.status().accepted, 0);
    Ok(())
}

#[test]
fn retry_with_same_key_does_not_reapply() -> Outcome {
    let served = serve(LinkSettings::default())?;
    let mut client = served.client()?;
    let keyed = ClientCall {
        request_key: Some("k-1"),
        ..ClientCall::new("command.status", "{}")
    };
    let first = client.call(&keyed)?;
    let again = client.call(&keyed)?;
    // The result kept: the same call, its invocation included, not a second one.
    assert_eq!(first, again);
    let unkeyed = client.call(&ClientCall::new("command.status", "{}"))?;
    assert_ne!(unkeyed, first);
    // The link cut, a new connection takes its source back, and its keys with it.
    let source = client.source();
    drop(client);
    let mut back = served.client_as(&identity_of(source))?;
    assert!(back.resumed() && back.source() == source);
    assert_eq!(back.call(&keyed)?, first);
    // A source nobody held is not taken back: said, with a connection on a new source.
    let fresh = refused_resume(served.client_as(&identity_of(source + 100)))?;
    assert!(!fresh.resumed() && fresh.source() != source);
    // A source is taken back by the same kind alone: a terminal never takes an agent's, and
    // the source stays for the agent.
    drop(back);
    let terminal = ClientIdentity {
        resume: Some(source),
        terminal: true,
        ..ClientIdentity::default()
    };
    let other = refused_resume(served.client_as(&terminal))?;
    assert!(!other.resumed() && other.source() != source);
    let mut agent = served.client_as(&identity_of(source))?;
    assert!(agent.resumed() && agent.source() == source);
    assert_eq!(agent.call(&keyed)?, first);
    Ok(())
}

/// The connection of an attach whose source asked back was refused; an error otherwise.
fn refused_resume(attached: Result<LinkClient, LinkError>) -> Outcome<LinkClient> {
    match attached {
        Err(LinkError::ResumeRefused { client, .. }) => Ok(*client),
        other => Err(format!("{other:?}").into()),
    }
}

/// An agent that takes back the source `number`.
fn identity_of(number: u32) -> ClientIdentity {
    ClientIdentity {
        resume: Some(number),
        ..ClientIdentity::default()
    }
}

/// An endpoint of one place, taken by a connection that greeted: its socket, and the instant
/// its test turns at.
fn one_place_taken() -> Outcome<(Stepped, UnixStream, Instant)> {
    let settings = LinkSettings {
        max_connections: 1,
        ..LinkSettings::default()
    };
    let mut stepped = Stepped::open(settings)?;
    let start = Instant::now();
    let first = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    Ok((stepped, first, start))
}

#[test]
fn connections_past_the_bound_are_busy() -> Outcome {
    let (mut stepped, first, start) = one_place_taken()?;
    // Every place taken by a connection that greeted: the next one is refused at once, then
    // its writing ended, and it drains until its client goes.
    let mut second = stepped.raw()?;
    stepped.turn_until(start, |endpoint| {
        endpoint.handle().status().busy_refused == 1
    })?;
    refused_then_ended(&mut second, "command.busy")?;
    drained(&mut stepped, start, &second)?;
    // Its place given back, the next connection is taken.
    drop(first);
    stepped.turn_until(start, |endpoint| endpoint.handle().status().open == 0)?;
    let mut next = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    assert!(welcomed(&mut next).is_ok());
    Ok(())
}

#[test]
fn a_draining_connection_closes_at_its_deadline() -> Outcome {
    let (mut stepped, _first, start) = one_place_taken()?;
    // Refused, its client never ends its stream: it drains from the refusal on, until the
    // deadline of a greeting, reached by the clock of the test.
    let mut second = stepped.raw()?;
    stepped.turn_until(start, |endpoint| {
        endpoint.handle().status().busy_refused == 1
    })?;
    assert_eq!(stepped.endpoint.draining(), 1);
    let due = Duration::from_millis(u64::from(LinkSettings::default().greeting_timeout_ms));
    assert_eq!(stepped.endpoint.next_timeout(start), Some(due));
    stepped.turn_now(start + due)?;
    assert_eq!(stepped.endpoint.draining(), 0);
    refused_then_ended(&mut second, "command.busy")?;
    Ok(())
}

#[test]
fn draining_connections_stay_within_the_places() -> Outcome {
    let (mut stepped, _first, start) = one_place_taken()?;
    // Refused one after the other, none ending its stream: the oldest that drains is closed when
    // the next one comes, past the places.
    let mut refused = Vec::new();
    for count in 1..=3 {
        refused.push(stepped.raw()?);
        stepped.turn_until(start, |endpoint| {
            endpoint.handle().status().busy_refused == count
        })?;
        assert_eq!(stepped.endpoint.draining(), 1);
    }
    for stream in &mut refused {
        refused_then_ended(stream, "command.busy")?;
    }
    Ok(())
}

#[test]
fn a_refusal_past_the_bound_of_a_greeted_client_is_read() -> Outcome {
    let settings = LinkSettings {
        max_message_bytes: crate::MESSAGE_BYTES_LEAST,
        ..LinkSettings::default()
    };
    let bound = usize::try_from(settings.max_message_bytes)?;
    let past = usize::try_from(t3dd_base::KIB)?;
    let mut stepped = Stepped::open(settings)?;
    let start = Instant::now();
    let mut raw = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    welcomed(&mut raw)?;
    // A message of the bound and a KiB: far past the bound of a greeting. Its first KiB is read
    // whole, then refused; the bound left is drained, every byte written, never cut, and the
    // refusal is read.
    let mut first = u32::try_from(bound + past)?.to_be_bytes().to_vec();
    first.resize(first.len() + past, b' ');
    send_raw(&mut raw, &first)?;
    stepped.turn_until(start, |endpoint| endpoint.draining() == 1)?;
    let rest = vec![b' '; bound];
    let (refused, over) = while_turning(&mut stepped, &raw, start, move |raw| {
        send_raw(raw, &rest)?;
        let refused = read_raw(raw)?;
        Ok((refused, ended(raw)?))
    })?;
    refused_with(&refused, "command.limit_exceeded")?;
    assert!(over);
    // Read to the bound of its messages, the socket is closed.
    stepped.turn_until(start, |endpoint| endpoint.draining() == 0)?;
    Ok(())
}

#[test]
fn a_long_wait_holds_no_call_behind_it() -> Outcome {
    let served = serve(LinkSettings::default())?;
    // A call that waits, then a quick one, in one write: both read in the same turn, so that
    // the order of the answers never hangs on how long the machine takes between them.
    let (waiting, quick) = (1, 2);
    let mut raw = served.raw_greeted_then(|messages| {
        push_call(
            messages,
            waiting,
            "event.read",
            r#"{"topics":["job.finished"],"wait_ms":20}"#,
        );
        push_call(messages, quick, "command.status", "{}");
    })?;
    welcomed(&mut raw)?;
    let first = read_raw(&mut raw)?;
    assert!(matches!(
        wire::read_to_client(&first)?,
        ToClient::Answer { id, .. } if id == quick
    ));
    match wire::read_to_client(&read_raw(&mut raw)?)? {
        ToClient::Answer { id, envelope } if id == waiting => {
            assert_done(text(envelope)?);
        }
        other => return Err(format!("{other:?}").into()),
    }
    Ok(())
}

/// A connection whose buffers are the least, cut once its client leaves an answer unread for
/// `unread`, sent a greeting, then calls whose answers are far larger than the buffers, never
/// read: its socket and the instant it is blocked at, an answer waiting unread.
fn blocked_unread(unread: Duration) -> Outcome<(Stepped, UnixStream, Instant)> {
    let mut stepped = Stepped::open(small_buffers(u32::try_from(unread.as_millis())?))?;
    let raw = stepped.raw_greeted_then(|messages| {
        for id in 0..8 {
            push_call(messages, id, "command.get_catalog", r#"{"format":"full"}"#);
        }
    })?;
    // The fact: an answer waits unread, its deadline the bound of the setting.
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| {
        endpoint.next_timeout(start) == Some(unread)
    })?;
    assert_eq!(stepped.endpoint.handle().status().cut_slow, 0);
    Ok((stepped, raw, start))
}

/// Fixed (structure): how long a client of the tests of a cut may leave an answer unread.
const UNREAD: Duration = Duration::from_millis(10);

/// The answer of a call given as the endpoint stops reaches its client before the end of its
/// connection: the editor stops its entry point right after it answered the change of project. Faults
/// posed: the answers left in the queue of the registry as the loop ends, or in the buffer of the
/// connection → the client reads the end of the link.
#[test]
fn an_answer_given_as_the_endpoint_stops_is_read() -> Outcome {
    let (registry, main, _other) = two_tracks(TrackId::MAIN.to_raw() + 1)?;
    let start = Instant::now();
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let mut raw = stepped.raw_greeted_then(|sent| {
        push_call(sent, 1, "probe.step.run", r#"{"bytes":1}"#);
        push_call(sent, 2, "command.status", "{}");
    })?;
    stepped.turn_until(start, |_| readable(&raw))?;
    welcomed(&mut raw)?;
    // Answered at once, the first call waits for the boundary of its track.
    assert_eq!(answer_of(&read_raw(&mut raw)?)?.0, Some(2));
    // Its answer goes to the queue of the registry, no turn after it.
    registry.close_track_for_good(main, None);
    stepped.endpoint.close_all();
    assert_eq!(answer_of(&read_raw(&mut raw)?)?.0, Some(1));
    assert!(ended(&mut raw)?, "then the connection ends");
    Ok(())
}

#[test]
fn a_client_that_reads_nothing_is_cut() -> Outcome {
    let (mut stepped, mut raw, start) = blocked_unread(UNREAD)?;
    // The bound reached by the clock of the test: the connection is cut.
    stepped.turn_now(start + UNREAD)?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.cut_slow, status.open), (1, 0));
    // The client reads what was written, then the end.
    assert!(!ended(&mut raw)?);
    Ok(())
}

#[test]
fn a_client_gone_while_blocked_is_not_counted_cut() -> Outcome {
    let (mut stepped, raw, start) = blocked_unread(UNREAD)?;
    // The client goes before the bound: the next write finds it gone, never slow.
    drop(raw);
    stepped.turn_now(start + UNREAD)?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.cut_slow, status.open), (0, 0));
    Ok(())
}

#[test]
fn malformed_messages_are_refused_and_the_host_goes_on() -> Outcome {
    let served = serve(LinkSettings::default())?;
    let mut raw = served.raw()?;
    // A call before any greeting: refused, and the connection ends.
    let mut call = Vec::new();
    push_call(&mut call, 3, "command.status", "{}");
    send_raw(&mut raw, &call)?;
    let (id, _) = refused_then_ended(&mut raw, "command.invalid_arguments")?;
    assert_eq!(id, Some(3));
    // Greeted, each malformed message is refused by its code, and the connection goes on.
    let mut raw = served.raw_greeted()?;
    welcomed(&mut raw)?;
    let mut bad = Vec::new();
    for body in [
        &b"not json"[..],
        b"[1,2]",
        br#"{"kind":"dance"}"#,
        br#"{"kind":"call","name":"x"}"#,
    ] {
        wire::prefix(&mut bad, u32::try_from(body.len())?);
        bad.extend_from_slice(body);
    }
    let mut not_text = br#"{"kind":"call","id":9,"name":"command.status"}"#.to_vec();
    not_text.extend_from_slice(b"\n\xff\xfe");
    wire::prefix(&mut bad, u32::try_from(not_text.len())?);
    bad.extend_from_slice(&not_text);
    send_raw(&mut raw, &bad)?;
    for _ in 0..5 {
        refused_with(&read_raw(&mut raw)?, "command.invalid_arguments")?;
    }
    send_raw(&mut raw, &call)?;
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Answer { id: 3, .. }
    ));
    // A message longer than the bound: refused before it is read, and the connection ends.
    let mut long = Vec::new();
    wire::prefix(&mut long, u32::MAX);
    send_raw(&mut raw, &long)?;
    refused_then_ended(&mut raw, "command.limit_exceeded")?;
    // Six messages that could not be read; the call before the greeting was read, and refused.
    assert_eq!(served.handle.status().malformed, 6);
    // The host still serves.
    served
        .client()?
        .call(&ClientCall::new("command.status", "{}"))?;
    Ok(())
}

#[test]
fn the_scopes_of_a_connection_follow_the_settings() {
    use t3dd_command::Effect;

    let settings = LinkSettings::default();
    let agent = settings.grants_of(false);
    assert!(agent.grants(Effect::Edit) && agent.confirms(Effect::Destroy));
    assert!(!agent.admin() && !agent.approve());
    let terminal = settings.grants_of(true);
    assert!(terminal.admin() && terminal.approve() && terminal.confirms(Effect::External));
    // `approve` never comes with a connection out of a terminal: its list cannot name it.
    let all = LinkSettings {
        grants: t3dd_settings::SettingList::of(&[
            crate::LinkScope::Admin,
            crate::LinkScope::Destroy,
        ]),
        ..LinkSettings::default()
    };
    let agent = all.grants_of(false);
    assert!(agent.admin() && agent.grants(Effect::Destroy) && !agent.approve());
}

/// Each scope and each class, alone in its list, makes the round trip of the word of the scopes
/// — its bit set from the settings, the word carried as its bits as the loop reads it — to the
/// scopes of the connection it is meant for, and of no other; the eight scopes of a terminal
/// together, every bit of their list, too.
#[test]
fn each_scope_alone_makes_the_round_trip_of_the_word() {
    use t3dd_command::{Effect, Grants};
    use t3dd_settings::SettingList;

    use crate::settings::ScopeWord;
    use crate::{LinkClass, LinkScope, TerminalScope};

    let none = LinkSettings {
        grants: SettingList::of(&[]),
        terminal_grants: SettingList::of(&[]),
        confirm_classes: SettingList::of(&[]),
        ..LinkSettings::default()
    };
    let carried = |settings: &LinkSettings, terminal: bool| {
        ScopeWord::from_bits(ScopeWord::of(settings).bits()).grants(terminal)
    };
    assert_eq!(carried(&none, false), Grants::NONE);
    assert_eq!(carried(&none, true), Grants::NONE);
    let link_scopes = [
        (LinkScope::Observe, Grants::NONE.grant(Effect::Observe)),
        (LinkScope::Control, Grants::NONE.grant(Effect::Control)),
        (LinkScope::Edit, Grants::NONE.grant(Effect::Edit)),
        (LinkScope::Persist, Grants::NONE.grant(Effect::Persist)),
        (LinkScope::Destroy, Grants::NONE.grant(Effect::Destroy)),
        (LinkScope::External, Grants::NONE.grant(Effect::External)),
        (LinkScope::Admin, Grants::NONE.grant_admin()),
    ];
    for (scope, granted) in link_scopes {
        let settings = LinkSettings {
            grants: SettingList::of(&[scope]),
            ..none.clone()
        };
        assert_eq!(carried(&settings, false), granted, "{scope:?}");
        assert_eq!(carried(&settings, true), Grants::NONE, "{scope:?}");
    }
    let terminal_scopes = [
        (TerminalScope::Observe, Grants::NONE.grant(Effect::Observe)),
        (TerminalScope::Control, Grants::NONE.grant(Effect::Control)),
        (TerminalScope::Edit, Grants::NONE.grant(Effect::Edit)),
        (TerminalScope::Persist, Grants::NONE.grant(Effect::Persist)),
        (TerminalScope::Destroy, Grants::NONE.grant(Effect::Destroy)),
        (
            TerminalScope::External,
            Grants::NONE.grant(Effect::External),
        ),
        (TerminalScope::Admin, Grants::NONE.grant_admin()),
        (TerminalScope::Approve, Grants::NONE.grant_approve()),
    ];
    for (scope, granted) in terminal_scopes {
        let settings = LinkSettings {
            terminal_grants: SettingList::of(&[scope]),
            ..none.clone()
        };
        assert_eq!(carried(&settings, true), granted, "{scope:?}");
        assert_eq!(carried(&settings, false), Grants::NONE, "{scope:?}");
    }
    let every_terminal_scope = LinkSettings {
        terminal_grants: SettingList::of(&terminal_scopes.map(|(scope, _)| scope)),
        ..none.clone()
    };
    let everything = Grants::NONE.grant_all().grant_admin().grant_approve();
    assert_eq!(carried(&every_terminal_scope, true), everything);
    assert_eq!(carried(&every_terminal_scope, false), Grants::NONE);
    let classes = [
        (LinkClass::Observe, Effect::Observe),
        (LinkClass::Control, Effect::Control),
        (LinkClass::Edit, Effect::Edit),
        (LinkClass::Persist, Effect::Persist),
        (LinkClass::Destroy, Effect::Destroy),
        (LinkClass::External, Effect::External),
    ];
    for (class, effect) in classes {
        let settings = LinkSettings {
            confirm_classes: SettingList::of(&[class]),
            ..none.clone()
        };
        let confirmed = Grants::NONE.under_confirmation(effect);
        assert_eq!(carried(&settings, false), confirmed, "{class:?}");
        assert_eq!(carried(&settings, true), confirmed, "{class:?}");
    }
}

#[test]
fn link_settings_are_declared_whole() -> Outcome {
    use t3dd_settings::{
        DefaultRule, FactSet, FactValue, FactView, ReloadTarget, SettingSetValue as _,
        SettingValue, TakesEffect,
    };

    let decl = LinkSettings::default().decl();
    // The check of the set is the one of the buffers, wired by the derivation.
    let check = decl.check.ok_or("the set has a check")?;
    let hole = LinkSettings {
        socket_buffer_bytes: 1,
        ..LinkSettings::default()
    };
    assert!(
        check(&hole)
            .is_err_and(|refused| refused.settings == [LinkSettings::SOCKET_BUFFER_BYTES_NAME])
    );
    assert!(check(&LinkSettings::default()).is_ok());
    // Three settings wait for the module to start again; the others take effect while it serves.
    let reloads = [
        LinkSettings::SOCKET_DIR_NAME,
        LinkSettings::LOCAL_TRANSPORT_NAME,
        LinkSettings::MAX_MESSAGE_BYTES_NAME,
    ];
    for setting in decl.settings {
        let reload = matches!(
            setting.takes_effect,
            TakesEffect::Reload {
                target: ReloadTarget::Module,
                ..
            }
        );
        assert_eq!(reload, reloads.contains(&setting.name), "{}", setting.name);
    }
    // The private folder: `t3dd` under the folder of run of the user, empty without it.
    let socket_dir = decl
        .settings
        .iter()
        .find(|setting| setting.name == LinkSettings::SOCKET_DIR_NAME)
        .ok_or("link.socket_dir is declared")?;
    let DefaultRule::Derived { rule, reads } = socket_dir.default else {
        return Err("the default of link.socket_dir is derived".into());
    };
    let mut facts = FactSet::new();
    assert_eq!(
        rule(&FactView::of_facts(&facts, reads)),
        SettingValue::Text(Box::from(""))
    );
    let run = "/run/user/7";
    facts.set(
        t3dd_settings::fact_names::USER_RUNTIME_DIR,
        FactValue::Text(Box::from(run)),
    );
    assert_eq!(
        rule(&FactView::of_facts(&facts, reads)),
        SettingValue::Text(
            format!("{run}/{}", t3dd_user_folders::ENGINE_USER_FOLDER).into_boxed_str()
        )
    );
    Ok(())
}

#[test]
fn a_size_of_buffer_below_the_least_is_refused() {
    let refused = |bytes| {
        let settings = LinkSettings {
            socket_buffer_bytes: bytes,
            ..LinkSettings::default()
        };
        crate::settings::buffers_valid(&settings).is_err()
    };
    assert!(!refused(0));
    assert!(refused(1));
    assert!(refused(crate::SOCKET_BUFFER_LEAST - 1));
    assert!(!refused(crate::SOCKET_BUFFER_LEAST));
}

#[test]
fn a_client_that_ends_its_input_still_gets_its_answers() -> Outcome {
    let served = serve(LinkSettings::default())?;
    let mut raw = served.raw_greeted_then(|messages| {
        push_call(messages, 5, "command.status", "{}");
    })?;
    raw.shutdown(std::net::Shutdown::Write)?;
    welcomed(&mut raw)?;
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Answer { id: 5, .. }
    ));
    // Answered, the connection ends.
    assert!(ended(&mut raw)?);
    Ok(())
}
