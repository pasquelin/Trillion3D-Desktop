//! What the tests of the editor share, written once: the look and the text of the controls as the
//! editor makes them, with what it reads of the system. What the controls' own kit makes as the
//! editor would (a click) is taken from it (`t3dd_controls::widgets::test_kit`, opened by the
//! option `test-support`), never written again here.

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_controls::settings::{LookValues, TextValues};
use t3dd_controls::text::Text;
use t3dd_controls::widgets::Look;

/// The look of the chart at `scale`: the default values, with what the editor makes of macOS when
/// the tests, which make no window, read nothing of it: the buttons of a window in its head, its
/// bar of title at the height of the default of the system.
pub(crate) fn look(scale: f64) -> Look {
    let system = crate::panes::system_look_of(crate::panes::MACOS_HEAD, None);
    Look::chart(&LookValues::default(), &system, scale)
}

/// The text of the font the editor reads by default, the sans-serif of the system asked by its
/// generic family, made with the default values, not yet made ready for a density; the font of
/// dots where none is found.
pub(crate) fn loaded() -> Text {
    Text::load(None, &TextValues::default())
}

/// Every file under `folder`, its sub-folders included.
pub(crate) fn files_under(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}

/// The text of the font the editor reads by default, made ready for `scale`.
pub(crate) fn text(scale: f64) -> Text {
    let mut text = loaded();
    text.prepare(scale);
    text
}

/// The engine's settings of an editor without a host, every value at its declared default and no
/// line of the engine: what a test that writes no setting runs on.
pub(crate) fn settings() -> crate::engine_settings::EngineSettings {
    crate::engine_settings::EngineSettings::without_host(String::new())
}

/// The registry of the commands and the session of the editor over the world of the opening and a
/// swarm of `boxes` boxes, every setting at its default, without a host of the engine: the one
/// opening of the tests that write no setting of the engine.
pub(crate) fn opened(boxes: u64) -> (crate::session::Host, crate::session::Session) {
    opened_on(settings(), boxes)
}

/// Takes the limit of time off the boundaries of `host`: an interruption of a loaded machine
/// never puts a call off to the next image (request 240).
pub(crate) fn without_time_limit(host: &mut crate::session::Host) {
    host.set_budget(t3dd_command::BoundaryBudget {
        budget_permille: 0,
        ..host.budget()
    });
}

/// The registry of the commands and the session of the editor over the world of the opening and a
/// swarm of `boxes` boxes, on `settings`.
pub(crate) fn opened_on(
    settings: crate::engine_settings::EngineSettings,
    boxes: u64,
) -> (crate::session::Host, crate::session::Session) {
    let swarm = match crate::swarm::Swarm::new(boxes, Some(TEST_RATE_HZ)) {
        Ok(swarm) => swarm,
        Err(error) => panic!("a world: {error}"),
    };
    let rate = crate::session::StepRate {
        hz: TEST_RATE_HZ,
        follows_assumed: false,
    };
    match crate::session::Host::open(
        swarm,
        (rate, settings),
        None,
        &crate::engine_host::HostWake::new(),
    ) {
        Ok(opened) => opened,
        Err(error) => panic!("the registry: {error}"),
    }
}

/// Plays `action` through `host`, taken at once, then applies it at the next boundary of
/// `session`: the name of its command and its first answer, when it has one.
pub(crate) fn answered(
    host: &mut crate::session::Host,
    session: &mut crate::session::Session,
    action: crate::command::Action,
) -> (&'static str, Option<Box<t3dd_command::Envelope>>) {
    let (name, refused) = host.play(action, false);
    assert!(refused.is_none(), "{name} taken");
    host.boundary(session);
    (name, host.answer())
}

/// Plays `action` as [`answered`] does: the status of its first answer, when it has one.
pub(crate) fn played(
    host: &mut crate::session::Host,
    session: &mut crate::session::Session,
    action: crate::command::Action,
) -> Option<t3dd_command::Status> {
    answered(host, session, action)
        .1
        .map(|envelope| envelope.status)
}

/// The entity chosen in `session`, as the making of a box leaves it.
pub(crate) fn chosen(session: &crate::session::Session) -> t3dd_ecs::EntityHandle {
    match session.editor.kept().selection.lead() {
        Some(entity) => entity,
        None => panic!("the entity made is chosen"),
    }
}

/// A box made by its action through `host`, applied in `session`: the entity, chosen.
pub(crate) fn box_made(
    host: &mut crate::session::Host,
    session: &mut crate::session::Session,
) -> t3dd_ecs::EntityHandle {
    played(host, session, crate::command::Action::CreateBox);
    chosen(session)
}

/// The first entity of the world of `session` that `pick` takes, with what is seen of it; the test
/// that calls it fails, at its own line and saying `what` it looked for, when there is none.
#[track_caller]
pub(crate) fn first_entity(
    session: &mut crate::session::Session,
    what: &str,
    pick: impl Fn(&crate::swarm::Seen) -> bool,
) -> (t3dd_ecs::EntityHandle, crate::swarm::Seen) {
    let mut first = None;
    let walked = session.swarm.visit(|entity, seen| {
        if first.is_none() && pick(&seen) {
            first = Some((entity, seen));
        }
    });
    match (walked, first) {
        (Ok(()), Some(first)) => first,
        (walked, _) => panic!("{what}: {walked:?}"),
    }
}

/// The editor at its opening laid at `scale` pixels a point in a window of 1440 by 900 points, and
/// what paints its frame there: the text and the look at that scale, a canvas of that size, the
/// places of what is drawn.
pub(crate) struct OpeningFrame {
    editor: crate::session::Editor,
    pub(crate) zones: crate::editor::Zones,
    text: Text,
    scale: f64,
    pub(crate) canvas: t3dd_controls::canvas::Canvas,
    pub(crate) ui: crate::ui::Ui,
    pub(crate) inputs: crate::ui::Inputs,
    readout: crate::readout::Words,
}

/// The editor at its opening laid at `scale` pixels a point in a window of 1440 by 900 points:
/// the editor, the size of the window in pixels, its zones.
pub(crate) fn opening_layout(
    scale: f64,
) -> (crate::session::Editor, (u32, u32), crate::editor::Zones) {
    let editor = crate::session::Editor::new(crate::history::DEPTH);
    let size = ((1440.0 * scale) as u32, (900.0 * scale) as u32);
    let zones = crate::editor::arrange(size, scale, &editor, crate::editor::Sizes::opening());
    (editor, size, zones)
}

impl OpeningFrame {
    /// The editor at its opening and what paints its frame, at `scale` pixels a point.
    pub(crate) fn new(scale: f64) -> Self {
        let (_, size, _) = opening_layout(scale);
        Self::sized(size, scale)
    }

    /// The editor at its opening and what paints its frame, in a window of `size` pixels at `scale`
    /// pixels a point.
    pub(crate) fn sized(size: (u32, u32), scale: f64) -> Self {
        let editor = crate::session::Editor::new(crate::history::DEPTH);
        let zones = crate::editor::arrange(size, scale, &editor, crate::editor::Sizes::opening());
        let mut inputs = crate::ui::Inputs::new();
        inputs.look = look(scale);
        Self {
            editor,
            zones,
            text: text(scale),
            scale,
            canvas: t3dd_controls::widgets::test_kit::canvas(size.0, size.1),
            ui: crate::ui::Ui::new(),
            inputs,
            readout: crate::readout::Words::default(),
        }
    }

    /// What paints the frame, in French, and what the frame shows of the project: a project and a
    /// scene of example, no count, the entry point of the host closed.
    pub(crate) fn paint(&mut self) -> (crate::ui::Paint<'_>, crate::shell::FrameState<'_>) {
        let Self {
            editor,
            text,
            scale,
            canvas,
            ui,
            inputs,
            readout,
            ..
        } = self;
        let paint = crate::ui::Paint {
            canvas,
            text,
            scale: *scale,
            language: crate::labels::Language::French,
            ui,
            inputs,
        };
        let state = crate::shell::FrameState {
            editor,
            project: "sample-project",
            scene: "Main",
            counts: "",
            link_open: false,
            accord: false,
            buttons: None,
            readout,
        };
        (paint, state)
    }
}

/// The options of the command line `arguments` as a run takes them: read, the host of the engine
/// started with the settings it gives (`--set`), then the values taken back from the host, the one
/// writer of the values of the settings. The host of the program is stopped for the time of it.
pub(crate) fn run_options(
    arguments: impl IntoIterator<Item = std::ffi::OsString>,
) -> crate::args::Options {
    let Ok(crate::args::Parsed::Run(options)) = crate::args::parse(arguments) else {
        panic!("the arguments are read");
    };
    let mut options = *options;
    let mut turn = host_turn();
    let folder = turn.alone();
    // A project that is no folder leaves the editor without a host: it opens all the same, on the
    // declared defaults (D11).
    let (settings, link) = crate::app::open_settings(&options, &folder.facts());
    options.adopt(&settings);
    if let Some(link) = link {
        link.stop();
    }
    options
}

/// The registry of the commands and the session of the editor over the world of the opening and a
/// swarm of `boxes` boxes, on the host of the program, with the turn of the test on it and the
/// link of its window: what the tests that write a setting of the engine open.
pub(crate) fn opened_on_host(
    boxes: u64,
) -> (
    HostTurn,
    crate::session::Host,
    crate::session::Session,
    crate::engine_host::EngineHostLink,
) {
    let mut turn = host_turn();
    let (settings, mut link) = turn.settings();
    let (host, mut session) = opened_on(settings, boxes);
    // The values the host gives, read before the test looks at them.
    settle(&mut session, &mut link);
    (turn, host, session, link)
}

/// The turn of a test on the host of the program and the link of its window, held together: the
/// link goes first (what the test wrote cleared), then the turn.
pub(crate) struct OnHost {
    pub(crate) link: crate::engine_host::EngineHostLink,
    _turn: HostTurn,
}

impl OnHost {
    /// The link `link` of a window, on the turn `turn`.
    pub(crate) fn new(link: crate::engine_host::EngineHostLink, turn: HostTurn) -> Self {
        Self { link, _turn: turn }
    }
}

/// Gives the setting `name` the value `words` as the window does, and waits until the host
/// answered and the editor took what it gave back: the line, the sets followed.
pub(crate) fn write_setting(
    session: &mut crate::session::Session,
    link: &mut crate::engine_host::EngineHostLink,
    name: &str,
    words: Option<&str>,
) -> Result<(), crate::engine_settings::Refusal> {
    match words {
        Some(words) => session.set_setting(name, words)?,
        None => session.reset_setting(name)?,
    }
    settle(session, link);
    Ok(())
}

/// Waits until the window has nothing in flight, then until a reading asked after it answered:
/// what the host posted for the calls before it is taken.
pub(crate) fn settle(
    session: &mut crate::session::Session,
    link: &mut crate::engine_host::EngineHostLink,
) {
    let quiet = |session: &mut crate::session::Session,
                 link: &mut crate::engine_host::EngineHostLink| {
        until(|| {
            session.serve_settings(link);
            !session.settings.waits()
        })
    };
    assert!(quiet(session, link), "the host answers");
    session.settings.fence();
    assert!(quiet(session, link), "the host answers the fence");
    session.serve_settings(link);
}

/// The value the file of the project of the host of the tests gives a setting, which
/// `the_window_reads_the_value_of_the_project_file` reads.
pub(crate) const PROJECT_VALUE: (&str, t3dd_settings::SettingValue) = (
    t3dd_engine::settings::command::HistorySettings::MAX_STEPS_NAME,
    t3dd_settings::SettingValue::Unsigned(777),
);

/// The folder of a test of the host: a project, and the folders of the person given as facts, so
/// that no test reads or writes the person's own; removed with it. Not
/// `t3dd_base::test_support::TestFolder`, which it does more than: a lock held beside it while
/// its program lives, so that the folder of a host that lives until the end of its process is
/// cleaned by the next program of tests once that lock is free (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub(crate) struct HostTestFolder {
    root: std::path::PathBuf,
    /// The lock of the folder, held while it lives.
    held: Option<std::fs::File>,
    /// Where the lock lies, beside the folder.
    lock: std::path::PathBuf,
}

impl HostTestFolder {
    /// A folder of its own, its project holding `project_toml` when given.
    pub(crate) fn new(project_toml: Option<&str>) -> Self {
        static FOLDERS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let name = format!(
            "{}-{}",
            std::process::id(),
            FOLDERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        // Its lock first, beside it, out of the folder: no rename of a folder holding an open file
        // (Windows refuses it), and no moment where the folder is seen without its lock held, so
        // no race with the cleaning of another program.
        let lock = lock_of(&name);
        let held = hold_lock(&lock);
        let root = std::env::temp_dir().join(format!("{FOLDER_PREFIX}{name}"));
        // A folder of an earlier program under the same number of process, left: its lock is ours.
        let _stale = std::fs::remove_dir_all(&root);
        for made in [
            root.join("project").join(t3dd_settings::SETTINGS_FOLDER),
            root.join("user"),
        ] {
            if let Err(error) = std::fs::create_dir_all(&made) {
                panic!("the folder of a test is made: {error}");
            }
        }
        let folder = Self {
            root,
            lock,
            held: Some(held),
        };
        if let Some(text) = project_toml
            && let Err(error) =
                std::fs::write(folder.project().join(t3dd_settings::PROJECT_FILE), text)
        {
            panic!("the file of the project is written: {error}");
        }
        folder
    }

    /// The folder of the project.
    pub(crate) fn project(&self) -> std::path::PathBuf {
        self.root.join("project")
    }

    /// The folder of configuration of the person, given as a fact.
    pub(crate) fn user(&self) -> std::path::PathBuf {
        self.root.join("user")
    }

    /// The folder of the time of a session of the person, given as a fact by
    /// [`Self::facts_with_runtime`]: where the entry point of a host puts its socket and its
    /// announcement.
    pub(crate) fn runtime(&self) -> std::path::PathBuf {
        self.root.join("run")
    }

    /// [`Self::facts`], and the folder of the time of a session ([`Self::runtime`]), made.
    pub(crate) fn facts_with_runtime(&self) -> Vec<String> {
        if let Err(error) = std::fs::create_dir_all(self.runtime()) {
            panic!("the folder of the time of a session is made: {error}");
        }
        let mut facts = self.facts();
        facts.push(format!(
            "--fact={}={}",
            t3dd_settings::fact_names::USER_RUNTIME_DIR,
            self.runtime().display()
        ));
        facts
    }

    /// The arguments of a launch of the host on this folder: its project, the folders of the person
    /// as facts.
    pub(crate) fn facts(&self) -> Vec<String> {
        crate::engine_host::person_facts([
            self.user(),
            self.root.join("data"),
            self.root.join("cache"),
        ])
    }

    /// A host started on this folder with the values `given`, serving the settings alone (its main
    /// track held by the facade, as the host the tests share), its link and its follow box once it
    /// serves.
    pub(crate) fn start(
        &self,
        given: &[(&str, String)],
    ) -> Result<
        (
            crate::engine_host::EngineHostLink,
            crate::engine_host::Served,
        ),
        String,
    > {
        self.start_with(crate::engine_host::passed_sets(), given)
    }

    /// [`Self::start`], the host given the sets `sets`.
    pub(crate) fn start_with(
        &self,
        sets: &'static [&'static t3dd_settings::SettingSetDecl],
        given: &[(&str, String)],
    ) -> Result<
        (
            crate::engine_host::EngineHostLink,
            crate::engine_host::Served,
        ),
        String,
    > {
        crate::engine_host::HostStart::begin_with(
            sets,
            crate::engine_host::arguments(&self.project(), given, &self.facts()),
            (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
            &crate::engine_settings::FOLLOWED,
            (
                crate::engine_host::HostWake::new(),
                t3dd_engine::ProgramCommands::NONE,
            ),
        )
        .join(TEST_WAIT_LIMIT)
        .map_err(|absent| absent.why.text)
    }
}

/// The most takings of a lock of a test: the default of its setting (`editor.lock_tries_most`).
pub(crate) fn lock_tries() -> u32 {
    crate::settings::EditorSettings::default().lock_tries_most
}

/// The bounds of a search of a rescue copy of a test: any size of scene, the defaults of the
/// settings of its locks.
pub(crate) fn rescue_bounds() -> crate::rescue::Bounds {
    let settings = crate::settings::EditorSettings::default();
    crate::rescue::Bounds {
        most_bytes: u64::MAX,
        lock_tries: settings.lock_tries_most,
        lock_pause: std::time::Duration::from_millis(u64::from(settings.lock_pause_ms)),
    }
}

/// The lock at `lock`, made and held ([`crate::child::take_lock`]). The cleaning of another
/// program ([`remove_leftovers`]) may hold it a moment, or remove it while it holds it, between its
/// making and its taking: the lock is then made and taken again, past the bound of its takings too.
fn hold_lock(lock: &std::path::Path) -> std::fs::File {
    let mut held = None;
    // Taken or not by the bound of a wait, what was taken last says.
    let _taken = until(|| {
        held = crate::child::take_lock(lock, lock_tries()).ok().flatten();
        held.is_some()
    });
    match held {
        Some(held) => held,
        None => panic!("the folder of a test is held: {}", lock.display()),
    }
}

/// The lock of a folder of a test, held a moment by the cleaning of another program, is waited for;
/// cleanings that remove it without cease never take one that is held. The faults: the test
/// stopped at the first lock it found held, or held a lock its path named no more.
#[test]
fn the_lock_of_a_folder_is_held_whatever_a_cleaning_does() {
    let folder = t3dd_base::test_support::TestFolder::new("lock-of-a-test");
    let lock = folder.path().join("held");
    let cleaning = crate::child::take_lock(&lock, lock_tries()).ok().flatten();
    assert!(cleaning.is_some());
    let waited = std::thread::spawn(move || {
        std::thread::sleep(4 * t3dd_base::test_support::TEST_PAUSE);
        drop(cleaning);
    });
    drop(hold_lock(&lock));
    assert!(waited.join().is_ok());
    let over = std::sync::atomic::AtomicBool::new(false);
    let began = std::time::Instant::now();
    let kept = std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                // Bounded, so that a failure of the taking never leaves them running.
                while !over.load(std::sync::atomic::Ordering::Relaxed)
                    && began.elapsed() < TEST_WAIT_LIMIT
                {
                    crate::child::remove_if_free(&lock, &lock, lock_tries());
                }
            });
        }
        // Read before any assertion: the cleanings end whatever came.
        let kept = (0..200).all(|_| {
            let held = hold_lock(&lock);
            let named = lock.exists();
            drop(held);
            named
        });
        over.store(true, std::sync::atomic::Ordering::Relaxed);
        kept
    });
    assert!(kept, "a lock held is removed");
}

/// Removes the folders of the tests of earlier programs left in the folder of the temporary files:
/// the host of a program of tests lives until the process ends, and its folder with it.
fn remove_leftovers() {
    let own = std::process::id().to_string();
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.file_name();
        let file = file.to_string_lossy();
        // A folder of a test, by its name; a folder of the former form, made then renamed, which
        // held its lock inside.
        let (name, lock) = if let Some(name) = file.strip_prefix(FOLDER_PREFIX) {
            (name, lock_of(name))
        } else if let Some(name) = file.strip_prefix(FORMER_MAKING_PREFIX) {
            (name, entry.path().join(FORMER_LOCK_FILE))
        } else if let Some(name) = file.strip_prefix(LOCK_PREFIX) {
            // A lock whose folder went: removed once free.
            (name, entry.path())
        } else {
            continue;
        };
        if name.split('-').next() == Some(own.as_str()) {
            continue;
        }
        // A program of tests still alive holds the lock of each of its folders: never removed. A
        // folder without its lock is no live program's (the lock is held before the folder is
        // made).
        if lock != entry.path() && lock.starts_with(entry.path()) {
            // A folder of the former form, its lock inside: let go before the folder goes
            // (Windows removes no folder holding an open file). No program makes that form now.
            let free = std::fs::File::open(&lock)
                .ok()
                .is_none_or(|held| held.try_lock().is_ok());
            if free {
                let _removed = std::fs::remove_dir_all(entry.path());
            }
        } else {
            crate::child::remove_if_free(&entry.path(), &lock, lock_tries());
        }
    }
}

/// The lock of the folder of a test named `name`, beside it in the folder of the temporary files.
fn lock_of(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{LOCK_PREFIX}{name}"))
}

/// The start of the name of the lock of a folder of a test, held while its program lives.
const LOCK_PREFIX: &str = "t3dd-editor-held-";

/// The file a folder of the former form held locked inside it.
const FORMER_LOCK_FILE: &str = "held";

/// The start of the name of a folder of the former form while it was made: cleaned once free.
const FORMER_MAKING_PREFIX: &str = "t3dd-editor-making-";

/// The start of the name of a folder of a test of the host.
const FOLDER_PREFIX: &str = "t3dd-editor-tests-";

impl Drop for HostTestFolder {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.root);
        // The lock let go once the folder is gone.
        if let Some(held) = self.held.take() {
            crate::child::let_go(held, &self.lock);
        }
    }
}

/// The host of the engine the tests of this program share, one per process (the facade runs one
/// host at a time): started at the first turn, on a project of its own whose file gives
/// [`PROJECT_VALUE`].
struct SharedHost {
    link: crate::engine_host::EngineHostLink,
    served: crate::engine_host::Served,
    _folder: HostTestFolder,
}

/// Fixed (structure): the places of local sources of the host the tests share
/// (`command.local.sources_max`), and of the answers of each (`command.local.answers_capacity`),
/// given by the file of its project: a test opens a window and an agent beside it on one host, each
/// a local source, and its agent writes in bursts a real agent sends by the entry point.
const SHARED_HOST_SOURCES: (u32, u32) = (16, 4096);

/// The shared host, taken by one test at a time.
static HOST: std::sync::Mutex<Option<SharedHost>> = std::sync::Mutex::new(None);

/// The turn of a test on the host of the program: the tests that read or write the settings of the
/// engine run one after the other, each leaving the session of the host as it found it.
pub(crate) struct HostTurn(std::sync::MutexGuard<'static, Option<SharedHost>>);

/// The turn of the calling test on the host of the program, once the test before it ended.
pub(crate) fn host_turn() -> HostTurn {
    HostTurn(HOST.locked())
}

impl HostTurn {
    /// The host of the program, started if it is not.
    fn shared(&mut self) -> &mut SharedHost {
        self.0.get_or_insert_with(|| {
            remove_leftovers();
            let folder = HostTestFolder::new(Some(&format!(
                "format = \"t3dd.settings.v1\"\n[values]\n\"{}\" = 777\n\"{}\" = {}\n\"{}\" = {}\n",
                PROJECT_VALUE.0,
                t3dd_command::settings::names::COMMAND_LOCAL_SOURCES_MAX,
                SHARED_HOST_SOURCES.0,
                t3dd_command::settings::names::COMMAND_LOCAL_ANSWERS_CAPACITY,
                SHARED_HOST_SOURCES.1,
            )));
            // The host the tests share serves the settings alone, its main track held by the
            // facade: a test of the commands of the editor opens the editor's own registry, on the
            // thread of the test (`opened`), never the track of a host that outlives it.
            let (link, served) = match folder.start(&[]) {
                Ok(joined) => joined,
                Err(why) => panic!("the host of the tests starts: {why}"),
            };
            SharedHost {
                link,
                served,
                _folder: folder,
            }
        })
    }

    /// The settings of a window of its own on the host of the program, and its link: a source of
    /// calls of its own, the sets followed as the host holds them now. What the window writes in
    /// the session is cleared when the link goes.
    pub(crate) fn settings(
        &mut self,
    ) -> (
        crate::engine_settings::EngineSettings,
        crate::engine_host::EngineHostLink,
    ) {
        let mut link = self.link();
        let mut settings = crate::engine_settings::EngineSettings::of_host(self.follows());
        settings.read_schema_now(&mut link);
        (settings, link)
    }

    /// A link of a window of its own on the host of the program: a source of calls of its own.
    pub(crate) fn link(&mut self) -> crate::engine_host::EngineHostLink {
        match self.shared().link.beside() {
            Ok(link) => link,
            Err(why) => panic!("a source of calls: {why}"),
        }
    }

    /// The copies of the sets followed, as the host of the program holds them now.
    pub(crate) fn follows(&mut self) -> std::sync::Arc<crate::engine_settings::FollowBox> {
        std::sync::Arc::clone(&self.shared().served.follows)
    }

    /// Stops the host of the program, for a test that starts its own (the facade runs one host at
    /// a time): the next turn starts it again. A folder of its own for that host.
    pub(crate) fn alone(&mut self) -> HostTestFolder {
        self.alone_on(None)
    }

    /// [`Self::alone`], the file of settings of its project holding `project_toml`.
    pub(crate) fn alone_on(&mut self, project_toml: Option<&str>) -> HostTestFolder {
        if let Some(shared) = self.0.take() {
            shared.link.stop();
        }
        HostTestFolder::new(project_toml)
    }
}

/// The scenes of a project looked for without a bound.
pub(crate) const WHOLE_WALK: crate::panels::SceneWalk = crate::panels::SceneWalk {
    most_listed: usize::MAX,
    most_walked: usize::MAX,
};

/// The text of the file at `path`; a file not read fails the test, with its path: never taken for
/// an empty one.
#[track_caller]
pub(crate) fn text_of(path: &std::path::Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => panic!("{}: {error}", path.display()),
    }
}

/// The rate of the steps of the world of the tests, a screen at 120 images a second.
pub(crate) const TEST_RATE_HZ: u32 = 120;

/// Waits for `done`, looking every `TEST_PAUSE`, so that no core turns while it waits, at most
/// `TEST_WAIT_LIMIT`; whether it came.
pub(crate) fn until(mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(
        TEST_WAIT_LIMIT,
        t3dd_base::test_support::TEST_PAUSE,
        &mut done,
    )
}

/// The milliseconds of a processor the calling thread works while `work` runs: its own time on a
/// core (`CLOCK_THREAD_CPUTIME_ID`), not the time of the wall clock, of which other processes of a
/// loaded machine may take any part. A drawing runs on the thread that asks it (the controls start
/// no thread), so its work is all counted; its waits are not (a sleep, a lock, a disk, another
/// process answering): a test that bounds them reads the wall clock as well.
pub(crate) fn thread_work_ms(work: impl FnOnce()) -> f64 {
    let worked = || {
        let time = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
        match core::time::Duration::try_from(time) {
            Ok(worked) => worked,
            Err(error) => panic!("the time of work of a thread is never negative: {error}"),
        }
    };
    let began = worked();
    work();
    (worked() - began).as_secs_f64() * crate::readout::MILLI
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cleaning of another program holds a lock a moment as a test makes it: the test takes
    /// it once let go. Fault caught: the test panicked at once, « the folder of a test is held ».
    #[test]
    fn a_lock_held_a_moment_by_a_cleaning_is_taken_once_let_go() {
        let lock = lock_of(&format!("{}-held-a-moment", std::process::id()));
        let cleaning = match std::fs::File::create(&lock) {
            Ok(cleaning) => cleaning,
            Err(error) => panic!("the lock of the test is made: {error}"),
        };
        assert!(cleaning.try_lock().is_ok(), "the cleaning holds the lock");
        let (taking, taken) = std::sync::mpsc::sync_channel(1);
        let path = lock.clone();
        let test = std::thread::spawn(move || {
            let held = hold_lock(&path);
            let _ = taking.send(());
            held
        });
        // Not taken while the cleaning holds it.
        std::thread::sleep(t3dd_base::test_support::TEST_PAUSE * 10);
        assert!(
            taken.try_recv().is_err(),
            "taken while the cleaning held it"
        );
        drop(cleaning);
        let Ok(held) = test.join() else {
            panic!("the test panicked on a lock held a moment");
        };
        assert!(lock.exists(), "the lock taken is the one the path names");
        crate::child::let_go(held, &lock);
    }
}
