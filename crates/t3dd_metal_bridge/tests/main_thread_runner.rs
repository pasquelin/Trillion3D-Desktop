//! The runner the test binaries without the harness share, in one source (`docs/design/gpu.md` §12
//! and amendment 14, line 13): included as a module by the test binary of the surface and by the
//! one of the buttons of a window (`autotests = false` keeps it from being a binary of its own).
//!
//! The calls these binaries test need the main thread, and the standard harness runs each test on a
//! thread of its own: their `main` runs on the main thread of the process and hands it here. The
//! runner says the name and the result of each test, then the counts passed and skipped; it ends
//! in failure at the first failure, a panic included. It takes the arguments the steps of
//! `tools/check.sh` give (`--ignored`: the tests of allocation only, else only the others;
//! `--skip`, a filter of the names left out, given once or more, `--skip <filter>` or
//! `--skip=<filter>`) and those of a run by hand (a filter of names, `--exact`,
//! `--include-ignored`, `--list`; `--nocapture`, `--test-threads` and `--quiet` taken without
//! effect), and the flags a binary
//! declares of its own; any other argument is refused by its name. An own flag written with one
//! dash is a default of the system and its value (`-name value`), which the system reads itself
//! from the arguments of the process: the runner steps over its value.
//!
//! Each binary keeps what is its own: its list of tests, its context (what each test receives) and
//! its helpers.

use std::panic::AssertUnwindSafe;

use objc2::MainThreadMarker;

/// What a test gives: passed, or skipped with its reason.
pub(crate) enum Outcome {
    Passed,
    Skipped(&'static str),
}

/// The result of a test: its outcome, or the message of its failure.
pub(crate) type Ran = Result<Outcome, String>;

/// A test: its name, whether it is a test of allocation (run under `--ignored`), its body, which
/// the binary calls with its context.
pub(crate) struct Test<B> {
    pub(crate) name: &'static str,
    pub(crate) allocation: bool,
    pub(crate) body: B,
}

/// Which tests a run takes, and which of the binary's own flags were given.
pub(crate) struct Choice<const N: usize> {
    ignored: bool,
    include_ignored: bool,
    exact: bool,
    list: bool,
    pub(crate) filter: Option<String>,
    skips: Vec<String>,
    pub(crate) own: [bool; N],
}

impl<const N: usize> Choice<N> {
    /// Whether the run takes `test`: of the kind chosen, named by the filter, left out by no
    /// `--skip`.
    pub(crate) fn takes<B>(&self, test: &Test<B>) -> bool {
        let kind = self.include_ignored || test.allocation == self.ignored;
        let matches = |filter: &str| {
            if self.exact {
                test.name == filter
            } else {
                test.name.contains(filter)
            }
        };
        let named = self.filter.as_deref().is_none_or(matches);
        let skipped = self.skips.iter().any(|skip| matches(skip));
        kind && named && !skipped
    }
}

/// The arguments, `own_flags` being the binary's; or the one refused.
pub(crate) fn choice<const N: usize>(
    mut arguments: impl Iterator<Item = String>,
    own_flags: [&str; N],
) -> Result<Choice<N>, String> {
    let mut choice = Choice {
        ignored: false,
        include_ignored: false,
        exact: false,
        list: false,
        filter: None,
        skips: Vec::new(),
        own: [false; N],
    };
    while let Some(argument) = arguments.next() {
        if let Some(skipped) = argument.strip_prefix("--skip=") {
            choice.skips.push(skipped.to_owned());
            continue;
        }
        match argument.as_str() {
            "--ignored" => choice.ignored = true,
            "--include-ignored" => choice.include_ignored = true,
            "--exact" => choice.exact = true,
            "--list" => choice.list = true,
            "--skip" => match arguments.next() {
                Some(skipped) => choice.skips.push(skipped),
                None => return Err(argument),
            },
            "--nocapture" | "--quiet" | "-q" => {}
            "--test-threads" => {
                arguments.next();
            }
            other if other.starts_with("--test-threads=") => {}
            other if own_flags.contains(&other) => {
                for (given, flag) in choice.own.iter_mut().zip(own_flags) {
                    *given |= flag == other;
                }
                if !other.starts_with("--") {
                    arguments.next();
                }
            }
            other if other.starts_with('-') => return Err(other.to_owned()),
            other if choice.filter.is_none() => choice.filter = Some(other.to_owned()),
            other => return Err(other.to_owned()),
        }
    }
    Ok(choice)
}

/// Runs the tests of `tests` the arguments choose; the code of the process. `binary` names the
/// tests in the error of a call off the main thread; `own_flags` are the binary's own flags. The
/// context is made once, only if a test is to run, from the main thread and the own flags given
/// (an error ends the run in failure); `call` runs one body with it.
pub(crate) fn run<B, C, const N: usize>(
    binary: &str,
    tests: &[Test<B>],
    own_flags: [&str; N],
    context: impl FnOnce(MainThreadMarker, [bool; N]) -> Result<C, String>,
    mut call: impl FnMut(&mut C, &B) -> Ran,
) -> i32 {
    let Some(main) = MainThreadMarker::new() else {
        eprintln!("error: {binary} run on the main thread");
        return 1;
    };
    let choice = match choice(std::env::args().skip(1), own_flags) {
        Ok(choice) => choice,
        Err(refused) => {
            eprintln!("error: unknown argument `{refused}`");
            return 1;
        }
    };
    let chosen: Vec<&Test<B>> = tests.iter().filter(|test| choice.takes(test)).collect();
    if choice.list {
        for test in &chosen {
            println!("{}: test", test.name);
        }
        return 0;
    }
    if chosen.is_empty() {
        println!("test result: ok. 0 passed; 0 skipped");
        return 0;
    }
    let mut context = match context(main, choice.own) {
        Ok(context) => context,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let (mut passed, mut skipped) = (0, 0);
    for test in chosen {
        let ran = std::panic::catch_unwind(AssertUnwindSafe(|| call(&mut context, &test.body)));
        match ran {
            Ok(Ok(Outcome::Passed)) => {
                passed += 1;
                println!("test {} ... ok", test.name);
            }
            Ok(Ok(Outcome::Skipped(reason))) => {
                skipped += 1;
                println!("test {} ... skipped: {reason}", test.name);
            }
            Ok(Err(message)) => {
                println!("test {} ... FAILED: {message}", test.name);
                return 1;
            }
            Err(_) => {
                println!("test {} ... FAILED (panicked)", test.name);
                return 1;
            }
        }
    }
    println!("test result: ok. {passed} passed; {skipped} skipped");
    0
}

/// A failure of a test, with what came instead, unless `holds`.
pub(crate) fn check(holds: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(what()) }
}
