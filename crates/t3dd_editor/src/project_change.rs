//! What the editor says of the change of its project
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! where it is, from the folder asked to the engine that serves it, or why it did not come to its
//! end. The state alone, read by the status bar, the view and `editor.project.get_change`; the
//! window plays the change ([`crate::app`]).

use crate::history::Point;
use crate::labels::Label;

/// Where a change of project is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ChangeStep {
    /// None is under way: the last one, if any, came to its end.
    #[default]
    Ready,
    /// The folder of the project is read, the engine of the one before still serving.
    Reading,
    /// The engine of the project before stops.
    Stopping,
    /// The engine of the project starts.
    Starting,
    /// The project did not open.
    Failed,
}

impl ChangeStep {
    /// Its name, as `editor.project.get_change` says it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Reading => "reading",
            Self::Stopping => "stopping",
            Self::Starting => "starting",
            Self::Failed => "failed",
        }
    }

    /// Whether a change is under way: another is refused.
    pub(crate) fn under_way(self) -> bool {
        matches!(self, Self::Reading | Self::Stopping | Self::Starting)
    }

    /// What the status bar says while a change is under way: from the reading of the folder on, the
    /// view still the one of the project before.
    pub(crate) fn task(self) -> Option<Label> {
        match self {
            Self::Reading => Some(Label::ProjectStarting),
            step => step.said(),
        }
    }

    /// What the view says while no engine draws the scene for a change; nothing at any other step.
    pub(crate) fn said(self) -> Option<Label> {
        match self {
            Self::Stopping => Some(Label::ProjectStopping),
            Self::Starting => Some(Label::ProjectStarting),
            Self::Ready | Self::Reading | Self::Failed => None,
        }
    }
}

/// Fixed (format): what a change waits for, in `waits_for` of `editor.project.get_change`: nothing.
pub(crate) const NOTHING: &str = "";
/// Fixed (format): a box or a question of the system the person has not answered yet.
pub(crate) const A_BOX: &str = "box";
/// Fixed (format): a world being made, or a scene being read.
pub(crate) const A_WORLD: &str = "world";

/// The change of project asked last.
#[derive(Debug, Default)]
pub(crate) struct ProjectChange {
    step: ChangeStep,
    /// The folder asked.
    project: String,
    /// The folder of the project whose engine served last: where the editor goes back to.
    served: String,
    /// Why it failed, in words.
    error: String,
    /// Whether no engine serves the editor: the same project asked again starts one.
    no_engine: bool,
    /// How many were asked since the launch: what tells one from another, the numbers of the calls
    /// starting again with each engine.
    asked: u64,
    /// What holds it while the folder is read already, as `editor.project.get_change` says it.
    waits_for: &'static str,
    /// The number of the call that asked it; zero for the project of the launch.
    invocation: u64,
    /// The state of the scene the call admitted: changes made after it are asked about.
    admitted: Option<Point>,
}

impl ProjectChange {
    /// The engine of `project` serves the editor, or none does (`no_engine`).
    pub(crate) fn serves(&mut self, project: String, no_engine: bool) {
        *self = Self {
            project: project.clone(),
            served: project,
            no_engine,
            invocation: self.invocation,
            asked: self.asked,
            ..Self::default()
        };
    }

    /// The project of `folder` is asked by the call `invocation`, the scene standing at `admitted`.
    pub(crate) fn ask(&mut self, folder: String, admitted: Point, invocation: u64) {
        self.invocation = invocation;
        self.asked += 1;
        self.waits_for = NOTHING;
        self.step = ChangeStep::Reading;
        self.project = folder;
        self.error.clear();
        self.admitted = Some(admitted);
    }

    /// The change goes on to `step`, no engine serving the editor.
    pub(crate) fn goes_on(&mut self, step: ChangeStep) {
        self.step = step;
        self.no_engine = true;
        self.waits_for = NOTHING;
    }

    /// The change ends without its project, for `why`.
    pub(crate) fn fail(&mut self, why: String) {
        self.step = ChangeStep::Failed;
        self.waits_for = NOTHING;
        self.error = why;
    }

    /// Whether the folder `folder`, read, is the one this change waits for: a folder read again
    /// before it was asked is not.
    pub(crate) fn reads(&self, folder: &str) -> bool {
        self.step == ChangeStep::Reading && self.project == folder
    }

    /// The engine stopped by itself.
    pub(crate) fn engine_stopped(&mut self) {
        self.no_engine = true;
    }

    pub(crate) fn step(&self) -> ChangeStep {
        self.step
    }

    pub(crate) fn project(&self) -> &str {
        &self.project
    }

    /// The folder of the project whose engine served last.
    pub(crate) fn served(&self) -> &str {
        &self.served
    }

    pub(crate) fn error(&self) -> &str {
        &self.error
    }

    /// Which one it is among those asked since the launch.
    pub(crate) fn asked(&self) -> u64 {
        self.asked
    }

    /// The folder read, the change waits for `what` ([`NOTHING`], [`A_BOX`], [`A_WORLD`]).
    pub(crate) fn wait_for(&mut self, what: &'static str) {
        self.waits_for = what;
    }

    pub(crate) fn waits_for(&self) -> &'static str {
        self.waits_for
    }

    /// The number of the call that asked it.
    pub(crate) fn invocation(&self) -> u64 {
        self.invocation
    }

    pub(crate) fn no_engine(&self) -> bool {
        self.no_engine
    }

    /// Whether the scene at `point`, with changes not saved or not, may close: nothing is lost that
    /// the call did not admit.
    pub(crate) fn admits(&self, unsaved: bool, point: Point) -> bool {
        !unsaved || self.admitted == Some(point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;

    /// A change goes from its call to the engine that serves, or fails and says why; another is
    /// refused meanwhile. Faults posed: a failure that keeps the step under way → no way to try
    /// again; the project served forgotten → nothing to go back to.
    #[test]
    fn a_change_says_where_it_is_and_what_it_goes_back_to() {
        let point = History::new(1).point();
        let mut change = ProjectChange::default();
        change.serves("/one".to_owned(), false);
        assert!(!change.step().under_way() && !change.no_engine());
        change.ask("/two".to_owned(), point, 7);
        assert_eq!(change.step().name(), "reading");
        assert!(change.step().said().is_none(), "the engine still draws");
        assert!(change.step().task().is_some(), "the status bar says it");
        for step in [ChangeStep::Stopping, ChangeStep::Starting] {
            change.goes_on(step);
            assert!(change.step().under_way() && change.no_engine());
            assert!(change.step().said().is_some(), "{step:?}");
        }
        change.fail("the disk".to_owned());
        assert!(!change.step().under_way(), "asked again");
        assert_eq!(
            (change.project(), change.served(), change.error()),
            ("/two", "/one", "the disk")
        );
        let asked = change.asked();
        change.wait_for(A_BOX);
        change.ask("/one".to_owned(), point, 7);
        assert_eq!(change.error(), "", "the error of before gone");
        assert_ne!(
            change.asked(),
            asked,
            "another, its call of the same number"
        );
        assert_eq!(change.waits_for(), NOTHING, "nothing holds the new one yet");
        change.serves("/one".to_owned(), false);
        assert_eq!(change.invocation(), 7, "its caller knows its end");
        assert_ne!(change.asked(), asked, "told from it once served too");
        assert_eq!(change.step(), ChangeStep::Ready);
    }

    /// The folder of the project open, read again, answers after another project was asked: it is not
    /// the one the change waits for, nor is any folder once the engine stops. Fault posed: any
    /// reading taken while a change is under way → the engine started again on the project before.
    #[test]
    fn a_folder_read_before_the_change_does_not_end_it() {
        let mut change = ProjectChange::default();
        change.serves("/one".to_owned(), false);
        change.ask("/two".to_owned(), History::new(1).point(), 1);
        assert!(!change.reads("/one"));
        assert!(change.reads("/two"));
        change.wait_for(A_WORLD);
        change.goes_on(ChangeStep::Stopping);
        assert!(!change.reads("/two"), "read already");
        assert_eq!(change.waits_for(), NOTHING, "nothing holds it any more");
    }

    /// Changes made after the call admitted it are asked about, never lost. Fault posed: any point
    /// admitted once called → a change made while the folder is read lost.
    #[test]
    fn changes_made_after_the_call_are_not_admitted() {
        let mut history = History::new(1);
        let mut change = ProjectChange::default();
        change.ask("/two".to_owned(), history.point(), 1);
        assert!(change.admits(true, history.point()), "those it forgets");
        history.reset();
        let later = history.point();
        assert!(!change.admits(true, later));
        assert!(change.admits(false, later), "nothing to lose");
    }
}
