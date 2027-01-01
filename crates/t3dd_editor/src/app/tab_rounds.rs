//! The projects the command line opens in tabs (`--tab`), and the returns to them it measures
//! (`--returns`): what a return costs is read in the window itself, from the command to the engine
//! that serves the project (`bench/editeur-projets-en-onglets`).

use std::path::Path;

use super::*;
use crate::project_change::ProjectChange;

/// Where the rounds of a launch are.
#[derive(Debug, Default)]
pub(super) struct TabRounds {
    /// The project of the launch, then those of the tabs, once its engine serves it.
    ring: Vec<String>,
    /// The projects shown by the rounds so far: the tabs first, then the returns.
    shown: usize,
    /// The project asked, and when.
    asked: Option<(String, Instant)>,
}

/// What the rounds do at a turn of the loop.
#[derive(Debug, PartialEq)]
enum Round {
    /// Nothing: a project is on its way, or every one was shown.
    Nothing,
    /// Show this project in its tab.
    Show(String),
    /// The project asked is served: a tab shown again or not (`again`), after `took`.
    Served { again: bool, took: Duration },
    /// The project asked did not open.
    Refused(String),
}

impl TabRounds {
    /// What to do at `now`, the change of project being where `change` says, for the tabs and the
    /// returns of `options`.
    fn turn(&mut self, change: &ProjectChange, options: &Options, now: Instant) -> Round {
        let tabs = options.tabs.len();
        if let Some((folder, since)) = self.asked.take_if(|(folder, _)| {
            let here = change.project() == folder.as_str();
            here && matches!(change.step(), ChangeStep::Ready | ChangeStep::Failed)
        }) {
            if change.step() == ChangeStep::Failed {
                // The others are not opened: the first refusal is the one said.
                self.shown = usize::MAX;
                return Round::Refused(folder);
            }
            self.shown += 1;
            return Round::Served {
                again: self.shown > tabs,
                took: now.saturating_duration_since(since),
            };
        }
        let rounds = tabs.saturating_add(options.returns.unwrap_or_default());
        let idle = change.step() == ChangeStep::Ready && !change.no_engine();
        if self.asked.is_some() || self.shown >= rounds || !idle {
            return Round::Nothing;
        }
        if self.ring.is_empty() {
            self.ring.push(absolute(Path::new(change.served())));
            self.ring
                .extend(options.tabs.iter().map(|tab| absolute(tab)));
        }
        // The tabs in their order, then the project of the launch and the tabs again, in turn.
        let next = self.ring[(self.shown + 1) % self.ring.len()].clone();
        self.asked = Some((next.clone(), now));
        Round::Show(next)
    }
}

/// The whole path of `folder`, as the command that opens a project keeps it.
fn absolute(folder: &Path) -> String {
    let whole = std::path::absolute(folder);
    whole.as_deref().unwrap_or(folder).display().to_string()
}

impl Running {
    /// Opens the tabs of the command line, then goes back to them as many times as it asks, one at a
    /// time; the journal of the events says what each took. Refused with the folder that did not open.
    pub(super) fn turn_tabs(
        &mut self,
        rounds: &mut TabRounds,
        options: &Options,
    ) -> Result<(), String> {
        let editor = &self.session.editor;
        match rounds.turn(&editor.change, options, Instant::now()) {
            Round::Nothing => Ok(()),
            Round::Show(folder) => {
                self.woken = true;
                self.open_at(OpenSecond::Tab, folder, Source::Window);
                Ok(())
            }
            Round::Served { again, took } => {
                self.woken = true;
                self.events.fact(format_args!(
                    "tab: {} in {:.3} ms, {} open, {} bytes counted",
                    if again { "back" } else { "opened" },
                    millis(took),
                    editor.tabs.folders().len(),
                    t3dd_alloc::tagged_bytes(),
                ));
                Ok(())
            }
            Round::Refused(folder) => Err(format!("--tab: {folder} did not open")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The options of the command line `line`.
    fn given(line: &str) -> Box<Options> {
        let words = line.split(' ').map(std::ffi::OsString::from);
        let Ok(Parsed::Run(options)) = args::parse(words) else {
            panic!("the arguments are read");
        };
        options
    }

    /// The tabs of the command line open in their order, each once the one before is served; then the
    /// returns go around the project of the launch and the tabs; then nothing more. Fault posed: the
    /// next project asked while one is on its way, a tab asked twice in a row.
    #[test]
    fn the_tabs_of_the_command_line_open_then_are_shown_again_in_turn() {
        let options = given("--tab /work/B --tab /work/C --returns 4");
        let mut rounds = TabRounds::default();
        let mut change = ProjectChange::default();
        let start = Instant::now();
        let took = Duration::from_millis(5);
        change.serves("/work/A".to_owned(), true);
        let waits = rounds.turn(&change, &options, start);
        assert_eq!(waits, Round::Nothing, "no engine serves the first yet");
        change.serves("/work/A".to_owned(), false);
        for (rank, folder) in ["B", "C", "A", "B", "C", "A"].into_iter().enumerate() {
            let folder = format!("/work/{folder}");
            let asks = rounds.turn(&change, &options, start);
            assert_eq!(asks, Round::Show(folder.clone()));
            let waits = rounds.turn(&change, &options, start);
            assert_eq!(waits, Round::Nothing, "one at a time");
            change.serves(folder, false);
            let again = rank >= options.tabs.len();
            let served = rounds.turn(&change, &options, start + took);
            assert_eq!(served, Round::Served { again, took });
        }
        let ends = rounds.turn(&change, &options, start);
        assert_eq!(ends, Round::Nothing, "every return made");
    }

    /// A folder of `--tab` that does not open is said, and the others are not opened. Fault posed: the
    /// refusal taken for a project on its way, waited for without an end.
    #[test]
    fn a_tab_of_the_command_line_that_does_not_open_is_said() {
        let options = given("--tab /work/B --tab /work/C");
        let mut rounds = TabRounds::default();
        let mut change = ProjectChange::default();
        let now = Instant::now();
        change.serves("/work/A".to_owned(), false);
        let asks = rounds.turn(&change, &options, now);
        assert_eq!(asks, Round::Show("/work/B".to_owned()));
        change.ask("/work/B".to_owned(), crate::history::Point::Empty(0), 0);
        change.fail("unread".to_owned().into());
        let refused = rounds.turn(&change, &options, now);
        assert_eq!(refused, Round::Refused("/work/B".to_owned()));
        change.serves("/work/A".to_owned(), false);
        let ends = rounds.turn(&change, &options, now);
        assert_eq!(ends, Round::Nothing, "the others are not opened");
    }
}
