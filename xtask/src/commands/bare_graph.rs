//! `dev.bare_graph.check`: the graph of the normal dependencies of a package built without its
//! default features holds none of the packages refused
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md
//! point 25: a shipped game does not link `toml_edit`, and the step `settings-no-default` would
//! still pass if it stopped being optional). The step names the package and the packages refused:
//! they are the rule of that step, never values written here.

use std::collections::HashSet;
use std::path::Path;

use t3dd_command::{command_args, command_result, command_set};

use crate::error::{Error, Result};
use crate::process;

/// The arguments of `dev.bare_graph.check`.
#[command_args]
#[reflect(name = "dev.bare_graph_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BareGraphArgs {
    /// The package whose graph is read, without its default features; required.
    pub package: String,
    /// The packages the graph may not hold, by name; one at least.
    pub refused: Vec<String>,
}

/// What `dev.bare_graph.check` found.
#[command_result]
#[reflect(name = "dev.bare_graph_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BareGraphReport {
    /// Whether the graph holds none of the packages refused.
    pub passed: bool,
    /// The packages of the graph, each once.
    pub packages: u32,
    /// The packages refused that the graph holds.
    #[reflect(untrusted)]
    pub found: Vec<String>,
}

/// Refuses arguments that name no package, or no package to refuse.
fn refuse_unnamed(args: &BareGraphArgs) -> Result<()> {
    if args.package.is_empty()
        || args.refused.is_empty()
        || args.refused.iter().any(String::is_empty)
    {
        return Err(Error::Usage(
            "`package` and `refused` (one name at least, none empty) must be given".to_owned(),
        ));
    }
    Ok(())
}

/// The names of the packages of the lines `cargo tree --prefix none --format {p}` wrote, each
/// once, in their order.
pub fn package_names(tree: &str) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    tree.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| seen.insert(name))
        .map(str::to_owned)
        .collect()
}

/// The report of the graph `names` against the packages `refused`.
pub fn report_of(names: &[String], refused: &[String]) -> BareGraphReport {
    let found: Vec<String> = refused
        .iter()
        .filter(|name| names.contains(name))
        .cloned()
        .collect();
    BareGraphReport {
        passed: found.is_empty(),
        packages: t3dd_base::saturated_u32(names.len()),
        found,
    }
}

/// The names of the packages of the graph of the normal dependencies of `package`, without its
/// default features, in the workspace at `root`, for every target: a dependency of one platform
/// only (Android, iOS, the web) is read as the others are, whatever the machine.
fn bare_graph(root: &Path, package: &str) -> Result<Vec<String>> {
    let mut command = process::cargo();
    command.current_dir(root).args([
        "tree",
        "--locked",
        "--no-default-features",
        "--target",
        "all",
        "--edges",
        "normal",
        "--prefix",
        "none",
        "--format",
        "{p}",
        "--package",
        package,
    ]);
    process::capture(&mut command).map(|tree| package_names(&tree))
}

/// The command of the graph without options.
#[command_set]
pub mod commands {
    use t3dd_command::{Applied, CommandError, ControlCtx, HandlerResult, ObserveCtx, Plan};

    use super::{BareGraphArgs, BareGraphReport, bare_graph, refuse_unnamed, report_of};
    use crate::commands::{command_error, start_root};

    t3dd_base::error_code!(
        /// The graph holds a package refused: the result names each.
        pub REFUSED_FOUND = "dev.bare_graph.refused_found"
    );
    t3dd_base::error_code!(
        /// The graph could not be read (`cargo tree` failed).
        pub READ_FAILED = "dev.bare_graph.read_failed"
    );

    /// Check that a package built without its default features links none of the packages
    /// refused.
    ///
    /// Reads `cargo tree --locked --no-default-features --target all --edges normal --package
    /// <package>`, every target read whatever the machine, and
    /// fails with `dev.bare_graph.refused_found` when the graph holds one of `refused`; with
    /// `dev.bare_graph.read_failed` when Cargo cannot read it.
    #[command(name = "dev.bare_graph.check", effect = control, phase = immediate,
              scope = global, idempotent, errors(REFUSED_FOUND, READ_FAILED),
              example(args = r#"{"package": "t3dd_settings", "refused": ["toml_edit", "toml_parser"]}"#))]
    pub fn check(
        args: &BareGraphArgs,
        result: &mut BareGraphReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        refuse_unnamed(args).map_err(|error| command_error(&error, READ_FAILED))?;
        let root = start_root()?;
        let names =
            bare_graph(&root, &args.package).map_err(|error| command_error(&error, READ_FAILED))?;
        *result = report_of(&names, &args.refused);
        if result.passed {
            Ok(Applied::Done)
        } else {
            Err(CommandError::new(
                REFUSED_FOUND,
                t3dd_base::message!("the graph without default features holds a package refused"; hint = "the result names each; a dependency that should be optional is not"),
            ))
        }
    }

    /// What `dev.bare_graph.check` would do.
    #[plan]
    pub fn check_plan(args: &BareGraphArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        refuse_unnamed(args).map_err(|error| command_error(&error, READ_FAILED))?;
        Ok(Plan {
            summary: format!(
                "reads the graph of {} without its default features and refuses {}; changes \
                 nothing",
                args.package,
                args.refused.join(", ")
            ),
            ..Plan::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{package_names, report_of};

    #[test]
    fn a_package_refused_in_the_graph_is_found() {
        let tree =
            "t3dd_settings v0.0.0 (/r)\nserde v1.0.229\nserde v1.0.229 (*)\ntoml_edit v0.25.19\n";
        let names = package_names(tree);
        assert_eq!(names, ["t3dd_settings", "serde", "toml_edit"]);
        let refused = ["toml_edit".to_owned(), "toml_parser".to_owned()];
        let report = report_of(&names, &refused);
        assert!(!report.passed);
        assert_eq!(report.found, ["toml_edit"]);
        assert_eq!(report.packages, 3);
        let clean = report_of(&names[..2], &refused);
        assert!(clean.passed && clean.found.is_empty());
    }
}
