//! The `main` of a program of tests of a window, without the harness, where its test cannot run
//! (off the systems of Apple, or without the debug assertions, the barrier of the aids it runs
//! on): it says the test skipped, as the standard harness would say it, when the arguments choose
//! it. Included by `#[path]` by each such program of the crate. The same file is written in
//! `t3dd_gpu_metal/tests/common/` and `t3dd_present/tests/common/`: without the debug assertions
//! no aid of the tests of another crate exists, so neither can reach a single copy
//! (`docs/design/gpu.md` amendment 54).

/// The options of the standard harness whose value is the next argument: that value is passed
/// over. Any other option, and any `option=value`, is let be.
const WITH_A_VALUE: [&str; 6] = [
    "--test-threads",
    "--color",
    "--format",
    "--logfile",
    "--shuffle-seed",
    "-Z",
];

/// Says the test `name` skipped for `reason` when the arguments of the process choose it as the
/// standard harness reads them (filters, `--skip`, `--exact`, `--ignored` without
/// `--include-ignored`); nothing under `--list`, where the test does not exist.
pub fn say_skipped(name: &str, reason: &str) {
    let (mut ignored, mut include, mut exact, mut list) = (false, false, false, false);
    let mut filters = Vec::new();
    let mut skips = Vec::new();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if let Some(skipped) = argument.strip_prefix("--skip=") {
            skips.push(skipped.to_owned());
            continue;
        }
        match argument.as_str() {
            "--ignored" => ignored = true,
            "--include-ignored" => include = true,
            "--exact" => exact = true,
            "--list" => list = true,
            "--skip" => skips.extend(arguments.next()),
            other if WITH_A_VALUE.contains(&other) => {
                arguments.next();
            }
            other if other.starts_with('-') => {}
            _ => filters.push(argument),
        }
    }
    let matches = |filter: &str| {
        if exact {
            name == filter
        } else {
            name.contains(filter)
        }
    };
    let named = (filters.is_empty() || filters.iter().map(String::as_str).any(matches))
        && !skips.iter().map(String::as_str).any(matches);
    if !list && named && (include || !ignored) {
        println!("test {name} ... skipped: {reason}");
        println!("test result: ok. 0 passed; 1 skipped");
    }
}
