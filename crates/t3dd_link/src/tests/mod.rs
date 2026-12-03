//! The tests of the endpoint, over a real registry in the process: each serves on a thread of
//! its own, in a folder of its own under the temporary folder of the system, and leaves
//! nothing behind (the endpoint removes its files, the folder goes with the test).

use std::error::Error;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use t3dd_base::{HostKind, HostProfile, SessionSeed, TrackId};
use t3dd_command::{
    Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder, ShippedOutput,
};
use t3dd_ecs::{EcsFacts, EcsRules, TypeRegistry, World};
use t3dd_module::{RunningModule, ServiceContext};
use t3dd_settings::FieldBits;

use crate::private::Scratch;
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

type Outcome = Result<(), Box<dyn Error>>;

/// Fixed (structure): a read that never waits for ever: a test that fails fails, it does not
/// hang. Not a measure: every test waits for a fact, this bounds a fact that never comes.
const READ_GUARD: Duration = Duration::from_secs(30);

/// Fixed (structure): how long a call of a job of the tests waits for it: past every deadline
/// the clock of a test reaches, and past the time a test takes, so that its answer is the end
/// of its job.
const WAITS_FOR_ITS_JOB_MS: u32 = 60_000;

/// Fixed (structure): the events one turn of a test takes at most.
const EVENTS_OF_A_TURN: usize = 16;

/// The number of the next folder of a test.
static FOLDERS: AtomicU32 = AtomicU32::new(0);

/// The track of the tests.
const TRACK: TrackId = TrackId::from_raw(0);

/// A world of the main track, empty.
fn world() -> Result<World, Box<dyn Error>> {
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    Ok(World::new(&TypeRegistry::new().freeze()?, &rules)?)
}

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
    fn over(endpoint: &Endpoint) -> Result<Self, Box<dyn Error>> {
        Ok(Self {
            running: crate::module::running_over(endpoint.handle()),
            world: world()?,
            every: FieldBits::all(LinkSettings::DECL.settings.len()),
        })
    }

    /// Tells the module that `link.*` holds `settings`, every field marked.
    fn tell(&mut self, settings: &LinkSettings) {
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut self.world,
        };
        self.running
            .settings_changed(LinkSettings::DECL, &self.every, settings, &mut ctx);
    }
}

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x4),
        steps_per_second: 120,
        project_fingerprint: 0x0c4,
    }
}

/// The settings of the commands of the tests: those of their rules, a gibibyte of memory.
fn command_settings() -> CommandSettingsValues {
    CommandSettingsValues::with_rules(None, 1 << 30)
}

/// A registry of the foundation alone, its waker of the endpoint to install.
fn registry() -> Result<Arc<Registry>, Box<dyn Error>> {
    registry_of(None)
}

/// A registry of the foundation alone, named `project` by the facade when one is given, its
/// waker of the endpoint to install.
fn registry_of(project: Option<&str>) -> Result<Arc<Registry>, Box<dyn Error>> {
    let mut builder = RegistryBuilder::new(&[], &command_settings(), host());
    builder.add_set(&t3dd_command::CORE_SET)?;
    if let Some(name) = project {
        builder.project(name);
    }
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
    _scratch: Scratch,
}

impl Served {
    /// Stops the endpoint and gives what its loop gave back.
    fn stop(&mut self) -> Result<(), Box<dyn Error>> {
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
    fn raw(&self) -> Result<UnixStream, Box<dyn Error>> {
        raw(&self.announcement)
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _stopped = self.stop();
    }
}

/// A raw socket to the host of `announcement`, its reads bounded.
fn raw(announcement: &HostAnnouncement) -> Result<UnixStream, Box<dyn Error>> {
    let AnnouncedTransport::Unix(path) = &announcement.transport else {
        return Err("the host of the tests listens on a socket of the Unix domain".into());
    };
    let stream = UnixStream::connect(path)?;
    match stream.set_read_timeout(Some(READ_GUARD)) {
        Ok(()) => Ok(stream),
        // A socket the host already closed refuses a bound on some systems; a read of it ends
        // at once.
        Err(error) if error.kind() == std::io::ErrorKind::InvalidInput => Ok(stream),
        Err(error) => Err(error.into()),
    }
}

/// An endpoint opened for a test: the doorbell its loop is borrowed from, and the folder of the
/// test, which goes with it.
struct Opened {
    endpoint: Endpoint,
    doorbell: LinkDoorbell,
    scratch: Scratch,
}

/// Opens an endpoint of `registry` with `settings`, its folder set to one of the test's own,
/// its loop borrowed from a doorbell of its own, whose waker the registry holds.
fn open(registry: Arc<Registry>, settings: LinkSettings) -> Result<Opened, Box<dyn Error>> {
    let scratch = new_folder("e")?;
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
    scratch: &Scratch,
) -> Result<Endpoint, Box<dyn Error>> {
    Ok(Endpoint::open_in(
        registry,
        &settings_in(scratch, settings)?,
        &description(),
        doorbell,
        &scratch.0,
    )?)
}

/// A new folder of a test, named `kind` and a number of its own, which goes with the test.
fn new_folder(kind: &str) -> Result<Scratch, Box<dyn Error>> {
    Ok(Scratch::new(&format!(
        "{kind}{}",
        FOLDERS.fetch_add(1, Ordering::Relaxed)
    ))?)
}

/// `settings`, their folder set to the private folder of the endpoint of a test in `scratch`.
fn settings_in(scratch: &Scratch, settings: LinkSettings) -> Result<LinkSettings, Box<dyn Error>> {
    Ok(LinkSettings {
        socket_dir: private_dir(scratch)
            .to_str()
            .ok_or("the temporary folder is not text")?
            .to_owned(),
        ..settings
    })
}

/// The host the endpoints of the tests describe.
fn description() -> HostDescription {
    HostDescription {
        kind: "game".to_owned(),
        project: "demo".to_owned(),
    }
}

/// The private folder of the endpoint of a test in `scratch`.
fn private_dir(scratch: &Scratch) -> PathBuf {
    scratch.0.join(crate::ENGINE_SUBDIR)
}

/// The announcement an endpoint wrote in the private folder `dir`, read from its file.
fn announced_in(dir: &std::path::Path) -> Result<HostAnnouncement, Box<dyn Error>> {
    let path = dir.join(format!("h{}.json", std::process::id()));
    Ok(HostAnnouncement::read(&path)?)
}

/// Serves `registry` with `settings` (its folder set to one of the test's own), after `adjust`
/// had its say on the endpoint opened.
fn serve_with(
    registry: Arc<Registry>,
    settings: LinkSettings,
    adjust: impl FnOnce(&mut Endpoint),
) -> Result<Served, Box<dyn Error>> {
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
    scratch: Scratch,
}

impl Stepped {
    /// An endpoint of a registry of the foundation with `settings`, not served.
    fn open(settings: LinkSettings) -> Result<Self, Box<dyn Error>> {
        Self::open_on(registry()?, settings)
    }

    /// An endpoint of `registry` with `settings`, not served.
    fn open_on(registry: Arc<Registry>, settings: LinkSettings) -> Result<Self, Box<dyn Error>> {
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
    fn raw(&self) -> Result<UnixStream, Box<dyn Error>> {
        raw(self.endpoint.announcement())
    }

    /// The announcement its endpoint wrote, read from its file.
    fn announced(&self) -> Result<HostAnnouncement, Box<dyn Error>> {
        announced_in(&private_dir(&self.scratch))
    }

    /// The endpoint of the next life, as a switch-on after a switch-off makes it: this one
    /// ended, the next opened with `settings` on `registry`, the same doorbell and folder.
    fn restarted(
        self,
        registry: Arc<Registry>,
        settings: LinkSettings,
    ) -> Result<Self, Box<dyn Error>> {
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
fn serve(settings: LinkSettings) -> Result<Served, Box<dyn Error>> {
    serve_with(registry()?, settings, |_| {})
}

/// The text of an envelope.
fn text(envelope: &[u8]) -> Result<&str, Box<dyn Error>> {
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
) -> Result<
    (
        Arc<Registry>,
        t3dd_command::TrackCommands,
        t3dd_command::TrackCommands,
    ),
    Box<dyn Error>,
> {
    let mut settings = command_settings();
    settings.inbound_capacity = TRACK_PLACES;
    let (registry, _jobs) = probe::registry_with(&settings)?;
    let rate = core::num::NonZeroU32::new(host().steps_per_second).ok_or("a rate")?;
    let limits = t3dd_command::PlayLimits::with_rules(rate);
    let main = registry.open_track(t3dd_command::MAIN_TRACK, &limits)?;
    let second = registry.open_track(t3dd_base::TrackId::from_raw(other), &limits)?;
    Ok((registry, main, second))
}

/// How many game actions the inbound queue of `track` still takes: a new connection asks it
/// `TRACK_PLACES`, and each past the places left is refused `busy` at once.
fn places_left(stepped: &mut Stepped, start: Instant, track: u16) -> Result<u64, Box<dyn Error>> {
    let asked = u64::from(TRACK_PLACES);
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    for id in 0..asked {
        push_call_with(&mut sent, id, "probe.step.run", r#"{"bytes":1}"#, |call| {
            call.track = Some(track);
        });
    }
    push_call(&mut sent, asked, "command.status", "{}");
    send_raw(&mut raw, &sent)?;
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
    _scratch: Scratch,
}

impl PlayedHost {
    /// A host whose announcement bounds a message by `most`, in the folder `name`.
    fn new(name: &str, most: u64) -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new(name)?;
        let socket = scratch.0.join("h.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket)?;
        let announcement = HostAnnouncement {
            wire: WIRE.to_owned(),
            pid: std::process::id(),
            host: "game".to_owned(),
            project: "demo".to_owned(),
            transport: AnnouncedTransport::Unix(socket),
            token_file: scratch.0.join("h.token"),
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
    wire::write_welcome(&mut out, 1, false, 1);
    send_raw(stream, &out)
}

/// Reads the welcome of a raw socket: the number of its source, and whether it was taken back.
fn welcomed(stream: &mut impl std::io::Read) -> Result<(u32, bool), Box<dyn Error>> {
    match wire::read_to_client(&read_raw(stream)?)? {
        ToClient::Welcome {
            source, resumed, ..
        } => Ok((source, resumed)),
        other => Err(format!("{other:?}").into()),
    }
}

/// What `message` says: the call it answers, and its envelope, or the code and the text of its
/// refusal.
fn answer_of(message: &[u8]) -> Result<(Option<u64>, String), Box<dyn Error>> {
    match wire::read_to_client(message)? {
        ToClient::Answer { id, envelope } => Ok((Some(id), text(envelope)?.to_owned())),
        ToClient::Refused { id, code, message } => Ok((id, format!("{code}: {message}"))),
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
) -> Result<usize, Box<dyn Error>> {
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
) -> Result<usize, Box<dyn Error>> {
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

/// Waits on this thread while `still` holds, for what another thread does: an error that says
/// `never` once the guard of a read is spent.
fn wait_while(mut still: impl FnMut() -> bool, never: &str) -> Outcome {
    let give_up = Instant::now() + READ_GUARD;
    while still() {
        if Instant::now() >= give_up {
            return Err(never.into());
        }
        std::thread::yield_now();
    }
    Ok(())
}

/// The messages of the channel of the link numbered past `after`, read once the journal took
/// every record written so far (other tests of the process write to it too): an error when it
/// has not within the guard of a read, or when records were lost before the read.
fn link_messages_after(after: u64) -> Result<Vec<String>, Box<dyn Error>> {
    /// What a read of the journal keeps: the text of each message.
    struct Messages(Vec<String>);

    impl t3dd_journal::JournalSink for Messages {
        fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
            let mut message = String::new();
            if entry.write_message(&mut message).is_ok() {
                self.0.push(message);
            }
        }

        fn gap(&mut self, _gap: &t3dd_journal::JournalGap) {}
    }

    wait_while(
        || t3dd_journal::drain().busy || t3dd_journal::any_ring_pending(),
        "the journal never took every record",
    )?;
    let filter = t3dd_journal::JournalFilter {
        channel: Some(crate::CHANNEL),
        ..t3dd_journal::JournalFilter::ALL
    };
    let mut messages = Messages(Vec::new());
    let read = t3dd_journal::read_after(after, &filter, &mut messages);
    if read.missed > 0 {
        return Err(format!("{} records were lost before the read", read.missed).into());
    }
    Ok(messages.0)
}

/// Does `exchange` on `raw`, on a thread of its own while the endpoint turns at `start`, which
/// the thread wakes once done: what it gives back. A message longer than the buffers is written
/// or read while the endpoint reads or writes it.
fn while_turning<T: Send + 'static>(
    stepped: &mut Stepped,
    raw: &UnixStream,
    start: Instant,
    exchange: impl FnOnce(&mut UnixStream) -> std::io::Result<T> + Send + 'static,
) -> Result<T, Box<dyn Error>> {
    while_turning_watched(stepped, raw, start, exchange, |_| {})
}

/// [`while_turning`], `watch` given the endpoint between every two turns.
fn while_turning_watched<T: Send + 'static>(
    stepped: &mut Stepped,
    raw: &UnixStream,
    start: Instant,
    exchange: impl FnOnce(&mut UnixStream) -> std::io::Result<T> + Send + 'static,
    watch: impl Fn(&Endpoint),
) -> Result<T, Box<dyn Error>> {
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
    let announcement_file = dir.join(format!("h{}.json", std::process::id()));
    for file in [&socket, &served.announcement.token_file, &announcement_file] {
        assert_eq!(mode(file)?, 0o600, "{}", file.display());
    }
    // The announcement read from its file is the one written, and holds no token.
    let read = HostAnnouncement::read(&announcement_file)?;
    assert_eq!(read, served.announcement);
    assert!(!std::fs::read_to_string(&announcement_file)?.contains(&served.token.to_text()));
    let mut client = served.client()?;
    let envelope = client.call(&ClientCall::new("session.info", "{}"))?;
    assert!(
        text(&envelope)?.contains("\"status\":\"done\""),
        "{}",
        text(&envelope)?
    );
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
    let answer = read_raw(&mut raw)?;
    assert!(matches!(
        wire::read_to_client(&answer)?,
        ToClient::Refused { code, .. } if code == "command.invalid_arguments"
    ));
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
fn refused_resume(attached: Result<LinkClient, LinkError>) -> Result<LinkClient, Box<dyn Error>> {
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
fn one_place_taken() -> Result<(Stepped, UnixStream, Instant), Box<dyn Error>> {
    let settings = LinkSettings {
        max_connections: 1,
        ..LinkSettings::default()
    };
    let mut stepped = Stepped::open(settings)?;
    let start = Instant::now();
    let mut first = stepped.raw()?;
    send_raw(&mut first, &hello(&stepped.token))?;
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
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut second)?)?,
        ToClient::Refused { code, .. } if code == "command.busy"
    ));
    assert!(ended(&mut second)?);
    second.shutdown(std::net::Shutdown::Write)?;
    stepped.turn_until(start, |endpoint| endpoint.draining() == 0)?;
    // Its place given back, the next connection is taken.
    drop(first);
    stepped.turn_until(start, |endpoint| endpoint.handle().status().open == 0)?;
    let mut next = stepped.raw()?;
    send_raw(&mut next, &hello(&stepped.token))?;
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
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut second)?)?,
        ToClient::Refused { code, .. } if code == "command.busy"
    ));
    assert!(ended(&mut second)?);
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
        read_raw(stream)?;
        assert!(ended(stream)?);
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
    let mut raw = stepped.raw()?;
    send_raw(&mut raw, &hello(&stepped.token))?;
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
    assert!(matches!(
        wire::read_to_client(&refused)?,
        ToClient::Refused { code, .. } if code == "command.limit_exceeded"
    ));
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
    let mut raw = served.raw()?;
    let mut messages = hello(&served.token);
    let (waiting, quick) = (1, 2);
    push_call(
        &mut messages,
        waiting,
        "event.read",
        r#"{"topics":["job.finished"],"wait_ms":20}"#,
    );
    push_call(&mut messages, quick, "command.status", "{}");
    send_raw(&mut raw, &messages)?;
    welcomed(&mut raw)?;
    let first = read_raw(&mut raw)?;
    assert!(matches!(
        wire::read_to_client(&first)?,
        ToClient::Answer { id, .. } if id == quick
    ));
    match wire::read_to_client(&read_raw(&mut raw)?)? {
        ToClient::Answer { id, envelope } if id == waiting => {
            assert!(
                text(envelope)?.contains("\"status\":\"done\""),
                "{}",
                text(envelope)?
            );
        }
        other => return Err(format!("{other:?}").into()),
    }
    Ok(())
}

/// A connection whose buffers are the least, cut once its client leaves an answer unread for
/// `unread`, sent a greeting, then calls whose answers are far larger than the buffers, never
/// read: its socket and the instant it is blocked at, an answer waiting unread.
fn blocked_unread(unread: Duration) -> Result<(Stepped, UnixStream, Instant), Box<dyn Error>> {
    let mut stepped = Stepped::open(small_buffers(u32::try_from(unread.as_millis())?))?;
    let mut raw = stepped.raw()?;
    let mut messages = hello(&stepped.token);
    for id in 0..8 {
        push_call(
            &mut messages,
            id,
            "command.get_catalog",
            r#"{"format":"full"}"#,
        );
    }
    send_raw(&mut raw, &messages)?;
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
    let answer = read_raw(&mut raw)?;
    assert!(matches!(
        wire::read_to_client(&answer)?,
        ToClient::Refused { id: Some(3), code, .. } if code == "command.invalid_arguments"
    ));
    assert!(ended(&mut raw)?);
    // Greeted, each malformed message is refused by its code, and the connection goes on.
    let mut raw = served.raw()?;
    send_raw(&mut raw, &hello(&served.token))?;
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Welcome { .. }
    ));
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
        assert!(matches!(
            wire::read_to_client(&read_raw(&mut raw)?)?,
            ToClient::Refused { code, .. } if code == "command.invalid_arguments"
        ));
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
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Refused { code, .. } if code == "command.limit_exceeded"
    ));
    assert!(ended(&mut raw)?);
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
    let everything = Grants::NONE
        .grant(Effect::Observe)
        .grant(Effect::Control)
        .grant(Effect::Edit)
        .grant(Effect::Persist)
        .grant(Effect::Destroy)
        .grant(Effect::External)
        .grant_admin()
        .grant_approve();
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
    assert!(check(&hole).is_err_and(|refused| refused.settings == ["link.socket_buffer_bytes"]));
    assert!(check(&LinkSettings::default()).is_ok());
    // Three settings wait for the module to start again; the others take effect while it serves.
    let reloads = [
        "link.socket_dir",
        "link.local_transport",
        "link.max_message_bytes",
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
        .find(|setting| setting.name == "link.socket_dir")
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
        SettingValue::Text(format!("{run}/{}", crate::ENGINE_SUBDIR).into_boxed_str())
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
    let mut raw = served.raw()?;
    let mut messages = hello(&served.token);
    push_call(&mut messages, 5, "command.status", "{}");
    send_raw(&mut raw, &messages)?;
    raw.shutdown(std::net::Shutdown::Write)?;
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Welcome { .. }
    ));
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Answer { id: 5, .. }
    ));
    // Answered, the connection ends.
    assert!(ended(&mut raw)?);
    Ok(())
}
