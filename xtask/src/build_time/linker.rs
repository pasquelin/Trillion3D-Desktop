//! The linker a measured build links with: the one Cargo gives the compiler (`-C linker=`),
//! wherever it comes from, or the system's.
//!
//! Cargo merges what names a linker before the compiler sees it: the configuration files and
//! `--config` (`target.<target>.linker`, `rustflags`), `RUSTFLAGS`,
//! `CARGO_ENCODED_RUSTFLAGS`, `CARGO_TARGET_<TARGET>_LINKER`. Rather than read each place
//! again, and miss how Cargo orders them, the priming build, untimed, asks Cargo to write each
//! command of the compiler in its log (`--verbose`): the linker is the last `-C linker=` of
//! those commands, the last one the compiler takes. Where it came from is then told by the
//! places that can name it, in the order Cargo reads them.

use std::process::{Command, Stdio};

use super::Options;
use crate::process::shell_words;
use crate::provenance::Linker;

/// What a result says of a linker no command names: the system's.
const SYSTEM: &str = "system";

/// The variables of the flags of the compiler, the one Cargo reads first first, with what
/// separates two flags in each.
const FLAG_VARIABLES: [(&str, char); 2] =
    [("CARGO_ENCODED_RUSTFLAGS", '\u{1f}'), ("RUSTFLAGS", ' ')];

/// What a result says of a linker named by a `--config` of the measured build.
const GIVEN_CONFIGURATION: &str = "--config";

/// What a result says of a linker named by a configuration file of Cargo.
const CONFIGURATION_FILE: &str = "configuration file of Cargo";

/// The word of the flag of the compiler that names a linker, and its value's prefix.
const CODEGEN_FLAG: &str = "-C";
const LINKER_PREFIX: &str = "linker=";

/// What starts a command Cargo runs, in its verbose log.
const RUNNING: &str = "Running `";

/// What asks a linker for its version.
const VERSION_QUERY: &str = "--version";

/// The linker of the measured build, told from the linker the commands of the priming build
/// name (`named`, from [`named_linker`]), the options of the measure, the host target `host`,
/// the version of the system's linker `system_version`, and the variables `variable` gives.
pub(super) fn effective(
    named: Option<String>,
    options: &Options,
    host: Option<&str>,
    system_version: Option<&str>,
    variable: &dyn Fn(&str) -> Option<String>,
) -> Linker {
    let Some(program) = named else {
        return Linker {
            version: system_version.map(str::to_owned),
            program: None,
            source: SYSTEM.to_owned(),
        };
    };
    let source = source_of(&program, options, host, variable);
    Linker {
        version: version_of(&program),
        program: Some(program),
        source,
    }
}

/// The linker the last command of the compiler in `log` names, by its last `-C linker=`.
pub(super) fn named_linker(log: &str) -> Option<String> {
    log.lines().rev().find_map(|line| {
        let command = line.split_once(RUNNING)?.1.strip_suffix('`')?;
        linker_in(&shell_words(command))
    })
}

/// The value of the last `-C linker=…` (or `-Clinker=…`) among `words`.
fn linker_in(words: &[String]) -> Option<String> {
    let joined = format!("{CODEGEN_FLAG}{LINKER_PREFIX}");
    let mut found = None;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word == CODEGEN_FLAG {
            if let Some(value) = words
                .next()
                .and_then(|next| next.strip_prefix(LINKER_PREFIX))
            {
                found = Some(value.to_owned());
            }
        } else if let Some(value) = word.strip_prefix(&joined) {
            found = Some(value.to_owned());
        }
    }
    found
}

/// Where the linker `program` comes from: a variable of the flags of the compiler, the
/// variable of the linker of the host target, a `--config` of the measured build, or a
/// configuration file.
fn source_of(
    program: &str,
    options: &Options,
    host: Option<&str>,
    variable: &dyn Fn(&str) -> Option<String>,
) -> String {
    for (name, separator) in FLAG_VARIABLES {
        if let Some(flags) = variable(name) {
            let words: Vec<String> = flags
                .split(separator)
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect();
            if linker_in(&words).as_deref() == Some(program) {
                return name.to_owned();
            }
        }
    }
    if let Some(host) = host {
        let name = format!(
            "CARGO_TARGET_{}_LINKER",
            host.to_ascii_uppercase().replace(['-', '.'], "_")
        );
        if variable(&name).as_deref() == Some(program) {
            return name;
        }
    }
    if options
        .cargo_arguments
        .iter()
        .any(|argument| argument.contains("linker"))
    {
        return GIVEN_CONFIGURATION.to_owned();
    }
    CONFIGURATION_FILE.to_owned()
}

/// The first line the linker `program` writes when asked for its version, on its output or
/// its error stream; `None` when it does not run or says nothing.
fn version_of(program: &str) -> Option<String> {
    let output = Command::new(program)
        .arg(VERSION_QUERY)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    [output.stdout, output.stderr].iter().find_map(|printed| {
        let text = String::from_utf8_lossy(printed);
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_time::Measure;
    use crate::build_time::fixture::options;

    /// A verbose log that runs the compiler with `flags`, then a build script.
    fn log_with(flags: &str) -> String {
        format!(
            "   Compiling leaf v0.0.0 (/w/leaf)\n     \
             Running `/t/rustc --crate-name leaf --edition=2024 {flags}`\n     \
             Running `/w/target/debug/build/x/build-script-build`\n"
        )
    }

    fn variables(
        pairs: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    /// A case of the linker: the flags the compiler receives, the options of the measure, the
    /// variables set, the program expected and its source.
    type Case<'a> = (
        &'a str,
        &'a Options,
        &'static [(&'static str, &'static str)],
        Option<&'a str>,
        &'a str,
    );

    #[test]
    fn resolves_the_linker_on_each_source() {
        let plain = options(Measure::Cold);
        let mut given = options(Measure::Cold);
        given.cargo_arguments = vec![
            "--config".to_owned(),
            "target.aarch64-apple-darwin.linker=\"rust-lld\"".to_owned(),
        ];
        let host = Some("aarch64-apple-darwin");
        let cases: [Case; 6] = [
            // Nothing names one: the system's.
            ("-C opt-level=1", &plain, &[], None, "system"),
            // A configuration file names it.
            (
                "-C linker=clang",
                &plain,
                &[],
                Some("clang"),
                "configuration file of Cargo",
            ),
            // A `--config` of the measured build.
            (
                "-C linker=rust-lld",
                &given,
                &[],
                Some("rust-lld"),
                "--config",
            ),
            // The variable of the host target, which Cargo gives as `-C linker=`.
            (
                "-C linker=/opt/ld64",
                &plain,
                &[("CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER", "/opt/ld64")],
                Some("/opt/ld64"),
                "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER",
            ),
            // RUSTFLAGS, written last, wins over a linker of the configuration.
            (
                "-C linker=clang -C linker=wild",
                &plain,
                &[("RUSTFLAGS", "-C linker=wild")],
                Some("wild"),
                "RUSTFLAGS",
            ),
            // The encoded flags, read first by Cargo, in the joined spelling.
            (
                "-Clinker=mold",
                &plain,
                &[(
                    "CARGO_ENCODED_RUSTFLAGS",
                    "-Clinker=mold\u{1f}-Copt-level=1",
                )],
                Some("mold"),
                "CARGO_ENCODED_RUSTFLAGS",
            ),
        ];
        for (flags, options, set, program, source) in cases {
            let linker = effective(
                named_linker(&log_with(flags)),
                options,
                host,
                Some("ld version 1"),
                &variables(set),
            );
            assert_eq!(linker.program.as_deref(), program, "{flags}");
            assert_eq!(linker.source, source, "{flags}");
            if program.is_none() {
                assert_eq!(linker.version.as_deref(), Some("ld version 1"));
            }
        }
    }

    #[test]
    fn takes_the_last_linker_the_compiler_receives() {
        let log = format!(
            "{}{}",
            log_with("-C linker=first"),
            log_with("'-C' 'linker=/a b/second'")
        );
        assert_eq!(named_linker(&log).as_deref(), Some("/a b/second"));
        assert_eq!(named_linker("no command\n"), None);
    }

    #[test]
    fn asks_a_linker_for_its_version() {
        assert!(version_of("cargo").is_some_and(|line| line.starts_with("cargo ")));
        assert_eq!(version_of("xtask-test-no-such-linker"), None);
    }
}
