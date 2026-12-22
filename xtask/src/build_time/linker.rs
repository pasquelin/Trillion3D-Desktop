//! The linker a measured build links with: the one Cargo gives the compiler (`-C linker=`),
//! wherever it comes from, or the system's.
//!
//! Cargo merges what names a linker before the compiler sees it: the configuration files and
//! `--config` (`target.<target>.linker`, `rustflags`), `RUSTFLAGS`,
//! `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_<TARGET>_RUSTFLAGS`,
//! `CARGO_TARGET_<TARGET>_LINKER`. Rather than read each place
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
const FLAG_VARIABLES: &[(&str, char)] =
    &[("CARGO_ENCODED_RUSTFLAGS", '\u{1f}'), ("RUSTFLAGS", ' ')];

/// Fixed (standard): the backslashes of a command line of Windows that stand for one, before a
/// quote: two make one, and one left over escapes the quote (the rules of `CommandLineToArgvW`).
const BACKSLASHES_PER_ESCAPE: usize = 2;

/// What a result says of a linker named by a `--config` of the measured build.
const GIVEN_CONFIGURATION: &str = CONFIG_OPTION;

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

/// The linker the last command of the compiler in `log` names, by its last `-C linker=`. Cargo
/// quotes the words of a command as the shell of its system reads them: a POSIX shell, or
/// the rules of Windows.
pub(super) fn named_linker(log: &str) -> Option<String> {
    let split: fn(&str) -> Vec<String> = if cfg!(windows) {
        windows_words
    } else {
        shell_words
    };
    log.lines().rev().find_map(|line| {
        let command = line.split_once(RUNNING)?.1.strip_suffix('`')?;
        linker_in(&split(command))
    })
}

/// Splits a command line as a program of Windows reads its arguments: words separated by
/// spaces or tabs outside double quotes; a double quote opens or closes a quoted part; a run
/// of backslashes is literal, but before a double quote, where each pair gives one backslash
/// and an odd one left makes the quote literal.
fn windows_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quoted = false;
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                let mut backslashes = 1;
                while characters.next_if_eq(&'\\').is_some() {
                    backslashes += 1;
                }
                in_word = true;
                if characters.peek() == Some(&'"') {
                    word.extend(std::iter::repeat_n(
                        '\\',
                        backslashes / BACKSLASHES_PER_ESCAPE,
                    ));
                    if backslashes % BACKSLASHES_PER_ESCAPE == 1 {
                        characters.next();
                        word.push('"');
                    }
                } else {
                    word.extend(std::iter::repeat_n('\\', backslashes));
                }
            }
            '"' => {
                in_word = true;
                quoted = !quoted;
            }
            ' ' | '\t' if !quoted => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            other => {
                in_word = true;
                word.push(other);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    words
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

/// Where the linker `program` comes from, the places Cargo puts last on the command of the
/// compiler first: a variable of the flags of the compiler (`CARGO_ENCODED_RUSTFLAGS`,
/// `RUSTFLAGS`, then those of the target, `CARGO_TARGET_<TARGET>_RUSTFLAGS`, and of every
/// build, `CARGO_BUILD_RUSTFLAGS`), the variable of the linker of the target
/// (`CARGO_TARGET_<TARGET>_LINKER`), a `--config` of the measured build that gives the same
/// linker, or a configuration file. The target is the one `--target` gives among the
/// arguments of Cargo, else the one `CARGO_BUILD_TARGET` gives, the host's otherwise.
fn source_of(
    program: &str,
    options: &Options,
    host: Option<&str>,
    variable: &dyn Fn(&str) -> Option<String>,
) -> String {
    let target = given_target(&options.cargo_arguments)
        .map(str::to_owned)
        .or_else(|| variable(BUILD_TARGET))
        .or_else(|| host.map(str::to_owned));
    let of_target = |suffix: &str| {
        target.as_deref().map(|target| {
            format!(
                "{TARGET_VARIABLE_PREFIX}{}_{suffix}",
                target.to_ascii_uppercase().replace(['-', '.'], "_")
            )
        })
    };
    let flag_variables = FLAG_VARIABLES
        .iter()
        .map(|&(name, separator)| (name.to_owned(), separator))
        .chain(of_target(RUSTFLAGS_SUFFIX).map(|name| (name, ' ')))
        .chain([(BUILD_RUSTFLAGS.to_owned(), ' ')]);
    for (name, separator) in flag_variables {
        if let Some(flags) = variable(&name) {
            let words: Vec<String> = flags
                .split(separator)
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect();
            if linker_in(&words).as_deref() == Some(program) {
                return name;
            }
        }
    }
    // Cargo makes a relative path of the variable absolute too: compared as a configuration is.
    if let Some(name) = of_target(LINKER_SUFFIX)
        && variable(&name).is_some_and(|written| same_linker(&written, program))
    {
        return name;
    }
    if configurations(&options.cargo_arguments).any(|config| names_linker(config, program)) {
        return GIVEN_CONFIGURATION.to_owned();
    }
    CONFIGURATION_FILE.to_owned()
}

/// What starts the variables of Cargo of one target, followed by the target in capitals.
const TARGET_VARIABLE_PREFIX: &str = "CARGO_TARGET_";
/// What ends the variable of the flags of the compiler of one target.
const RUSTFLAGS_SUFFIX: &str = "RUSTFLAGS";
/// What ends the variable of the linker of one target.
const LINKER_SUFFIX: &str = "LINKER";
/// The variable of the flags of the compiler of every build.
const BUILD_RUSTFLAGS: &str = "CARGO_BUILD_RUSTFLAGS";
/// The variable of the target of every build, when `--target` does not give one.
const BUILD_TARGET: &str = "CARGO_BUILD_TARGET";
/// The option of Cargo that names the target of a build.
const TARGET_OPTION: &str = "--target";
/// The option of Cargo that sets a key of its configuration.
pub(super) const CONFIG_OPTION: &str = "--config";
/// The key of the configuration, or the word of the flag, that names a linker.
const LINKER_KEY: &str = "linker";

/// The value of the last `--target` among the arguments of Cargo `arguments`.
fn given_target(arguments: &[String]) -> Option<&str> {
    option_values(arguments, TARGET_OPTION).last()
}

/// The values of each `--config` among the arguments of Cargo `arguments`.
pub(super) fn configurations(arguments: &[String]) -> impl Iterator<Item = &str> {
    option_values(arguments, CONFIG_OPTION)
}

/// The values of each `option` among `arguments`, written `option value` or `option=value`.
fn option_values<'a>(arguments: &'a [String], option: &'a str) -> impl Iterator<Item = &'a str> {
    let mut words = arguments.iter();
    std::iter::from_fn(move || {
        while let Some(word) = words.next() {
            if word == option {
                return words.next().map(String::as_str);
            }
            if let Some(value) = word
                .strip_prefix(option)
                .and_then(|rest| rest.strip_prefix('='))
            {
                return Some(value);
            }
        }
        None
    })
}

/// Whether the configuration `config` (`key=value`, as `--config` takes it) gives the linker
/// `program`: a `linker` key, or a `linker=` flag in a list of flags, set to it, quoted or not
/// ([`same_linker`]). A value between quotes ends at its quote; another, as in the flags written
/// in one text (`-C linker=wild -C opt-level=3`), at the first space too.
fn names_linker(config: &str, program: &str) -> bool {
    config.match_indices(LINKER_KEY).any(|(at, _)| {
        let rest = config[at + LINKER_KEY.len()..].trim_start();
        let Some(value) = rest.strip_prefix('=') else {
            return false;
        };
        let value = value.trim_start();
        let (value, end) = match value.strip_prefix(['"', '\'']) {
            Some(quoted) => (quoted, quoted.find(['"', '\''])),
            None => (
                value,
                value.find(|character: char| {
                    character.is_whitespace() || ['"', '\'', ',', ']'].contains(&character)
                }),
            ),
        };
        let end = end.unwrap_or(value.len());
        // A backslash is doubled in a string of TOML.
        same_linker(&value[..end].replace(TOML_BACKSLASH, "\\"), program)
    })
}

/// A backslash as a string of TOML between double quotes writes it.
const TOML_BACKSLASH: &str = "\\\\";

/// Whether the linker `written` in a configuration is the program `program` the compiler
/// receives: the same, or, for a path, its end at a separator. Cargo makes a relative path
/// that holds a separator absolute before the compiler sees it.
fn same_linker(written: &str, program: &str) -> bool {
    if written.is_empty() {
        return false;
    }
    if written == program {
        return true;
    }
    written.contains(std::path::is_separator)
        && program
            .strip_suffix(written)
            .is_some_and(|before| before.ends_with(std::path::is_separator))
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
    fn resolves_the_linker_on_each_source() -> crate::error::Result<()> {
        let plain = options(Measure::Cold)?;
        let mut given = options(Measure::Cold)?;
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
        Ok(())
    }

    /// The other places that name a linker: the flags of every build and of the target given
    /// by `--target`, the linker of that target, and a `--config` counted only when it gives
    /// the same linker.
    #[test]
    fn tells_the_flags_of_the_target_and_of_every_build() -> crate::error::Result<()> {
        let plain = options(Measure::Cold)?;
        let mut for_linux = options(Measure::Cold)?;
        for_linux.cargo_arguments =
            vec!["--target".to_owned(), "x86_64-unknown-linux-gnu".to_owned()];
        let mut other_config = options(Measure::Cold)?;
        other_config.cargo_arguments = vec![
            "--config".to_owned(),
            "target.aarch64-apple-darwin.linker=\"clang\"".to_owned(),
        ];
        let mut flag_config = options(Measure::Cold)?;
        flag_config.cargo_arguments = vec![
            "--config=target.aarch64-apple-darwin.rustflags=[\"-C\", \"linker=wild\"]".to_owned(),
        ];
        let host = Some("aarch64-apple-darwin");
        let cases: [Case; 6] = [
            (
                "-C linker=wild",
                &plain,
                &[("CARGO_BUILD_RUSTFLAGS", "-C linker=wild")],
                Some("wild"),
                "CARGO_BUILD_RUSTFLAGS",
            ),
            (
                "-C linker=wild",
                &plain,
                &[(
                    "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS",
                    "-C linker=wild",
                )],
                Some("wild"),
                "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS",
            ),
            // The target `--target` gives, not the host.
            (
                "-C linker=/opt/ld",
                &for_linux,
                &[
                    ("CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER", "/opt/ld"),
                    ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", "/opt/ld"),
                ],
                Some("/opt/ld"),
                "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER",
            ),
            (
                "-C linker=/opt/ld",
                &for_linux,
                &[("CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER", "/opt/ld")],
                Some("/opt/ld"),
                "configuration file of Cargo",
            ),
            // A `--config` that names another linker is not where this one came from.
            (
                "-C linker=mold",
                &other_config,
                &[],
                Some("mold"),
                "configuration file of Cargo",
            ),
            (
                "-C linker=wild",
                &flag_config,
                &[],
                Some("wild"),
                "--config",
            ),
        ];
        for (flags, options, set, program, source) in cases {
            let linker = effective(
                named_linker(&log_with(flags)),
                options,
                host,
                None,
                &variables(set),
            );
            assert_eq!(linker.program.as_deref(), program, "{flags}");
            assert_eq!(linker.source, source, "{flags} {set:?}");
        }
        Ok(())
    }

    /// The target of the build given by `CARGO_BUILD_TARGET`, when no `--target` gives one.
    #[test]
    fn reads_the_target_of_every_build() -> crate::error::Result<()> {
        let plain = options(Measure::Cold)?;
        let linker = effective(
            named_linker(&log_with("-C linker=/opt/ld")),
            &plain,
            Some("aarch64-apple-darwin"),
            None,
            &variables(&[
                ("CARGO_BUILD_TARGET", "x86_64-unknown-linux-gnu"),
                ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", "/opt/ld"),
            ]),
        );
        assert_eq!(
            linker.source,
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER"
        );
        // A relative path in the variable, which Cargo made absolute.
        let relative = effective(
            named_linker(&log_with("-C linker=/w/tools/ld")),
            &plain,
            Some("aarch64-apple-darwin"),
            None,
            &variables(&[("CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER", "tools/ld")]),
        );
        assert_eq!(relative.source, "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER");
        Ok(())
    }

    /// A linker written in a configuration as Cargo receives it, then as the compiler does:
    /// a relative path made absolute, a backslash doubled in TOML.
    #[test]
    fn a_configuration_names_a_linker_by_the_end_of_its_path() {
        assert!(names_linker("target.x.linker=\"tools/ld\"", "/w/tools/ld"));
        assert!(names_linker("target.x.linker = 'tools/ld'", "/w/tools/ld"));
        assert!(names_linker(
            r#"target.x.linker="C:\\LLVM\\lld-link.exe""#,
            r"C:\LLVM\lld-link.exe"
        ));
        assert!(names_linker(
            "target.x.rustflags=[\"-C\", \"linker=wild\"]",
            "wild"
        ));
        // Another program, a name that only ends the same, or nothing written.
        assert!(!names_linker(
            "target.x.linker=\"tools/ld\"",
            "/w/othertools/ld"
        ));
        // Flags written in one text: the value ends at the space.
        let flags = "build.rustflags=\"-C linker=wild -C opt-level=3\"";
        assert!(names_linker(flags, "wild"));
        assert!(!names_linker(flags, "wild -C opt-level=3"));
        assert!(!names_linker("target.x.linker=\"ld\"", "/w/gold"));
        assert!(!names_linker("target.x.linker=\"\"", "/w/ld"));
        assert!(!names_linker("target.x.runner=\"tools/ld\"", "/w/tools/ld"));
    }

    /// A command as Cargo writes it on Windows: arguments in double quotes, backslashes kept.
    #[test]
    fn splits_a_command_of_windows() {
        // The home of a user on Windows, put together at run time: no file of the repository
        // writes a local path (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, §15.7).
        let rustc = format!(r"C:\{}\a\.rustup\rustc.exe", "Users");
        let line = format!(
            r#"{rustc} --crate-name leaf -C "linker=C:\Program Files\LLVM\bin\lld-link.exe" --cfg "feature=\"std\"" -C linker=C:\x\ "a\\\\" """#
        );
        let words = windows_words(&line);
        assert_eq!(
            words,
            [
                rustc.as_str(),
                "--crate-name",
                "leaf",
                "-C",
                r"linker=C:\Program Files\LLVM\bin\lld-link.exe",
                "--cfg",
                "feature=\"std\"",
                "-C",
                r"linker=C:\x\",
                r"a\\",
                "",
            ]
        );
        assert_eq!(
            linker_in(&words[..9]).as_deref(),
            Some(r"C:\x\"),
            "{words:?}"
        );
        assert_eq!(
            linker_in(&words[..6]).as_deref(),
            Some(r"C:\Program Files\LLVM\bin\lld-link.exe")
        );
    }

    #[test]
    fn takes_the_last_linker_the_compiler_receives() {
        // Quoted as Cargo quotes on the system of the test.
        let quoted = if cfg!(windows) {
            r#""-C" "linker=/a b/second""#
        } else {
            "'-C' 'linker=/a b/second'"
        };
        let log = format!("{}{}", log_with("-C linker=first"), log_with(quoted));
        assert_eq!(named_linker(&log).as_deref(), Some("/a b/second"));
        assert_eq!(named_linker("no command\n"), None);
    }

    #[test]
    fn asks_a_linker_for_its_version() {
        assert!(version_of("cargo").is_some_and(|line| line.starts_with("cargo ")));
        assert_eq!(version_of("xtask-test-no-such-linker"), None);
    }
}
