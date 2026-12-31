//! The program `t3dd-editor`: opens the editor of the engine (`t3dd_editor`) with the arguments of
//! its command line. `--help` lists them.

use std::process::ExitCode;

use t3dd_editor::{EditorOptions, run_windowed};

fn main() -> ExitCode {
    run_windowed(EditorOptions::from_command_line())
}
