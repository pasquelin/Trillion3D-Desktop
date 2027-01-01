use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::*;
use crate::scene_file::{Answer, SceneFiles};
use crate::scene_thread::SceneThread;
use crate::session::Host;
use crate::test_kit::{HostTestFolder, box_made, opened, rescue_bounds, until};

/// Fixed (structure): what tells this program, started again by its own test, in which folder to
/// work until it is killed.
const KILLED_IN: &str = "T3DD_TEST_EDITOR_KILLED_IN";

/// A session on the project `project`, its copies in `copies`, and the thread of its files.
fn on(project: &Path, copies: &Path) -> (Host, Session, SceneThread) {
    let (host, mut session) = opened(0);
    session.editor.scene.in_project(project.to_path_buf());
    session
        .editor
        .change
        .serves(project.display().to_string(), false);
    session.editor.rescue.folder = Some(copies.to_path_buf());
    (host, session, SceneThread::default())
}

/// The time between two copies, and a little more.
fn every(session: &Session) -> Duration {
    let files = session.settings.followed().scene_file.now();
    Duration::from_secs(files.rescue_every_s.into()) + Duration::from_millis(1)
}

/// The turns of the editor from `at` until nothing is left to do at once: what came of each copy
/// written, and how many turns read a part of a scene and wrote nothing.
fn turns(session: &mut Session, files: &mut SceneThread, at: Instant) -> (Vec<Kept>, usize) {
    let (mut kept, mut parts) = (Vec::new(), 0);
    loop {
        let turn = follow(session, at);
        let Some(job) = turn.job else {
            if turn.next != Some(at) {
                return (kept, parts);
            }
            parts += 1;
            continue;
        };
        assert!(files.give(job, || SceneFiles::start(|| {})).is_ok());
        let mut came = None;
        assert!(until(|| {
            came = files.take();
            came.is_some()
        }));
        let Some(Ok(Answer::Rescued(mut rescued))) = came else {
            panic!("the answer of a copy");
        };
        kept.push(answered(&mut session.editor, &mut rescued));
    }
}

/// The copies due are written, their time come.
fn written(session: &mut Session, files: &mut SceneThread) -> Vec<Kept> {
    written_from(session, files, Instant::now())
}

/// As [`written`], the changes seen at `now`.
fn written_from(session: &mut Session, files: &mut SceneThread, now: Instant) -> Vec<Kept> {
    let (none, _) = turns(session, files, now);
    assert!(none.is_empty(), "not before their time");
    let later = now + every(session);
    turns(session, files, later).0
}

/// The copy another editor is offered of `project` in `copies`.
fn offered(project: &Path, copies: &Path) -> Option<Offer> {
    crate::rescue::find(copies, project, rescue_bounds()).offer
}

/// The text of the scene in the copy at `copy`.
fn text(copy: &Path) -> String {
    crate::rescue::text_of(copy, u64::MAX).unwrap_or_else(|why| panic!("{why}"))
}

/// How many objects the text `text` of a scene holds.
fn objects(text: &str) -> usize {
    text.matches("[[object]]").count()
}

/// The changes not saved are in a copy once its time came, in one file whatever the copies, held
/// while its editor lives, offered once it is gone; saved, the copy goes. The file of the scene is
/// never touched. Faults posed: nothing written while the person works; the copy not held → a second
/// editor offers the work of the first.
#[test]
fn the_work_goes_in_a_copy_held_while_its_editor_lives() {
    let folder = HostTestFolder::new(None);
    let (project, copies) = (folder.project(), folder.project().join("rescue"));
    let (mut host, mut session, mut files) = on(&project, &copies);
    let hall = project.join("Hall.scene.toml");
    assert!(std::fs::write(&hall, "the scene of the person").is_ok());
    assert!(written(&mut session, &mut files).is_empty(), "no change");

    let _made = box_made(&mut host, &mut session);
    let kept = written(&mut session, &mut files);
    assert!(matches!(kept[..], [Kept { told: true, .. }]), "{kept:?}");
    let copy = session
        .editor
        .rescue
        .restored
        .as_ref()
        .map(|offer| offer.copy.clone());
    let copy = copy.unwrap_or_else(|| panic!("the copy of the scene"));
    let first = objects(&text(&copy));
    assert!(offered(&project, &copies).is_none(), "held by its editor");
    assert!(written(&mut session, &mut files).is_empty(), "nothing new");

    let _made = box_made(&mut host, &mut session);
    let whole = |session: &Session| {
        let rescue = &session.editor.rescue;
        let state = rescue
            .keeping
            .state(rescue.restored.as_ref(), &session.editor.history);
        state.whole
    };
    assert!(!whole(&session), "one more change");
    let kept = written(&mut session, &mut files);
    assert!(matches!(kept[..], [Kept { told: false, .. }]), "{kept:?}");
    assert!(whole(&session));
    assert_eq!(objects(&text(&copy)), first + 1, "in the same file");

    // Its editor gone, its lock goes with it.
    session.editor.rescue.restored = None;
    let offer = offered(&project, &copies).unwrap_or_else(|| panic!("offered"));
    assert_eq!(offer.copy, copy);
    session.editor.rescue.restored = Some(offer);
    let point = session.editor.history.point();
    session.editor.history.mark_saved(point);
    let done = session.editor.rescue.done(session.editor.history.unsaved());
    assert_eq!(done.map(Offer::remove), Some(Ok(())), "saved");
    assert!(!copy.exists());
    assert_eq!(crate::test_kit::text_of(&hall), "the scene of the person");
}

/// A large scene is read over several turns, never more objects at one than its setting says, and
/// read again from its start when it changes meanwhile: the copy holds the scene whole, as it
/// stands. Faults posed: the whole scene read at one turn → an image waits for it; a change taken
/// for none → an object twice, or missing.
#[test]
fn a_scene_is_read_for_its_copy_a_part_at_a_turn() {
    let folder = HostTestFolder::new(None);
    let (project, copies) = (folder.project(), folder.project().join("rescue"));
    let (_turn, mut host, mut session, mut link) = crate::test_kit::opened_on_host(0);
    session.editor.scene.in_project(project.clone());
    session.editor.rescue.folder = Some(copies);
    let name = crate::settings::SceneFileSettings::RESCUE_OBJECTS_A_TURN_NAME;
    let set = crate::test_kit::write_setting(&mut session, &mut link, name, Some("2"));
    assert_eq!(set, Ok(()));
    let mut files = SceneThread::default();
    for _ in 0..3 {
        let _made = box_made(&mut host, &mut session);
    }
    let now = Instant::now();
    assert!(follow(&mut session, now).job.is_none());
    let later = now + every(&session);
    let part = follow(&mut session, later);
    assert!(part.job.is_none(), "a part");
    assert_eq!(part.next, Some(later), "the rest at the next turn");
    let read = session.editor.rescue.keeping.reading.as_ref();
    assert_eq!(read.map(|reading| reading.values.len()), Some(2));
    let _made = box_made(&mut host, &mut session);
    let (kept, parts) = turns(&mut session, &mut files, later);
    assert_eq!(kept.len(), 1);
    let count = session.swarm.still_count();
    assert!(parts >= count / 2 - 1, "{parts} turns for {count} objects");
    let copy = session.editor.rescue.restored.as_ref();
    let copy = copy.unwrap_or_else(|| panic!("the copy of the scene"));
    assert_eq!(objects(&text(&copy.copy)), count, "each object once");
}

/// A time of 0 writes nothing while the person works. Fault posed: the setting read by nothing.
#[test]
fn no_copy_is_written_while_working_with_a_time_of_zero() {
    let folder = HostTestFolder::new(None);
    let (_turn, mut host, mut session, mut link) = crate::test_kit::opened_on_host(0);
    session.editor.scene.in_project(folder.project());
    session.editor.rescue.folder = Some(folder.project().join("rescue"));
    let name = crate::settings::SceneFileSettings::RESCUE_EVERY_S_NAME;
    let set = crate::test_kit::write_setting(&mut session, &mut link, name, Some("0"));
    assert_eq!(set, Ok(()));
    let _made = box_made(&mut host, &mut session);
    let now = Instant::now();
    for at in [now, now + Duration::from_secs(86_400)] {
        let turn = follow(&mut session, at);
        assert!(turn.job.is_none() && turn.next.is_none());
    }
}

/// A copy the disk refuses is told once, asked again at the next time, and written once the disk
/// takes it. Fault posed: a refusal that stops the copies for the rest of the work.
#[test]
fn a_copy_refused_is_told_once_and_written_when_the_disk_takes_it() {
    let folder = HostTestFolder::new(None);
    let (project, copies) = (folder.project(), folder.project().join("rescue"));
    assert!(std::fs::write(&copies, "a file where the folder goes").is_ok());
    let (mut host, mut session, mut files) = on(&project, &copies);
    let _made = box_made(&mut host, &mut session);
    // Each time begins where the one before ended.
    let mut now = Instant::now();
    for told in [true, false] {
        let kept = written_from(&mut session, &mut files, now);
        now += every(&session);
        assert!(
            matches!(kept[..], [Kept { told: said, .. }] if said == told),
            "{kept:?}"
        );
    }
    assert!(session.editor.rescue.restored.is_none());
    assert!(std::fs::remove_file(&copies).is_ok());
    let kept = written_from(&mut session, &mut files, now);
    assert_eq!(kept.len(), 1);
    assert!(session.editor.rescue.restored.is_some());
}

/// The program works in `folder`, its work in a copy, until it is killed.
fn work_until_killed(folder: &Path) {
    let (mut host, mut session, mut files) = on(&folder.join("project"), &folder.join("rescue"));
    let _made = box_made(&mut host, &mut session);
    assert_eq!(written(&mut session, &mut files).len(), 1);
    let count = session.swarm.still_count().to_string();
    assert!(std::fs::write(folder.join("working"), count).is_ok());
    loop {
        std::thread::park();
    }
}

/// An editor killed with no word (`kill -9`) leaves its work: the next one is offered it, and
/// restores it. The editor is this program started again, killed by the system. Faults posed: the
/// copies written at the end alone → nothing is offered; the lock left behind by the dead → its work
/// is never offered.
#[test]
fn an_editor_killed_leaves_its_work_to_the_next_one() {
    if let Some(folder) = std::env::var_os(KILLED_IN) {
        work_until_killed(Path::new(&folder));
    }
    let folder = HostTestFolder::new(None);
    let root = folder.project().join("killed");
    let (project, copies) = (root.join("project"), root.join("rescue"));
    assert!(std::fs::create_dir_all(&project).is_ok());
    let program = std::env::current_exe().unwrap_or_else(|error| panic!("{error}"));
    let name = "rescue::keeping::tests::an_editor_killed_leaves_its_work_to_the_next_one";
    let mut editor = std::process::Command::new(program)
        .args([name, "--exact"])
        .env(KILLED_IN, &root)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("{error}"));
    let works = until(|| std::fs::read(root.join("working")).is_ok_and(|said| !said.is_empty()));
    let held = offered(&project, &copies).is_none();
    assert!(editor.kill().is_ok() && editor.wait().is_ok());
    assert!(works, "the editor works");
    assert!(held, "the copy of an editor alive is offered to nobody");

    let offer = offered(&project, &copies).unwrap_or_else(|| panic!("the work is offered"));
    let worked = crate::test_kit::text_of(&root.join("working"));
    assert_eq!(objects(&text(&offer.copy)).to_string(), worked, "the work");
    assert_eq!(offer.file, None);
    assert_eq!(offer.remove(), Ok(()));
}

/// The changes of a tab not shown have a copy of their own, and the scene shown keeps its document:
/// what is saved after holds what it held. Faults posed: the tabs not followed; the document of the
/// one shown left in the place of the other's → the saving loses what the editor does not know of.
#[test]
fn a_tab_not_shown_has_its_copy_and_leaves_the_document_shown() {
    let folder = HostTestFolder::new(None);
    let root = folder.project();
    let (castle, forest) = (root.join("Castle"), root.join("Forest"));
    let copies = root.join("rescue");
    let (mut host, mut session, mut files) = on(&castle, &copies);
    let start = || SceneFiles::start(|| {});
    let _made = box_made(&mut host, &mut session);
    assert!(files.give(saving(&mut session, &forest), start).is_ok());
    assert!(until(|| matches!(
        files.take(),
        Some(Ok(Answer::Saved { .. }))
    )));
    let known = "# a word the editor does not know";
    let wood = forest.join("Wood.scene.toml");
    let text_of = crate::test_kit::text_of;
    assert!(std::fs::write(&wood, format!("{}\n{known}\n", text_of(&wood))).is_ok());

    session.editor.tabs.asked(true, false);
    let came = crate::tabs::change_to(&mut session, &forest, crate::test_kit::TEST_RATE_HZ);
    assert_eq!(came, Ok(true));
    files.forget_document();
    session.editor.scene.shows(Some(wood.clone()));
    let _made = box_made(&mut host, &mut session);
    let kept = written(&mut session, &mut files);
    assert_eq!(kept.len(), 2, "one for each project");
    assert!(offered(&castle, &copies).is_none() && offered(&forest, &copies).is_none());
    let parked = session.editor.tabs.place(&castle);
    let parked = parked.and_then(|place| place.editor.restored.as_ref());
    let parked = parked.unwrap_or_else(|| panic!("the copy of the tab"));
    assert!(!text(&parked.copy).contains(known));

    let job = saving(&mut session, &forest);
    assert!(files.give(job, start).is_ok());
    assert!(until(|| matches!(
        files.take(),
        Some(Ok(Answer::Saved { written: Ok(_), .. }))
    )));
    assert!(text_of(&wood).contains(known), "{}", text_of(&wood));
}

/// The saving of the scene shown into `Wood.scene.toml` in `folder`.
fn saving(session: &mut Session, folder: &Path) -> crate::scene_file::Job {
    let mut values = Vec::new();
    assert!(session.swarm.still_values(&mut values).is_ok());
    let path: PathBuf = folder.join("Wood.scene.toml");
    let file = session.editor.scene.file.clone();
    crate::scene_file::Job::Save {
        id: 1,
        path,
        values,
        given: session.names.all().to_vec(),
        point: session.editor.history.point(),
        saving: crate::scene_file::Saving::QUICK,
        key: session.ids.next(),
        opened_from: file.map(|file| (file, u64::MAX)),
        project: None,
    }
}

/// An editor that closes while a copy is written waits for it: the person having agreed to lose her
/// changes, no copy is left to be offered. Fault posed: the copy under way left to itself → the
/// work forgotten is offered at the next launch.
#[test]
fn a_copy_under_way_as_the_editor_closes_goes_with_what_is_forgotten() {
    let folder = HostTestFolder::new(None);
    let (project, copies) = (folder.project(), folder.project().join("rescue"));
    let (mut host, mut session, mut files) = on(&project, &copies);
    let _made = box_made(&mut host, &mut session);
    let now = Instant::now();
    assert!(follow(&mut session, now).job.is_none());
    let later = now + every(&session);
    let job = until(|| {
        let job = follow(&mut session, later).job;
        job.is_some_and(|job| files.give(job, || SceneFiles::start(|| {})).is_ok())
    });
    assert!(job, "given and not read");
    // Begun: a copy not begun is given up by the close.
    assert!(until(|| copies.exists()));
    let start = || SceneFiles::start(|| {});
    crate::scene_thread::ClosingFiles::begin(&mut session, (files, Instant::now()), start);
    assert!(crate::scene_thread::ClosingFiles::finish(&mut session).is_empty());
    let point = session.editor.history.point();
    session.editor.close = Some(crate::closing::CloseCall {
        by: t3dd_command::InvocationId::NONE,
        forgets: Some(point),
        unwaited: false,
    });
    let ended = crate::scene_thread::begin_rescue(&mut session, (false, &[]), start);
    let _ended = ended.end(Instant::now() + Duration::from_secs(60));
    assert!(offered(&project, &copies).is_none(), "nothing is offered");
}
