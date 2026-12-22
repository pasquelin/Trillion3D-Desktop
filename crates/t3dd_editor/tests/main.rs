//! The program `t3dd-editor`, launched as a person would.

use std::process::{Command, Stdio};

/// The stream of errors closed by its reader (`2>&1 | head -1`): the message is lost and the
/// editor goes on, here to the status of its refusal. A panic of the write ended it on another.
/// Fault seen failing: the message written by `eprintln!`.
#[test]
fn a_message_no_one_reads_does_not_stop_the_editor() {
    let Ok((reader, writer)) = std::io::pipe() else {
        panic!("a pipe is made");
    };
    drop(reader);
    let ended = Command::new(env!("CARGO_BIN_EXE_t3dd-editor"))
        .arg("--an-option-it-does-not-have")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(writer)
        .status();
    assert_eq!(ended.ok().and_then(|status| status.code()), Some(1));
}
