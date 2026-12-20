//! What the configuration of Cargo makes of a measured build, wherever it is written
//! (`--config`, the variables, the files): the measure refuses what undoes what it fixes, and
//! what makes its figure another than the one it names.

use std::path::Path;

use super::linker::{CONFIG_OPTION, configurations};
use super::{Measure, Options, Seed};
use crate::cargo_configuration::CargoConfiguration;
use crate::error::{Error, Result};

/// The key of the directory of intermediate files, which the measure sets.
pub(super) const BUILD_DIRECTORY_KEY: &[&str] = &["build", "build-dir"];

/// The key that silences Cargo, whose words the measure reads.
const QUIET_KEY: &[&str] = &["term", "quiet"];

/// The value of a key that is on.
const ON: &str = "true";

/// The wrappers of the compiler: the variable of each, and its key.
const WRAPPERS: &[(&str, &[&str])] = &[
    ("RUSTC_WRAPPER", &["build", "rustc-wrapper"]),
    (
        "RUSTC_WORKSPACE_WRAPPER",
        &["build", "rustc-workspace-wrapper"],
    ),
];

/// Where a wrapper of the compiler is given to Cargo, for the messages.
pub(super) const WRAPPER_PLACES: &str = "`RUSTC_WRAPPER`, `CARGO_BUILD_RUSTC_WRAPPER`, or \
                                         `build.rustc-wrapper` of its configuration, as in \
                                         `--config 'build.rustc-wrapper=\"sccache\"'`";

/// The conditions the configuration of Cargo makes to a measured build.
#[derive(Debug)]
pub(super) struct Conditions {
    /// The program through which Cargo runs the compiler, if any.
    wrapper: Option<String>,
}

impl Conditions {
    /// Those of a build started at `root`, the home of Cargo being `cargo_home`, given the
    /// arguments `arguments`, `variable` giving the variables of the environment. Refuses a
    /// `--config` that undoes what the measure sets.
    pub(super) fn read(
        root: &Path,
        cargo_home: Option<&Path>,
        arguments: &[String],
        variable: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self> {
        let given: Vec<&str> = configurations(arguments).collect();
        let configuration = CargoConfiguration::read(root, cargo_home, &given)?;
        let set = |key: &[&str]| configuration.given(key).map(|value| value.text);
        let undone = if set(BUILD_DIRECTORY_KEY).is_some() {
            Some((
                BUILD_DIRECTORY_KEY,
                "is set by the measure, which empties the directory it builds in",
            ))
        } else if set(QUIET_KEY).as_deref() == Some(ON) {
            Some((QUIET_KEY, "would silence the log the measure reads"))
        } else {
            None
        };
        if let Some((key, why)) = undone {
            return Err(Error::Usage(format!(
                "`{}`, given by a `{CONFIG_OPTION}` of the measured build, {why}: leave it out",
                key.join(".")
            )));
        }
        // An empty name is no wrapper: how one is taken away.
        let wrapper = WRAPPERS
            .iter()
            .filter_map(|(name, key)| configuration.program(name, key, variable))
            .find(|program| !program.is_empty())
            .map(|program| program.to_string_lossy().into_owned());
        Ok(Self { wrapper })
    }

    /// Whether Cargo runs the compiler through a wrapper.
    pub(super) fn is_wrapped(&self) -> bool {
        self.wrapper.is_some()
    }

    /// Refuses a measure these conditions make false: a build from nothing (`cold`, or
    /// `fresh_tree` but with the seed `wrapper`) behind a wrapper of the compiler, whose cache
    /// may serve what the build is said to compile. Gives what to say of the other measures.
    pub(super) fn check(&self, options: &Options) -> Result<Vec<String>> {
        let Some(wrapper) = &self.wrapper else {
            return Ok(Vec::new());
        };
        let from_nothing = match options.measure {
            Measure::Cold => true,
            Measure::FreshTree => options.seed != Seed::Wrapper,
            Measure::Incremental | Measure::NoChange => false,
        };
        let said = format!("Cargo runs the compiler through `{wrapper}`, whose cache may serve");
        if from_nothing {
            return Err(Error::Usage(format!(
                "{said} what this measure times: take the wrapper away ({WRAPPER_PLACES}; an \
                 empty `RUSTC_WRAPPER` takes it away), or measure it with the seed `wrapper` of \
                 fresh_tree"
            )));
        }
        // The seed of a wrapper asks for it.
        Ok(match options.measure {
            Measure::FreshTree => Vec::new(),
            _ => vec![format!("{said} a build")],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_time::fixture::options;
    use crate::test_support::TemporaryDirectory;

    fn arguments(values: &[&str]) -> Vec<String> {
        values
            .iter()
            .flat_map(|value| [CONFIG_OPTION.to_owned(), (*value).to_owned()])
            .collect()
    }

    /// What a `--config` undoes of the measure is refused, written in the argument or in the
    /// file it names.
    #[test]
    fn refuses_a_configuration_that_undoes_the_measure() -> Result<()> {
        let directory = TemporaryDirectory::create("conditions-undone");
        directory.write("c.toml", "[build]\nbuild-dir = \"elsewhere\"\n");
        directory.write("plain.toml", "[build]\njobs = 2\n");
        let read = |values: &[&str]| {
            Conditions::read(directory.path(), None, &arguments(values), &|_| None)
        };
        for undoing in [
            "build.build-dir='elsewhere'",
            "build.build-dir = \"elsewhere\"",
            "build={ build-dir = 'elsewhere' }",
            "c.toml",
            "term.quiet=true",
        ] {
            assert!(
                matches!(read(&[undoing]), Err(Error::Usage(_))),
                "{undoing}"
            );
        }
        assert!(read(&["term.quiet=false", "plain.toml", "build.jobs=1"]).is_ok());
        Ok(())
    }

    /// A wrapper of the compiler, wherever it is given, refuses the measures of a build from
    /// nothing, and is said for the others.
    #[test]
    fn a_wrapper_of_the_compiler_is_refused_or_said() -> Result<()> {
        let directory = TemporaryDirectory::create("conditions-wrapper");
        let read = |values: &[&str], set: &[(&str, &str)]| {
            Conditions::read(directory.path(), None, &arguments(values), &|name| {
                set.iter()
                    .find(|(variable, _)| *variable == name)
                    .map(|(_, value)| (*value).to_owned())
            })
        };
        assert!(!read(&[], &[])?.is_wrapped());
        assert!(!read(&[], &[("RUSTC_WRAPPER", "")])?.is_wrapped());
        let argument = read(&["build.rustc-wrapper=\"sccache\""], &[])?;
        assert!(argument.is_wrapped());
        assert!(read(&[], &[("RUSTC_WRAPPER", "sccache")])?.is_wrapped());
        assert!(read(&[], &[("CARGO_BUILD_RUSTC_WRAPPER", "sccache")])?.is_wrapped());
        assert!(read(&[], &[("RUSTC_WORKSPACE_WRAPPER", "sccache")])?.is_wrapped());
        directory.write(".cargo/config.toml", "build.rustc-wrapper = \"sccache\"\n");
        let file = read(&[], &[])?;
        assert!(file.is_wrapped());
        assert!(!read(&[], &[("RUSTC_WRAPPER", "")])?.is_wrapped());

        assert!(matches!(
            file.check(&options(Measure::Cold)?),
            Err(Error::Usage(message)) if message.contains("sccache")
        ));
        let mut fresh = options(Measure::FreshTree)?;
        assert!(file.check(&fresh).is_err());
        fresh.seed = Seed::Wrapper;
        assert!(file.check(&fresh)?.is_empty());
        assert_eq!(file.check(&options(Measure::NoChange)?)?.len(), 1);
        assert_eq!(file.check(&options(Measure::Incremental)?)?.len(), 1);
        Ok(())
    }
}
