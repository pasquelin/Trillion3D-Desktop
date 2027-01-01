//! The rescue copies written while the person works
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md,
//! "Copie de secours pendant le travail"): an editor killed, or a power cut, loses at most
//! `editor.scene_file.rescue_every_s` of work. Each project open has its own, those of the tabs not
//! shown comprised. The scene is read on the main thread a part at a turn
//! (`editor.scene_file.rescue_objects_a_turn`), written by the thread of the files. The copy is then the
//! one its scene was restored from ([`super::Rescue::restored`]): what removes that one, once the
//! scene is saved or its changes forgotten, removes this one.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Bounds, Offer, Rescue, target};
use crate::history::{History, Point};
use crate::scene_file::{Job, Rescued};
use crate::session::{Editor, SceneDocument, Session};
use crate::swarm::{EntityValues, GivenNames, Swarm};

/// Where the copy of a scene is, as the person works.
#[derive(Debug, Default)]
pub(crate) struct Keeping {
    /// The state of the scene its copy holds.
    holds: Option<Point>,
    /// The copy given to the thread of the files, and the state it will hold.
    writing: Option<(PathBuf, Point)>,
    /// When the changes its copy lacks are to be written.
    due: Option<Instant>,
    /// The scene read so far, for the copy due.
    reading: Option<Reading>,
    /// Why the last writing was refused.
    refused: Option<String>,
}

/// A scene read a part at a turn, as it stood at `point`.
struct Reading {
    point: Point,
    values: Vec<EntityValues>,
    given: Vec<String>,
}

impl std::fmt::Debug for Reading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reading")
            .field("point", &self.point)
            .field("values", &self.values.len())
            .finish_non_exhaustive()
    }
}

/// What a read of the copy of a scene says ([`Keeping::state`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct State<'a> {
    /// Its file, once it is written.
    pub(crate) copy: Option<&'a Path>,
    /// Whether it holds every change not saved.
    pub(crate) whole: bool,
    /// Why the last writing was refused.
    pub(crate) refused: Option<&'a str>,
}

impl Keeping {
    /// The scene at `point` is what its copy holds: it was just restored from it.
    pub(crate) fn restored_at(&mut self, point: Point) {
        *self = Self {
            holds: Some(point),
            ..Self::default()
        };
    }

    /// The thread of the files is gone with the copy it was given: written again when due.
    pub(crate) fn lost(&mut self) {
        self.writing = None;
    }

    /// The copy `restored` of the scene whose history is `history`, as it stands.
    pub(crate) fn state<'a>(&'a self, restored: Option<&'a Offer>, history: &History) -> State<'a> {
        let unsaved = history.unsaved_point();
        State {
            copy: restored.map(|offer| offer.copy.as_path()),
            whole: unsaved.is_none() || (restored.is_some() && self.holds == unsaved),
            refused: self.refused.as_deref(),
        }
    }
}

/// What the settings say of these copies.
#[derive(Clone, Copy)]
struct Rules {
    every: Duration,
    /// The most objects, then the most names, read at a turn.
    a_turn: usize,
    bounds: Bounds,
}

/// A scene whose copy is followed: that shown, or that of a tab.
struct Watched<'a> {
    swarm: &'a mut Swarm,
    names: &'a GivenNames,
    scene: &'a SceneDocument,
    history: &'a History,
    restored: Option<&'a Offer>,
    keeping: &'a mut Keeping,
    /// Whether it is of a tab not shown.
    apart: bool,
}

/// What a turn has to do for the copies.
#[derive(Default)]
pub(crate) struct Turn {
    /// The copy to give to the thread of the files.
    pub(crate) job: Option<Job>,
    /// When to look again, at the latest; none, nothing waits for a time.
    pub(crate) next: Option<Instant>,
}

/// Follows the copies of the scenes of `session` at `now`. While a world is made, that of the scene
/// shown waits.
pub(crate) fn follow(session: &mut Session, now: Instant) -> Turn {
    let files = session.settings.followed().scene_file.now();
    let (every, a_turn, most_bytes) = (
        Duration::from_secs(files.rescue_every_s.into()),
        usize::try_from(files.rescue_objects_a_turn).unwrap_or(usize::MAX),
        files.most_bytes,
    );
    let locks = session.settings.editor();
    let rules = Rules {
        every,
        a_turn,
        bounds: Bounds {
            most_bytes,
            lock_tries: locks.lock_tries_most,
            lock_pause: Duration::from_millis(u64::from(locks.lock_pause_ms)),
        },
    };
    let making = session.editor.edits_refused().is_some();
    let Session {
        swarm,
        names,
        editor,
        ids,
        ..
    } = session;
    let Editor {
        rescue,
        history,
        scene,
        tabs,
        ..
    } = editor;
    let Rescue {
        folder: Some(folder),
        restored,
        keeping,
        ..
    } = rescue
    else {
        return Turn::default();
    };
    let shown = (!making).then_some(Watched {
        swarm,
        names,
        scene,
        history,
        restored: restored.as_ref(),
        keeping,
        apart: false,
    });
    let parked = tabs.parked_mut().map(|place| Watched {
        swarm: &mut place.swarm,
        names: &place.names,
        scene: &place.editor.scene,
        history: &place.editor.history,
        restored: place.editor.restored.as_ref(),
        keeping: &mut place.editor.keeping,
        apart: true,
    });
    let mut next: Option<Instant> = None;
    for watched in shown.into_iter().chain(parked) {
        let turn = watched.follow(folder, rules, now, ids);
        next = next.into_iter().chain(turn.next).min();
        if turn.job.is_some() {
            // One at a turn: another scene is looked at on the next.
            return Turn {
                job: turn.job,
                next: Some(now),
            };
        }
    }
    Turn { job: None, next }
}

impl Watched<'_> {
    fn follow(
        mut self,
        folder: &Path,
        rules: Rules,
        now: Instant,
        ids: &mut t3dd_base::IdSource,
    ) -> Turn {
        let keeping = &mut *self.keeping;
        let Some(point) = self
            .history
            .unsaved_point()
            .filter(|_| !rules.every.is_zero())
        else {
            (keeping.due, keeping.reading) = (None, None);
            return Turn::default();
        };
        let holds = self.restored.is_some() && keeping.holds == Some(point);
        if holds || keeping.writing.is_some() {
            return Turn::default();
        }
        let due = *keeping.due.get_or_insert_with(|| now + rules.every);
        if now < due {
            return Turn {
                job: None,
                next: Some(due),
            };
        }
        match self.read(point, rules.a_turn) {
            // The rest at the next turn, which an image may come before.
            Ok(None) => Turn {
                job: None,
                next: Some(now),
            },
            Ok(Some(reading)) => {
                let key = ids.next();
                let copy = target(folder, self.restored, key);
                let job = crate::scene_thread::kept_job(
                    (reading.values, reading.given, self.scene),
                    (&copy, key),
                    self.restored,
                    (rules.bounds, self.apart),
                );
                self.keeping.writing = Some((copy, point));
                self.keeping.due = None;
                Turn {
                    job: Some(job),
                    next: None,
                }
            }
            Err(why) => {
                self.keeping.refused = Some(why);
                self.keeping.due = None;
                Turn {
                    job: None,
                    next: Some(now + rules.every),
                }
            }
        }
    }

    /// Reads the next part of the scene at `point`, `a_turn` objects then names at most: the whole of
    /// it once read. A scene changed since is read again from its first object.
    fn read(&mut self, point: Point, a_turn: usize) -> Result<Option<Reading>, String> {
        let count = self.swarm.still_count();
        let mut reading = match self.keeping.reading.take() {
            Some(reading) if reading.point == point && reading.values.len() <= count => reading,
            _ => Reading {
                point,
                values: Vec::with_capacity(count),
                given: Vec::with_capacity(self.names.all().len()),
            },
        };
        let before = reading.values.len();
        if before < count {
            self.swarm
                .still_values_after(&mut reading.values, a_turn.min(count - before))?;
            if reading.values.len() == before {
                return Err("a reading of the world: fewer objects than it counts".to_owned());
            }
        } else {
            let names = self.names.all();
            let from = reading.given.len();
            let end = from.saturating_add(a_turn).min(names.len());
            reading.given.extend_from_slice(&names[from..end]);
        }
        let whole = reading.values.len() == count && reading.given.len() == self.names.all().len();
        if whole {
            return Ok(Some(reading));
        }
        self.keeping.reading = Some(reading);
        Ok(None)
    }
}

/// What came of a copy written while the person works.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    /// The copy of a scene that is no longer open: nothing is to be kept of it.
    pub(crate) orphan: Option<Offer>,
    /// Whether it is to be told: the first of a scene, or a refusal that the writing before had not.
    pub(crate) told: bool,
}

/// Notes in `editor` what came of the copy `rescued`, in the scene it is of.
pub(crate) fn answered(editor: &mut Editor, rescued: &mut Rescued) -> Kept {
    let offer = rescued.held.take().map(|offer| *offer);
    let Editor { rescue, tabs, .. } = editor;
    let shown = (&mut rescue.keeping, &mut rescue.restored);
    let parked = tabs
        .parked_mut()
        .map(|place| (&mut place.editor.keeping, &mut place.editor.restored));
    let of = std::iter::once(shown).chain(parked).find(|(keeping, _)| {
        keeping
            .writing
            .as_ref()
            .is_some_and(|(copy, _)| *copy == rescued.copy)
    });
    let Some((keeping, restored)) = of else {
        return Kept {
            orphan: offer,
            told: false,
        };
    };
    let point = keeping.writing.take().map(|(_, point)| point);
    let told = match &rescued.written {
        Ok(_) => {
            keeping.holds = point;
            keeping.refused = None;
            let first = offer.is_some();
            if first {
                *restored = offer;
            }
            first
        }
        Err(why) => {
            let first = keeping.refused.is_none();
            keeping.refused = Some(why.clone());
            first
        }
    };
    Kept { orphan: None, told }
}

#[cfg(test)]
mod tests;
