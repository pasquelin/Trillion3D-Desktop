//! What a destructive command says and keeps
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.3
//! and §3.4.1, DEC-270, DEC-274): its way back, played here and back again; the copies of one call, one
//! group; the mark of what nothing undoes; and the person who agrees to lose her work.

use std::sync::Arc;

use t3dd_base::test_support::handle_at;

use super::*;
use crate::codes;
use crate::decl::{Effect, WayBack};
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::persist::{FileWrite, MemoryStorage, StoragePath, StorageRoot};
use crate::test_support::interface_person;
use crate::{CALL_BY_NAME, CONFIRMATION_APPROVE, RUN_BATCH};

/// Fixed (test): the files the commands of test take away or replace, in one call.
const FILES: [&str; 3] = ["a.toml", "scenes/b.toml", "scenes/c.toml"];
/// Fixed (test): more turns of the jobs and of the track than any call here takes.
const TURNS: usize = 16;
const DOCUMENT: &str = r#"{"document":"0v1"}"#;

fn project(name: &str) -> Result<StoragePath, CommandError> {
    StoragePath::new(StorageRoot::Project, name).ok_or_else(crate::gate::internal)
}

fn remove_three(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let [a, b, c] = FILES.map(project);
    ctx.remove_files(&[&a?, &b?, &c?])?;
    Ok(JobStep::Done)
}

fn replace_three(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let [a, b, c] = FILES.map(project);
    let (a, b, c) = (a?, b?, c?);
    let bytes = b"replaced";
    ctx.replace_files(&[&a, &b, &c].map(|path| FileWrite { path, bytes }))?;
    Ok(JobStep::Done)
}

/// Writes the first file over and over, each time another version.
fn replace_often(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let path = &project(FILES[0])?;
    for version in 0..=crate::settings::defaults::PERSIST_BACKUPS_KEPT {
        let bytes = version.to_string();
        let bytes = bytes.as_bytes();
        ctx.replace_files(&[FileWrite { path, bytes }])?;
    }
    Ok(JobStep::Done)
}

fn nothing_to_prepare(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    Ok(JobStep::Done)
}

/// Erases the value of the document of test in two boundaries, its step recorded with the last.
fn erase_in_two(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let document = DocumentId::from_raw(handle_at(0));
    let world = world_of(ctx.world())?;
    if world.value == 0 {
        world.value = 1;
        return Ok(JobStep::Continue);
    }
    let before = ctx.with_module_state::<OpenDocuments, _>(|documents| {
        let test = documents
            .get_mut(document)?
            .as_any_mut()
            .downcast_mut::<TestDocument>()?;
        test.revision += 1;
        Some(core::mem::take(&mut test.value))
    })?;
    let before = before.ok_or_else(crate::history::unknown_document)?;
    let recorded = ctx.record_step(document, Box::new(SetValue { before, after: 0 }))?;
    ctx.pushed(UndoRef {
        document,
        step: recorded.step,
    });
    Ok(JobStep::Done)
}

/// A command of the module `gi` with neither argument nor result.
const fn bare(name: &'static str, summary: &'static str, entry: Entry) -> CommandDecl {
    CommandDecl::new(
        name,
        summary,
        desc!(crate::commands::NoArgs),
        desc!(crate::commands::NoResult),
        entry,
    )
    .examples(ONE)
    .plan(plan)
}

const fn job_of(
    effect: Effect,
    run: fn(&dyn Reflect, &mut dyn Reflect, &mut JobCtx<'_>) -> Result<JobStep, CommandError>,
) -> Entry {
    Entry::Background { effect, run }
}

const KEPT: WayBack = WayBack::Command {
    command: crate::BACKUP_RESTORE,
    when: None,
};
/// Fixed (test): what the command that loses work says it loses.
const LOST: &str = "the notes of a person";

static REMOVE_FILES: CommandDecl = bare(
    "gi.remove",
    "Remove three files.",
    job_of(Effect::Destroy, remove_three),
)
.job(JobPriority::Background, Resumable::None)
.destructive(KEPT);
static REPLACE_FILES: CommandDecl = bare(
    "gi.save",
    "Write over three files.",
    job_of(Effect::Persist, replace_three),
)
.job(JobPriority::Background, Resumable::None)
.destructive(KEPT);
static REPLACE_OFTEN: CommandDecl = bare(
    "gi.run",
    "Write over one file many times.",
    job_of(Effect::Persist, replace_often),
)
.job(JobPriority::Background, Resumable::None)
.destructive(KEPT);
static ERASE_DOCUMENT: CommandDecl = bare(
    "gi.clear",
    "Erase a document, in two boundaries.",
    job_of(Effect::Destroy, nothing_to_prepare),
)
.job(JobPriority::Background, Resumable::None)
.applied_at_boundary(erase_in_two)
.destructive(WayBack::Step);
static FORGET: CommandDecl = bare(
    "gi.destroy",
    "Forget the notes.",
    Entry::Destroy(demo_erase),
)
.destructive(WayBack::Never {
    reason: LOST,
    loses_work: true,
});
static GI: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[
        &REMOVE_FILES,
        &REPLACE_FILES,
        &REPLACE_OFTEN,
        &ERASE_DOCUMENT,
        &FORGET,
    ],
    topics: &[],
};

/// A host of test: its storage, its jobs, its track with a document and the three files.
struct Host {
    storage: Arc<MemoryStorage>,
    registry: Registry,
    runner: Arc<HeldJobs>,
    track: Track,
    person: CallSource,
}

impl Host {
    /// A host whose files hold their own name, its document 5.
    fn new() -> Outcome<Self> {
        let storage = Arc::new(MemoryStorage::new());
        for name in FILES {
            let written = storage.write(&project(name)?, name.as_bytes());
            assert!(written.is_ok(), "{name}");
        }
        Self::over(storage)
    }

    /// A host started over `storage`, as after a restart.
    fn over(storage: Arc<MemoryStorage>) -> Outcome<Self> {
        let registry = registry_on_storage(
            Box::new(Arc::clone(&storage)),
            &settings(),
            &[&DEMO_SET_OF, &GI],
        )?;
        let runner = held_jobs(&registry);
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
        documents.open(
            DocumentId::from_raw(handle_at(0)),
            Box::new(TestDocument {
                value: 5,
                revision: 0,
            }),
        );
        Ok(Self {
            storage,
            registry,
            runner,
            track,
            person: interface_person(),
        })
    }

    /// The last answer to `request` of the person, as the caller reads it.
    fn answer(&mut self, request: CallRequest<'_>) -> Outcome<serde_json::Value> {
        let call = match self.registry.call(&mut self.person, request) {
            CallTicket::Ready(answer) if answer.status != Status::Pending => {
                return Ok(answer.json_value(&self.registry));
            }
            CallTicket::Ready(answer) => answer.invocation,
            CallTicket::Queued(call) => call,
        };
        let last = run_until_answered(&self.registry, &self.runner, &mut self.track, call, TURNS);
        Ok(last.ok_or(NO_ANSWER)?.json_value(&self.registry))
    }

    fn call(&mut self, name: &str, args: &str) -> Outcome<serde_json::Value> {
        self.answer(CallRequest::json(name, args))
    }

    /// The same, which must be done.
    #[track_caller]
    fn done(&mut self, name: &str, args: &str) -> Outcome<serde_json::Value> {
        let answer = self.call(name, args)?;
        assert_eq!(answer["status"], "done", "{name} {args}: {answer}");
        Ok(answer)
    }

    /// Plays the way back `answer` names.
    #[track_caller]
    fn undone(&mut self, answer: &serde_json::Value) -> Outcome<serde_json::Value> {
        let way_back = &answer["way_back"];
        match way_back["kind"].as_str() {
            Some("step") => self.done("history.undo", DOCUMENT),
            Some("command") => {
                let command = way_back["command"].as_str().ok_or("a command")?;
                self.done(command, &way_back["args"].to_string())
            }
            _ => Err(format!("no way back: {answer}").into()),
        }
    }

    /// The bytes of each file: none for one that is not there.
    fn files(&self) -> Outcome<Vec<Option<Vec<u8>>>> {
        FILES
            .iter()
            .map(|name| Ok(self.storage.read(&project(name)?).ok()))
            .collect()
    }

    /// What a command here may take away: the files, the document, the steps of its history.
    fn print(&mut self) -> Outcome<String> {
        let document = DocumentId::from_raw(handle_at(0));
        let documents = self
            .track
            .world
            .resource::<OpenDocuments>()
            .ok_or("documents")?;
        let value = documents
            .get_mut(document)
            .and_then(|access| access.as_any_mut().downcast_mut::<TestDocument>())
            .map(|test| test.value);
        let files = self.files()?;
        Ok(format!("{value:?} {files:?}"))
    }

    /// The group of the copies `answer` says it kept.
    #[track_caller]
    fn group_of(answer: &serde_json::Value) -> Outcome<String> {
        assert_eq!(
            answer["way_back"]["command"],
            crate::BACKUP_RESTORE,
            "{answer}"
        );
        let group = answer["way_back"]["args"]["group"].as_str();
        Ok(group.ok_or("a group")?.to_owned())
    }
}

/// Whatever takes something away with a way back is undone by what its answer names, and done again,
/// the files and the document as they were each time: a file written more often than copies are kept,
/// too. Faults this test is made to see: the copy of one file of the three not put back; the arguments
/// of the way back left out of the answer; the first copy of a call dropped before its others.
#[test]
fn destroy_with_way_back_round_trips() -> Outcome {
    let mut played = 0;
    for decl in GI.commands {
        if decl.loses_for_good() {
            continue;
        }
        let mut host = Host::new()?;
        let before = host.print()?;
        let answer = host.done(decl.name, "{}")?;
        let after = host.print()?;
        assert_ne!(before, after, "{}: it takes something away", decl.name);
        host.undone(&answer)?;
        assert_eq!(host.print()?, before, "{}: put back", decl.name);
        host.done(decl.name, "{}")?;
        assert_eq!(host.print()?, after, "{}: done again", decl.name);
        played += 1;
    }
    assert_eq!(played, 4);
    Ok(())
}

/// A restore is undone as any other write is: the version it replaced has its own group. Fault this
/// test is made to see: a restore that keeps no copy of what it writes over.
#[test]
fn a_restore_is_undone_by_another() -> Outcome {
    let mut host = Host::new()?;
    let before = host.print()?;
    let saved = host.done(REPLACE_FILES.name, "{}")?;
    let after = host.print()?;
    let restored = host.undone(&saved)?;
    assert_eq!(host.print()?, before);
    host.undone(&restored)?;
    assert_eq!(host.print()?, after);
    Ok(())
}

/// A destruction that records a step is undone and redone by the history, and each says the other.
/// Faults this test is made to see: the step of undo that names no way back; an answer `unchanged` that
/// names one.
#[test]
fn destroy_step_undoes_and_redoes() -> Outcome {
    let mut host = Host::new()?;
    let before = host.print()?;
    let erased = host.done(ERASE_DOCUMENT.name, "{}")?;
    let after = host.print()?;
    assert_eq!(erased["way_back"], serde_json::json!({"kind": "step"}));
    let undone = host.undone(&erased)?;
    assert_eq!(host.print()?, before);
    assert_eq!(undone["way_back"]["command"], "history.redo", "{undone}");
    let redone = host.undone(&undone)?;
    assert_eq!(host.print()?, after);
    assert_eq!(redone["way_back"]["command"], "history.undo", "{redone}");
    // The history forgotten is itself given back, its step with it.
    let cleared = host.done("history.clear", DOCUMENT)?;
    let empty = host.call("history.undo", DOCUMENT)?;
    assert_eq!(empty["status"], "unchanged", "nothing is left: {empty}");
    assert_eq!(empty["way_back"], serde_json::Value::Null, "{empty}");
    host.undone(&cleared)?;
    host.done("history.undo", DOCUMENT)?;
    assert_eq!(host.print()?, before);
    Ok(())
}

/// A long destruction is one action: under way, it says the way back it will have, no step stands for
/// its half, and its one step comes with its end. Fault this test is made to see: a step recorded at
/// each boundary.
#[test]
fn destroy_long_is_held_to_its_end() -> Outcome {
    let mut host = Host::new()?;
    let before = host.print()?;
    let document = DocumentId::from_raw(handle_at(0));
    let steps = |host: &Host| {
        let held = host.track.history.steps(document);
        held.map_or(0, |(steps, _)| steps.len())
    };
    let request = CallRequest::json(ERASE_DOCUMENT.name, "{}");
    let CallTicket::Ready(begun) = host.registry.call(&mut host.person, request) else {
        return Err("a job answers at once".into());
    };
    assert_eq!(begun.status, Status::Pending, "{begun:?}");
    let said = begun.json_value(&host.registry);
    assert_eq!(said["way_back"]["kind"], "step", "{said}");
    let mut answers = KeptAnswers::default();
    let mut held = 0;
    let done = loop {
        host.runner.run_once(&host.registry);
        host.track.step(&host.registry);
        if let Some(done) = answers.take_final(&host.registry, begun.invocation) {
            break done;
        }
        assert_eq!(steps(&host), 0, "no step for a half");
        assert_eq!(host.print()?, before, "the document waits for the end");
        held += 1;
        assert!(held < TURNS, "it ends");
    };
    assert!(held > 0, "it takes more than a boundary");
    assert_eq!(done.status, Status::Done, "{done:?}");
    assert_eq!(steps(&host), 1);
    Ok(())
}

/// The refusal of the command `decl` by the registry.
fn refused(decl: CommandDecl) -> Outcome<String> {
    let decl: &'static CommandDecl = Box::leak(Box::new(decl));
    let commands: &'static [&'static CommandDecl] = Box::leak(Box::new([decl]));
    let set: &'static CommandSet = Box::leak(Box::new(CommandSet {
        module: Some(ModuleName("gi")),
        commands,
        topics: &[],
    }));
    let built = registry_with(&settings(), host(true), |builder| {
        builder.add_set(set).map(|_| ())
    });
    let error = built.err().ok_or("the declaration is refused")?;
    assert_eq!(error.code(), codes::DECLARATION_INVALID);
    Ok(error.to_string())
}

/// Only what a boundary applies records a step of undo: a job with no end there, a control and a
/// destruction applied at once cannot say one. Fault this test is made to see: the way back `step`
/// taken on any command.
#[test]
fn destroy_step_only_at_boundary() -> Outcome {
    for entry in [
        Entry::Destroy(demo_erase),
        Entry::Control(demo_set),
        job_of(Effect::Destroy, nothing_to_prepare),
    ] {
        let decl = bare("gi.clear", "Erase a value.", entry).destructive(WayBack::Step);
        let said = refused(decl)?;
        assert!(said.contains("recorded at the boundary"), "{said}");
    }
    Ok(())
}

/// A copy that cannot be kept, the first, the second or the third, leaves every file where it was, and
/// the answer names no way back. Fault this test is made to see: each file removed as soon as its own
/// copy is kept.
#[test]
fn destroy_copy_kept_before_anything_removed() -> Outcome {
    for written in [0, 1, 2] {
        for name in [REMOVE_FILES.name, REPLACE_FILES.name] {
            let mut host = Host::new()?;
            let before = host.files()?;
            // One write of the test goes first: the storage takes a count of zero for no failure.
            host.storage.fail_writes_after(written + 1);
            assert!(host.storage.write(&project("spare.toml")?, b"").is_ok());
            let failed = host.call(name, "{}")?;
            assert_eq!(failed["status"], "failed", "{name}: {failed}");
            assert_eq!(failed["way_back"], serde_json::Value::Null, "{failed}");
            assert_eq!(host.files()?, before, "{name}, {written} copies kept");
        }
    }
    Ok(())
}

/// The copies of one call are one group: listed together, given back together, apart from those of the
/// call before. Fault this test is made to see: a group for each file.
#[test]
fn destroy_copies_one_group() -> Outcome {
    let mut host = Host::new()?;
    let before = host.print()?;
    let saved = host.done(REPLACE_FILES.name, "{}")?;
    let removed = host.done(REMOVE_FILES.name, "{}")?;
    let (first, second) = (Host::group_of(&saved)?, Host::group_of(&removed)?);
    assert!(
        first < second,
        "the later group sorts after: {first} {second}"
    );
    for group in [&first, &second] {
        let args = serde_json::json!({ "group": group }).to_string();
        let listed = host.done("backup.list", &args)?;
        let copies = listed["result"]["copies"].as_array().ok_or("the copies")?;
        assert_eq!(copies.len(), FILES.len(), "{listed}");
        assert!(
            copies.iter().all(|copy| copy["group"] == **group),
            "{listed}"
        );
    }
    host.undone(&saved)?;
    assert_eq!(host.print()?, before);
    Ok(())
}

/// The arguments a destruction answers give its files back to another run of the program. Fault this
/// test is made to see: a group known by the memory of the process alone.
#[test]
fn destroy_copy_survives_close_and_restart() -> Outcome {
    let mut host = Host::new()?;
    let before = host.print()?;
    let removed = host.done(REMOVE_FILES.name, "{}")?;
    let mut next = Host::over(Arc::clone(&host.storage))?;
    drop(host);
    next.undone(&removed)?;
    assert_eq!(next.print()?, before);
    Ok(())
}

/// A group one of whose copies is gone is never put back by halves: the copy is named, and no file is
/// touched. Fault this test is made to see: the copies left put back.
#[test]
fn a_group_with_a_copy_gone_is_not_put_back_by_halves() -> Outcome {
    let mut host = Host::new()?;
    let removed = host.done(REMOVE_FILES.name, "{}")?;
    let args = serde_json::json!({ "group": Host::group_of(&removed)? }).to_string();
    let listed = host.done("backup.list", &args)?;
    let copy = listed["result"]["copies"][1]["copy"]
        .as_str()
        .ok_or("a copy")?;
    let copy = StoragePath::parse(copy).ok_or("a path")?;
    assert!(host.storage.remove(&copy).is_ok());
    let gone = host.done("backup.list", &args)?;
    let missing = gone["result"]["missing"].as_array().ok_or("the missing")?;
    assert_eq!(missing.len(), 1, "{gone}");
    let restored = host.call(crate::BACKUP_RESTORE, &args)?;
    assert_eq!(restored["error"]["code"], codes::UNKNOWN_COPY.as_str());
    assert_eq!(host.files()?, [None, None, None]);
    Ok(())
}

/// A destructive command that says neither its way back nor that it has none is refused, and so is a
/// mark that does not say what is lost. Fault this test is made to see: `check_decl` that lets it by.
#[test]
fn destroy_without_way_back_says_so() -> Outcome {
    let unsaid = |entry| bare("gi.clear", "Erase a value.", entry);
    let marked = CommandDecl {
        destructive: true,
        ..unsaid(Entry::Control(demo_set))
    };
    for decl in [
        unsaid(Entry::Destroy(demo_erase)),
        unsaid(job_of(Effect::Destroy, nothing_to_prepare)),
        marked,
    ] {
        let said = refused(decl)?;
        assert!(said.contains("says its way back"), "{said}");
    }
    let silent = unsaid(Entry::Destroy(demo_erase)).destructive(WayBack::Never {
        reason: "",
        loses_work: false,
    });
    let said = refused(silent)?;
    assert!(said.contains("says what is lost"), "{said}");
    Ok(())
}

/// The command that undoes another is one of the catalogue. Fault this test is made to see: a name
/// written wrong, which a person reads once her work is gone.
#[test]
fn undone_by_must_name_a_command() -> Outcome {
    let undone_by = |command| {
        bare("gi.clear", "Erase a value.", Entry::Destroy(demo_erase)).destructive(
            WayBack::Command {
                command,
                when: None,
            },
        )
    };
    let said = refused(undone_by("gi.restore"))?;
    assert!(said.contains("undone by gi.restore"), "{said}");
    Ok(())
}

/// A command that changes something and is not marked destructive plans to take nothing away. Fault
/// this test is made to see: a command whose plan removes bytes, unmarked.
#[test]
fn unmarked_commands_replace_nothing() -> Outcome {
    let mut host = Host::new()?;
    let unmarked: Vec<&'static CommandDecl> = host
        .registry
        .decls()
        .filter(|decl| decl.effect() != Effect::Observe && !decl.is_destructive())
        .collect();
    let mut planned = 0;
    for decl in unmarked {
        for example in decl.examples {
            let answer = host.answer(CallRequest::json(decl.name, example.args).dry_run())?;
            if answer["status"] == "done" {
                assert_eq!(answer["way_back"], serde_json::Value::Null, "{answer}");
                // A count of bytes is written as a text: its digits outgrow a number of JSON.
                let removed = &answer["result"]["bytes_removed"];
                assert!(
                    removed.is_null() || removed == "0",
                    "{}: {answer}",
                    decl.name
                );
                planned += 1;
            }
        }
    }
    assert!(planned > 0, "a plan is read");
    Ok(())
}

/// No observation is destructive, and none can be declared so. Fault this test is made to see: the
/// mark taken on a read.
#[test]
fn observe_is_never_destructive() -> Outcome {
    let host = Host::new()?;
    for decl in host.registry.decls() {
        if decl.effect() == Effect::Observe {
            assert!(!decl.is_destructive(), "{}", decl.name);
        }
    }
    let read = bare("gi.get", "Read a value.", Entry::Observe(demo_get)).destructive(KEPT);
    let said = refused(read)?;
    assert!(said.contains("never declared destructive"), "{said}");
    Ok(())
}

/// The list of the copies says why each was kept and with which others, the newest first. Fault this
/// test is made to see: the origin of a removal said as a replacement.
#[test]
fn backup_list_shows_origin_and_group() -> Outcome {
    let mut host = Host::new()?;
    let saved = host.done(REPLACE_FILES.name, "{}")?;
    let removed = host.done(REMOVE_FILES.name, "{}")?;
    let args = serde_json::json!({ "path": project(FILES[0])?.to_text() }).to_string();
    let listed = host.done("backup.list", &args)?;
    let copies = listed["result"]["copies"].as_array().ok_or("the copies")?;
    let said: Vec<_> = copies
        .iter()
        .map(|copy| (copy["origin"].as_str(), copy["group"].as_str()))
        .collect();
    let (replaced, gone) = (Host::group_of(&saved)?, Host::group_of(&removed)?);
    assert_eq!(
        said,
        [
            (Some("removed"), Some(gone.as_str())),
            (Some("replaced"), Some(replaced.as_str())),
        ]
    );
    Ok(())
}

/// A copy an older version of the engine kept, named by its number alone, is listed and given back,
/// and the next one comes after it. Fault this test is made to see: a name without a group passed over.
#[test]
fn old_copy_names_still_read() -> Outcome {
    let mut host = Host::new()?;
    let old = StoragePath::new(StorageRoot::Backup, "copies/project/a.toml/00000007");
    let written = host.storage.write(&old.ok_or("a path")?, b"old");
    assert!(written.is_ok());
    let args = serde_json::json!({ "path": project(FILES[0])?.to_text() }).to_string();
    let listed = host.done("backup.list", &args)?;
    let copy = &listed["result"]["copies"][0];
    assert_eq!(copy["origin"], "replaced", "{listed}");
    assert_eq!(copy["group"], "", "{listed}");
    host.done(crate::BACKUP_RESTORE, &args)?;
    assert_eq!(host.files()?[0].as_deref(), Some(&b"old"[..]));
    let listed = host.done("backup.list", &args)?;
    let newest = listed["result"]["copies"][0]["copy"].as_str();
    assert!(
        newest.is_some_and(|copy| copy.contains("/00000008-replaced-")),
        "{listed}"
    );
    Ok(())
}

/// What nothing undoes is said before the call (by its description and its dry run) and after it, with
/// what is lost. Faults this test is made to see: the mark left out of the description; the answer that
/// says nothing.
#[test]
fn no_way_back_is_shown_before_and_after() -> Outcome {
    let mut host = Host::new()?;
    let mark = serde_json::json!({"kind": "none", "reason": LOST, "loses_work": true});
    let described: serde_json::Value =
        serde_json::from_slice(&host.registry.describe(FORGET.name)?)?;
    assert_eq!(described["way_back"], mark, "{described}");
    let dry = host.answer(CallRequest::json(FORGET.name, "{}").dry_run())?;
    assert_eq!(dry["way_back"], mark, "{dry}");
    let forgotten = host.done(FORGET.name, "{}")?;
    assert_eq!(forgotten["way_back"], mark, "{forgotten}");
    Ok(())
}

/// The code of the refusal of the call `name` of `source`: none once admitted.
fn refusal(
    registry: &Registry,
    source: &mut CallSource,
    (name, args): (&str, &str),
) -> Option<t3dd_base::ErrorCode> {
    match registry.call(source, CallRequest::json(name, args)) {
        CallTicket::Ready(answer) => answer.error_code(),
        CallTicket::Queued(_) => None,
    }
}

/// A command that loses the work of a person waits for her, whatever its caller was granted, `admin`
/// too, alone, by its name or in a batch; and her answer cannot hold for the calls to come. A dry run
/// loses nothing, and asks nobody. Fault this test is made to see: the class `destroy` granted taken for
/// her accord.
#[test]
fn loss_needs_a_person_even_when_granted() -> Outcome {
    let host = Host::new()?;
    let mut agent = linked_agent(2);
    agent.set_grants(agent.grants().grant_admin());
    let named = format!(r#"{{"name":"{}","args":{{}}}}"#, FORGET.name);
    let batch = format!(r#"{{"steps":[{named}]}}"#);
    for call in [
        (FORGET.name, "{}"),
        (CALL_BY_NAME, named.as_str()),
        (RUN_BATCH, batch.as_str()),
    ] {
        let asked = refusal(&host.registry, &mut agent, call);
        assert_eq!(asked, Some(codes::NEEDS_CONFIRMATION), "{}", call.0);
    }
    let waiting = host.registry.confirmations.waiting(0);
    assert_eq!(waiting.len(), 3);
    assert!(
        waiting.iter().all(|parked| !parked.coverable),
        "never in advance"
    );
    let dry = CallRequest::json(FORGET.name, "{}").dry_run();
    let planned = host.registry.call(&mut agent, dry);
    let asked = matches!(planned, CallTicket::Ready(answer) if answer.error_code().is_some());
    assert!(!asked, "a dry run asks nobody");
    Ok(())
}

/// No agent agrees to the loss of the work of a person, `admin` granted or not: the call waits still,
/// and runs once she agrees. Fault this test is made to see: the scope `admin` taken for a person.
#[test]
fn loss_never_approved_by_an_agent() -> Outcome {
    let mut host = Host::new()?;
    let mut agent = linked_agent(2);
    agent.set_grants(agent.grants().grant_admin());
    let asked = refusal(&host.registry, &mut agent, (FORGET.name, "{}"));
    assert_eq!(asked, Some(codes::NEEDS_CONFIRMATION));
    let waiting = host.registry.confirmations.waiting(0);
    let args = format!(
        r#"{{"token":"{:x}"}}"#,
        waiting.first().ok_or("it waits")?.token
    );
    for source in [&mut agent, &mut linked_agent(3)] {
        source.set_grants(source.grants().grant_admin());
        let denied = refusal(&host.registry, source, (CONFIRMATION_APPROVE, &args));
        assert_eq!(denied, Some(codes::PERMISSION_DENIED));
    }
    assert_eq!(
        host.registry.confirmations.waiting(0).len(),
        1,
        "it waits still"
    );
    host.track.world.value = 3;
    host.done(CONFIRMATION_APPROVE, &args)?;
    // The source of the call takes it again, approved.
    let served = host.registry.service_waits(&mut agent);
    assert!(served.iter().all(|answer| answer.error_code().is_none()));
    host.track.step(&host.registry);
    assert_eq!(host.track.world.value, 0, "forgotten once she agreed");
    Ok(())
}

/// `backup.restore` waits for node S2 only where something reads the files again and the main track
/// is open. Fault this test is made to see: a tool without a track, or a host that reads nothing
/// again, whose restore is refused or never answered.
#[test]
fn a_restore_is_a_job_alone_where_nothing_reads_again() -> Outcome {
    let reader = crate::PutBackReader {
        prepare: |_, _| Ok(crate::decl::Prepared::Job(Box::new(()))),
        read: |_, _, _| Ok(()),
        apply: |_, _| Ok(()),
    };
    for reads in [false, true] {
        let registry = registry_with(&settings(), host(true), |builder| {
            if reads {
                builder.publish(Box::new(reader))?;
            }
            Ok(())
        })?;
        let found = registry.find(crate::BACKUP_RESTORE).ok_or("the command")?;
        let decl = registry.decl(found).ok_or("its declaration")?;
        let waits = || {
            crate::commands::played_here(&registry, decl)
                .prepare
                .is_some()
        };
        assert!(!waits(), "no main track, reads: {reads}");
        let _main = Track::open(&registry, TrackId::MAIN)?;
        assert_eq!(waits(), reads, "the main track open, reads: {reads}");
    }
    Ok(())
}
