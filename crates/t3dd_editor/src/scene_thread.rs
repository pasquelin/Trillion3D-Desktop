//! The thread of the files of the scenes as the window follows it: started at the first job, let go
//! once it is found gone (a panic), with the answers it gave before its end kept until they are
//! read, and what it held known: its savings, and its opening, answered as one refused.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::closing::of_saving;
use crate::scene_file::{Answer, Job, SceneFiles};
use crate::session::{SaveAsk, Session};

/// Why a job was not given.
pub(crate) enum NotGiven {
    /// No thread could start, and why.
    NoThread(String),
    /// The thread was gone: forgotten, its answers kept, the job given back for the next one, which
    /// reads the file the one gone held ([`SceneThread::opened_from`]).
    Gone(Box<Job>),
}

/// The thread of the files of the scenes, and what is followed of those before it.
#[derive(Default)]
pub(crate) struct SceneThread {
    files: Option<SceneFiles>,
    /// The answers of a thread gone, not read yet: read first, in their order, as if it lived.
    unread: VecDeque<Answer>,
    /// The savings given whose answer is not read, by their number, each with its file: those a
    /// thread gone held and never answered are lost, and each is named.
    given: Vec<(u64, PathBuf)>,
    /// The opening given and not answered: its file, and whether it forgets the changes of the
    /// scene. One at a time: the window asks none while one is read.
    opening: Option<(Option<PathBuf>, bool)>,
}

impl SceneThread {
    /// Gives `job` to the thread, started by `start` when there is none.
    pub(crate) fn give(
        &mut self,
        job: Job,
        start: impl FnOnce() -> std::io::Result<SceneFiles>,
    ) -> Result<(), NotGiven> {
        let files = match self.files.take() {
            Some(files) => files,
            None => start().map_err(|error| NotGiven::NoThread(error.to_string()))?,
        };
        let saving = job.saving().map(|(id, path)| (id, path.to_path_buf()));
        let opening = job.opening();
        let given = files.give(job);
        self.files = Some(files);
        match given {
            Ok(()) => {
                self.given.extend(saving);
                if opening.is_some() {
                    self.opening = opening;
                }
                Ok(())
            }
            Err(job) => {
                self.let_go();
                Err(NotGiven::Gone(job))
            }
        }
    }

    /// The job that writes the saving `ask` of the scene of `session`.
    pub(crate) fn save_job(&self, session: &mut Session, ask: SaveAsk) -> Job {
        Job::Save {
            id: ask.id,
            path: ask.path,
            values: ask.values,
            given: ask.given,
            point: ask.point,
            durable: session.settings.followed().scene_file.now().durable,
            key: session.ids.next(),
            opened_from: self.read_first(session),
            project: session.editor.scene.in_a_project(),
        }
    }

    /// The file a thread that holds no document reads first ([`Self::opened_from`]), with its most
    /// bytes.
    pub(crate) fn read_first(&self, session: &Session) -> Option<(PathBuf, u64)> {
        let most_bytes = session.settings.followed().scene_file.now().most_bytes;
        self.opened_from(session.editor.scene.file.as_deref())
            .map(|file| (file, most_bytes))
    }

    /// Gives, as the editor closes, the savings asked and not given yet; an opening asked is given
    /// up, read by nobody. A thread found gone is replaced once for each. The savings that could
    /// not be given.
    fn save_at_close(
        &mut self,
        session: &mut Session,
        start: impl Fn() -> std::io::Result<SceneFiles>,
    ) -> Vec<SaveRefused> {
        session.editor.scene.open_asked = None;
        let mut refused = Vec::new();
        for ask in std::mem::take(&mut session.editor.scene.save_asked) {
            let (id, path) = (ask.id, ask.path.clone());
            let job = self.save_job(session, ask);
            let given = match self.give(job, &start) {
                Err(NotGiven::Gone(mut job)) => {
                    job.reads_first(self.read_first(session));
                    self.give(*job, &start)
                }
                given => given,
            };
            let why = match given {
                Ok(()) => {
                    session.editor.scene.saving += 1;
                    continue;
                }
                Err(NotGiven::NoThread(why)) => why,
                Err(NotGiven::Gone(_)) => String::new(),
            };
            refused.push(SaveRefused { id, path, why });
        }
        refused
    }

    /// Forgets the document the thread holds: that of a scene read and never shown. The next saving
    /// reads the file of the scene shown first, so that it never writes the other's. The thread
    /// lives on, with its savings and their answers: nothing is waited for.
    pub(crate) fn forget_document(&self) {
        if let Some(files) = &self.files {
            // Gone, its document went with it; its end is read with its answers ([`Self::take`]).
            let _ = files.give(Job::Forget);
        }
    }

    /// Lets go of the thread once its savings are written or refused, or at once when the close
    /// `waits` for none: every answer not read yet.
    fn end(&mut self, waits: bool) -> VecDeque<Answer> {
        if let Some(files) = self.files.take() {
            self.unread.extend(files.end(waits));
        }
        self.opening = None;
        let answers = std::mem::take(&mut self.unread);
        answers.iter().for_each(|answer| self.read(answer));
        answers
    }

    /// The next answer, those of a thread gone first; `Err` once the thread ended on a panic and
    /// every answer it gave is read: it is then forgotten, and the opening it held comes next, as
    /// one refused.
    pub(crate) fn take(&mut self) -> Option<Result<Answer, ()>> {
        if let Some(answer) = self.unread.pop_front() {
            self.read(&answer);
            return Some(Ok(answer));
        }
        let answer = self.files.as_ref()?.take()?;
        match &answer {
            Ok(Answer::Opened { .. }) => self.opening = None,
            Ok(answer) => self.read(answer),
            Err(()) => self.let_go(),
        }
        Some(answer)
    }

    /// `answer` is read: a saving it answers is waited for no more.
    fn read(&mut self, answer: &Answer) {
        if let Answer::Saved { id, .. } = answer {
            self.given.retain(|(given, _)| given != id);
        }
    }

    /// Forgets the thread found gone, the answers it gave kept; the opening it held and never
    /// answered is answered as one refused, so that it is said, and that changes asked to be
    /// forgotten are.
    fn let_go(&mut self) {
        if let Some(files) = self.files.take() {
            while let Some(Ok(answer)) = files.take() {
                if matches!(answer, Answer::Opened { .. }) {
                    self.opening = None;
                }
                self.unread.push_back(answer);
            }
        }
        if let Some((path, forgetting)) = self.opening.take() {
            self.unread.push_back(Answer::Opened {
                path,
                forgetting,
                opened: Err(String::new()),
            });
        }
    }

    /// The file the document of the scene stands in, for a thread that has read none: that of the
    /// last answer not read yet (a scene opened, a saving written), else `shown`, the file the
    /// window shows.
    pub(crate) fn opened_from(&self, shown: Option<&Path>) -> Option<PathBuf> {
        self.unread
            .iter()
            .rev()
            .find_map(|answer| match answer {
                Answer::Opened {
                    path,
                    opened: Ok(_),
                    ..
                } => Some(path.clone()),
                Answer::Saved {
                    path,
                    written: Ok(()),
                    ..
                } => Some(Some(path.clone())),
                _ => None,
            })
            .unwrap_or_else(|| shown.map(Path::to_path_buf))
    }

    /// The thread gone, the savings it held and never answered are lost: `saving`, the savings
    /// waited for, keeps those answered and not read; `last_save` and `after_save`, what waits for
    /// a saving by its number, are emptied of one lost. A saving asked since, given to the next
    /// thread, keeps what waits for it. Whether a saving was lost.
    pub(crate) fn forget_lost<A, B>(
        &mut self,
        saving: &mut u32,
        last_save: &mut Option<(u64, A)>,
        after_save: &mut Option<(u64, B)>,
    ) -> bool {
        let mut lost = std::mem::take(&mut self.given);
        self.given = lost
            .extract_if(.., |(id, _)| {
                self.unread_savings().any(|known| known == *id)
            })
            .collect();
        *saving = saving.saturating_sub(t3dd_base::saturated_u32(lost.len()));
        for (id, _) in &lost {
            of_saving(last_save, *id);
            of_saving(after_save, *id);
        }
        !lost.is_empty()
    }

    /// The savings answered by a thread gone and not read yet.
    fn unread_savings(&self) -> impl Iterator<Item = u64> + '_ {
        self.unread.iter().filter_map(|answer| match answer {
            Answer::Saved { id, .. } => Some(*id),
            Answer::Opened { .. } => None,
        })
    }
}

/// Why a saving is not written by a close that waits for none.
const UNWAITED: &str = "closed without waiting for it";

/// A saving the editor could not write as it closes: its number and its file, and why, when it is
/// known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SaveRefused {
    pub(crate) id: u64,
    pub(crate) path: PathBuf,
    pub(crate) why: String,
}

/// The files of the scenes while the editor closes and nothing can keep it open: a saving asked is
/// written at once, waited for, so that its caller is answered by what came of it; what could not
/// be written is kept to be told.
pub(crate) struct ClosingFiles {
    files: SceneThread,
    start: Box<dyn Fn() -> std::io::Result<SceneFiles> + Send>,
    refused: Vec<SaveRefused>,
    /// Whether the savings are waited for: not once the person closes without waiting.
    waits: bool,
}

impl std::fmt::Debug for ClosingFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClosingFiles")
            .field("refused", &self.refused)
            .finish_non_exhaustive()
    }
}

impl ClosingFiles {
    /// The close of `session` begins: its savings are written by `files`, or by threads started by
    /// `start`.
    pub(crate) fn begin(
        session: &mut Session,
        files: SceneThread,
        start: impl Fn() -> std::io::Result<SceneFiles> + Send + 'static,
    ) {
        session.editor.scene.at_close = Some(Mutex::new(Self {
            files,
            start: Box::new(start),
            refused: Vec::new(),
            waits: !session.editor.close.is_some_and(|call| call.unwaited),
        }));
    }

    /// That of `session`, taken out of it, if it closes.
    fn taken(session: &mut Session) -> Option<Self> {
        let closing = session.editor.scene.at_close.take()?;
        Some(closing.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    /// Writes the savings asked of `session`, if it closes, and waits for them; why the saving
    /// `id` is refused, if it is.
    pub(crate) fn write_now(session: &mut Session, id: u64) -> Option<String> {
        let mut closing = Self::taken(session)?;
        closing.write(session);
        let why = closing
            .refused
            .iter()
            .find(|refused| refused.id == id)
            .map(|refused| refused.why.clone());
        session.editor.scene.at_close = Some(Mutex::new(closing));
        why
    }

    /// The close of `session` ends: every saving asked is written or refused. Those refused since
    /// it began.
    pub(crate) fn finish(session: &mut Session) -> Vec<SaveRefused> {
        let Some(mut closing) = Self::taken(session) else {
            return Vec::new();
        };
        closing.write(session);
        closing.refused
    }

    /// Gives the savings asked, waits for every saving given, and reads what came of each; when the
    /// close waits for none, those asked are refused, and those not answered yet too.
    fn write(&mut self, session: &mut Session) {
        if self.waits {
            let refused = self.files.save_at_close(session, &self.start);
            self.refused.extend(refused);
        } else {
            let asked = std::mem::take(&mut session.editor.scene.save_asked);
            self.refused
                .extend(asked.into_iter().map(|ask| SaveRefused {
                    id: ask.id,
                    path: ask.path,
                    why: UNWAITED.to_owned(),
                }));
        }
        for answer in self.files.end(self.waits) {
            let Answer::Saved {
                id,
                path,
                point,
                written,
            } = answer
            else {
                continue;
            };
            let scene = &mut session.editor.scene;
            scene.saving = scene.saving.saturating_sub(1);
            if let Err(why) = written {
                self.refused.push(SaveRefused { id, path, why });
            } else {
                session.editor.saved(id, &path, point);
            }
        }
        // Every saving is answered: the last asked still held is not written, and the next saving
        // no longer aims at its file.
        let scene = &mut session.editor.scene;
        (scene.last_save, scene.saving) = (None, 0);
        // Given and never answered: lost with a thread that panicked, or not waited for.
        for (id, path) in self.files.given.drain(..) {
            let why = if self.waits { "" } else { UNWAITED }.to_owned();
            self.refused.push(SaveRefused { id, path, why });
        }
    }
}

#[cfg(test)]
mod tests;
