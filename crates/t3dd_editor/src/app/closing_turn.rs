//! What a turn of the loop plays of a close on the window ([`crate::closing`]).

use super::*;

/// The window, as a turn of the loop plays a close on it.
pub(super) struct ClosingTurn<'a> {
    running: &'a mut Running,
    event_loop: &'a ActiveEventLoop,
    /// Whether the self-test runs: it answers the question the system would show.
    #[cfg(feature = "self-test")]
    pub(super) testing: bool,
}

impl Running {
    /// The turn `event_loop` plays, for a close.
    pub(super) fn closing_turn<'a>(
        &'a mut self,
        event_loop: &'a ActiveEventLoop,
    ) -> ClosingTurn<'a> {
        ClosingTurn {
            running: self,
            event_loop,
            #[cfg(feature = "self-test")]
            testing: false,
        }
    }
}

impl closing::CloseWindow for ClosingTurn<'_> {
    fn leaves(&mut self) -> &mut Leaves {
        &mut self.running.leaves
    }

    fn now(&self) -> closing::Now {
        self.running.close_now()
    }

    fn free(&self) -> bool {
        !self.running.system_box_open()
    }

    fn answer(&mut self) -> Option<asks::Keep> {
        let answer = self.running.scene_ask.as_mut()?.answer()?;
        self.running.scene_ask = None;
        Some(answer)
    }

    fn does(&mut self, next: CloseNext) {
        // The test keeps the scene open, as Cancel does.
        #[cfg(feature = "self-test")]
        if self.testing && matches!(next, CloseNext::Show(_)) {
            self.running.scene_ask = Some(asks::answered_now(asks::Keep::Stay));
            self.running.woken = true;
            return;
        }
        self.running.do_next(next);
    }

    fn play_calls(&mut self) {
        self.running.boundary(self.event_loop);
        self.running.take_made_world();
    }

    fn read_disk(&mut self) {
        self.running.take_scene_answers();
    }

    fn take_given_up(&mut self) -> bool {
        let given_up = std::mem::take(&mut self.running.session.editor.close_given_up);
        if given_up && let Some(after) = self.running.save_box_after() {
            after.take_if(|leaving| leaving.quits());
        }
        given_up
    }

    fn close_late(&mut self) {
        let files = self.running.session.settings.followed().scene_file.now();
        let most = closing::Wait::of(files).most.as_millis();
        t3dd_base::say_error!("t3dd-editor: closing, the disk did not answer within {most} ms");
        self.running.events.fact(format_args!(
            "closing: the disk did not answer within {most} ms \
             (editor.scene_file.close_wait_most_ms): waited for no more"
        ));
        self.running.session.editor.close_late();
    }

    fn close_step(&mut self) -> CloseStep {
        self.running.session.editor.close_step()
    }

    fn exit(&mut self) {
        self.event_loop.exit();
    }
}
