//! The command line of the tool: what it accepts, and its help.

use crate::error::{Error, Result};

/// Name of the command that verifies the crate graph.
const CRATE_GRAPH_COMMAND: &str = "crate-graph";

/// Name of the command that prints the help.
const HELP_COMMAND: &str = "help";

/// The options that ask for the help, wherever they are written.
const HELP_OPTIONS: [&str; 2] = ["--help", "-h"];

/// What the tool is asked to do.
#[derive(Debug)]
pub enum Invocation {
    /// Print the help.
    Help,
    /// Verify the layers and the absence of cycles in the crate graph.
    CrateGraph,
}

/// The help of the tool.
pub fn usage() -> String {
    format!(
        "Workspace tooling. Every command runs without interaction and answers in JSON on\n\
         standard output; errors go to standard error.\n\
         \n\
         Usage:\n\
         \x20 cargo xtask {CRATE_GRAPH_COMMAND}\n\
         \x20 cargo xtask {HELP_COMMAND}\n\
         \n\
         {CRATE_GRAPH_COMMAND}: fails if a crate depends on a higher layer, if crates depend on one\n\
         another in a circle, or if the declarations of the layers disagree.\n\
         \n\
         Exit status: 0 on success, 1 on failure, 2 on a command line that is not understood.\n",
    )
}

/// Reads the arguments of the tool, without the name of the program.
pub fn parse(arguments: &[String]) -> Result<Invocation> {
    // Asking for help wins over the rest of the line.
    if arguments
        .iter()
        .any(|argument| HELP_OPTIONS.contains(&argument.as_str()))
    {
        return Ok(Invocation::Help);
    }
    let mut arguments = arguments.iter();
    match arguments.next().map(String::as_str) {
        None => Err(Error::Usage(
            "no command given. Run `cargo xtask help`".to_owned(),
        )),
        Some(HELP_COMMAND) => Ok(Invocation::Help),
        Some(CRATE_GRAPH_COMMAND) => match arguments.next() {
            None => Ok(Invocation::CrateGraph),
            Some(extra) => Err(Error::Usage(format!(
                "`{CRATE_GRAPH_COMMAND}` takes no argument, and `{extra}` was given"
            ))),
        },
        Some(other) => Err(Error::Usage(format!(
            "unknown command `{other}`. Run `cargo xtask help`"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn reads_the_commands() -> Result<()> {
        assert!(matches!(
            parse(&words("crate-graph"))?,
            Invocation::CrateGraph
        ));
        for help in ["help", "--help", "-h", "crate-graph --help"] {
            assert!(matches!(parse(&words(help))?, Invocation::Help), "{help}");
        }
        Ok(())
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for line in ["", "measure", "crate-graph now"] {
            assert!(
                matches!(parse(&words(line)), Err(Error::Usage(_))),
                "`{line}` should be refused"
            );
        }
    }

    #[test]
    fn documents_every_command() {
        let usage = usage();
        for command in [CRATE_GRAPH_COMMAND, HELP_COMMAND] {
            assert!(usage.contains(command), "{command}");
        }
    }
}
