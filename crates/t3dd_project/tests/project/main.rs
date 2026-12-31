//! The `project.*` commands played on games made in a test directory, against a small
//! engine written there: the three outputs with and without a module, built and proved on
//! their binaries; the build mark and the options of the multiplayer; the line of the
//! allocator per target; the load fingerprints; each action of the module window through
//! its command; and the preparation for git, which runs the system's `git` in the test
//! directory only, never in the repository; and the module a game declares in its own
//! manifest.

mod game_module;
mod outputs;
mod support;
mod vcs;
mod window;
