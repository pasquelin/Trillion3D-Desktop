//! The files of the person's preferences the editor writes: the projects opened, as they change;
//! the layout and the shortcuts, at the close. All of them on one thread of its own, started at the
//! first: a disk that answers no more holds neither an image nor the close.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

/// Fixed (structure): what the file a file of the person's preferences is written into first is
/// named, beside it: its name, then this.
const WRITTEN_AFTER: &str = ".writing";

/// Fixed (structure): the name of the thread that writes the files of the preferences.
const WRITER: &str = "preferences-writer";

/// `path` with `end` after its name: a file beside it.
pub(crate) fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    PathBuf::from(name)
}

/// Writes `words` in the file at `path`, its folder made if need be, whole or not at all: into a
/// file beside it first ([`WRITTEN_AFTER`]), then renamed over it, so that a close cut short
/// never leaves half a file. **The one writing** of a file of the person's preferences.
pub(crate) fn write_whole(path: &Path, words: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let beside = with_end(path, WRITTEN_AFTER);
    std::fs::write(&beside, words)?;
    std::fs::rename(&beside, path)
}

/// What came of a file given to the thread: what it is, where, and whether it is written; none when
/// the disk did not answer in time.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeptEnd {
    pub(crate) what: &'static str,
    pub(crate) path: PathBuf,
    pub(crate) written: Option<Result<(), String>>,
}

/// The thread that writes: where the files are given, their words with them, where what came of
/// each comes back, in their order, and those not answered yet.
#[derive(Debug)]
struct Writer {
    give: Sender<(PathBuf, String)>,
    came: Receiver<Result<(), String>>,
    waiting: VecDeque<(&'static str, PathBuf)>,
}

impl Writer {
    fn start() -> std::io::Result<Self> {
        let (give, given) = channel::<(PathBuf, String)>();
        let (answer, came) = channel();
        std::thread::Builder::new()
            .name(WRITER.to_owned())
            .spawn(move || {
                while let Ok((path, words)) = given.recv() {
                    let written = write_whole(&path, &words).map_err(|error| error.to_string());
                    if answer.send(written).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self {
            give,
            came,
            waiting: VecDeque::new(),
        })
    }

    /// What came of the file given the longest ago, once `written` came back.
    fn ended(&mut self, written: Option<Result<(), String>>) -> Option<KeptEnd> {
        let (what, path) = self.waiting.pop_front()?;
        Some(KeptEnd {
            what,
            path,
            written,
        })
    }
}

/// The files of the preferences given to be written.
#[derive(Debug, Default)]
pub(crate) struct KeptFiles {
    writer: Option<Writer>,
}

impl KeptFiles {
    /// Gives the file at `path` to be written with `words`, off the images (`what` names it).
    pub(crate) fn keep(&mut self, path: &Path, words: String, what: &'static str) {
        if self.writer.is_none() {
            match Writer::start() {
                Ok(writer) => self.writer = Some(writer),
                Err(error) => {
                    eprintln!("t3dd-editor: {what} not kept: {error}");
                    return;
                }
            }
        }
        let Some(writer) = self.writer.as_mut() else {
            return;
        };
        // Those written meanwhile are told only when they failed.
        while let Ok(written) = writer.came.try_recv() {
            if let Some(end) = writer.ended(Some(written))
                && let Some(Err(why)) = &end.written
            {
                eprintln!("t3dd-editor: {} not kept: {why}", end.what);
            }
        }
        if writer.give.send((path.to_path_buf(), words)).is_ok() {
            writer.waiting.push_back((what, path.to_path_buf()));
        }
    }

    /// At the close: waits for every file given, until `until` at the latest, and gives back what
    /// came of each. The thread is never joined: a silent disk would hold it, and the close.
    pub(crate) fn finish(&mut self, until: Instant) -> Vec<KeptEnd> {
        let mut ends = Vec::new();
        if let Some(mut writer) = self.writer.take() {
            while !writer.waiting.is_empty() {
                let left = until.saturating_duration_since(Instant::now());
                let written = writer.came.recv_timeout(left).ok();
                ends.extend(writer.ended(written));
            }
        }
        ends
    }
}

/// The file of the projects opened ([`crate::session::RECENT_PROJECTS_FILE`]): where it lies, and
/// the projects last given to be written.
#[derive(Debug)]
pub(crate) struct RecentFile {
    path: PathBuf,
    given: Vec<String>,
}

impl RecentFile {
    /// The file at `path`, holding `projects` as read at the opening.
    pub(crate) fn new(path: PathBuf, projects: &[String]) -> Self {
        Self {
            path,
            given: projects.to_vec(),
        }
    }

    /// Gives `files` the file with `projects` when they changed since.
    pub(crate) fn follow(&mut self, projects: &[String], files: &mut KeptFiles) {
        if self.given == projects {
            return;
        }
        self.given.clear();
        self.given.extend_from_slice(projects);
        let words = crate::session::recent_projects_written(projects);
        files.keep(&self.path, words, "the recent projects");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A time the disk of a test always has enough of.
    fn later() -> Instant {
        Instant::now() + t3dd_base::test_support::TEST_WAIT_LIMIT
    }

    /// Each file given is written before the close ends, the projects opened only when they
    /// changed; one refused by the disk is told. The fault: a file given was lost with the thread.
    #[test]
    fn each_file_given_is_written_or_told_at_the_close() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files");
        let recent = folder.path().join("deep").join("recent.txt");
        let mut files = KeptFiles::default();
        let projects = ["/a".to_owned()];
        let mut followed = RecentFile::new(recent.clone(), &projects);
        followed.follow(&projects, &mut files);
        assert_eq!(files.finish(later()), [], "not changed: not written");
        followed.follow(&["/b".to_owned()], &mut files);
        // Its folder is a file: no disk writes it.
        let under_a_file = folder.path().join("a-file").join("layout");
        assert!(std::fs::write(folder.path().join("a-file"), "").is_ok());
        files.keep(&under_a_file, String::new(), "the layout");
        let ends = files.finish(later());
        assert_eq!(ends.len(), 2);
        assert_eq!(ends[0].written, Some(Ok(())));
        assert!(std::fs::read_to_string(&recent).is_ok_and(|words| words.contains("/b")));
        assert!(matches!(ends[1].written, Some(Err(_))), "{ends:?}");
    }

    /// A disk that answers no more holds the close no longer than its limit, and each file not
    /// written is told. The fault: the close joined the thread that writes, for ever. The disk is a
    /// pipe of the system nobody reads (`mkfifo`, a tool of Unix alone).
    #[cfg(unix)]
    #[test]
    fn a_silent_disk_does_not_hold_the_close() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-silent");
        let path = folder.path().join("layout");
        let pipe = folder.path().join(format!("layout{WRITTEN_AFTER}"));
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.is_ok_and(|made| made.success()), "the pipe is made");
        let mut files = KeptFiles::default();
        files.keep(&path, "words".to_owned(), "the layout");
        files.keep(&folder.path().join("other"), String::new(), "the shortcuts");
        let (closed, close) = channel();
        let until = Instant::now() + Duration::from_millis(50);
        std::thread::spawn(move || {
            let _ = closed.send(files.finish(until));
        });
        let ends = close.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        // Read at last, the thread ends, whatever came.
        let _ = std::fs::read(&pipe);
        let Ok(ends) = ends else {
            panic!("the close waited for the disk");
        };
        let told: Vec<_> = ends.iter().map(|end| (end.what, &end.written)).collect();
        assert_eq!(told, [("the layout", &None), ("the shortcuts", &None)]);
    }
}
