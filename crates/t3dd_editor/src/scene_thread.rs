//! The thread of the files of the scenes as the window follows it: started at the first job, let go
//! once it is found gone (a panic), with the answers it gave before its end kept until they are
//! read, and what it held known: its savings, and its opening, answered as one refused.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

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
    /// The number of the last saving given: the savings a thread gone held are those up to it,
    /// never one given after.
    given: Option<u64>,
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
        let (saving, opening) = (job.saving(), job.opening());
        let given = files.give(job);
        self.files = Some(files);
        match given {
            Ok(()) => {
                self.given = saving.or(self.given);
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

    /// Gives, as the editor closes, the savings asked and not given yet, so that they are written
    /// before this is let go; an opening asked is given up, read by nobody. A thread found gone is
    /// replaced once for each. Why each saving that could not be given is lost;
    /// empty, the new thread gone too.
    pub(crate) fn save_at_close(
        &mut self,
        session: &mut Session,
        start: impl Fn() -> std::io::Result<SceneFiles>,
    ) -> Vec<String> {
        session.editor.scene.open_asked = None;
        let mut lost = Vec::new();
        for ask in std::mem::take(&mut session.editor.scene.save_asked) {
            let job = self.save_job(session, ask);
            let given = match self.give(job, &start) {
                Err(NotGiven::Gone(mut job)) => {
                    job.reads_first(self.read_first(session));
                    self.give(*job, &start)
                }
                given => given,
            };
            match given {
                Ok(()) => {}
                Err(NotGiven::NoThread(why)) => lost.push(why),
                Err(NotGiven::Gone(_)) => lost.push(String::new()),
            }
        }
        lost
    }

    /// The next answer, those of a thread gone first; `Err` once the thread ended on a panic and
    /// every answer it gave is read: it is then forgotten, and the opening it held comes next, as
    /// one refused.
    pub(crate) fn take(&mut self) -> Option<Result<Answer, ()>> {
        if let Some(answer) = self.unread.pop_front() {
            return Some(Ok(answer));
        }
        let answer = self.files.as_ref()?.take()?;
        match &answer {
            Ok(Answer::Opened { .. }) => self.opening = None,
            Ok(Answer::Saved { .. }) => {}
            Err(()) => self.let_go(),
        }
        Some(answer)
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
        &self,
        saving: &mut u32,
        last_save: &mut Option<(u64, A)>,
        after_save: &mut Option<(u64, B)>,
    ) -> bool {
        let answered = t3dd_base::saturated_u32(self.unread_savings().count());
        let lost = *saving > answered;
        *saving = answered.min(*saving);
        self.forget(last_save);
        self.forget(after_save);
        lost
    }

    /// Empties `slot` when it waits for a saving given to the thread gone and never answered.
    fn forget<T>(&self, slot: &mut Option<(u64, T)>) {
        if let (Some((id, _)), Some(given)) = (slot.as_ref(), self.given)
            && *id <= given
            && !self.unread_savings().any(|known| known == *id)
        {
            *slot = None;
        }
    }

    /// The savings answered by a thread gone and not read yet.
    fn unread_savings(&self) -> impl Iterator<Item = u64> + '_ {
        self.unread.iter().filter_map(|answer| match answer {
            Answer::Saved { id, .. } => Some(*id),
            Answer::Opened { .. } => None,
        })
    }
}

#[cfg(test)]
mod tests;
