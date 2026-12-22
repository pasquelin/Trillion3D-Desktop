//! The aids of the tests behind the barrier of the debug assertions: everything [`super`] gives
//! but the bound of a wait, which it holds itself (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 7).

use core::fmt::Debug;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::path::{Path, PathBuf};

use crate::mix::xorshift;

/// The outcome of a test, or of a step of one that gives a value: a failure says what went
/// wrong. Generic for that value alone, `()` by default: an alias makes no code (no
/// monomorphisation), so it costs nothing to the crates that name it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// The key `text`; a failure of the test when it is not one. The one writing of a key of the
/// tests of every crate (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub fn name_key(text: &str) -> crate::NameKey {
    match crate::NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("{text} is a key: {error:?}"),
    }
}

/// Numbers the folders of the tests of a process apart, mixed into the name of each.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// Fixed (structure): the names a new folder of a test tries before the test fails: each meets a
/// folder already there only when another process, or another test of this one, drew the same
/// name, or a folder was left by a process stopped short.
const NAME_TRIES: u32 = 64;

/// A folder of a test, its own, removed with what it holds when the test ends, failed or not. The
/// one writing of the folder of a test of every crate (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): what has no
/// dependency on the engine (the benches, `tools/conformity`) takes that of `bench-runner`,
/// `bench_runner::test_support::TestFolder`.
#[must_use = "the folder is removed when the value goes"]
pub struct TestFolder(PathBuf);

impl TestFolder {
    /// A new, empty folder of the temporary folder of the system, named after `label` and a token
    /// drawn from the instant, this process and a count of it, scattered, made only where
    /// nothing is: a name met already (two draws may meet), a folder of another test or one left
    /// by a process stopped short, is never taken, the next token is tried. A failure of the
    /// test, said, when it cannot be made.
    pub fn new(label: &str) -> Self {
        Self::new_in(&std::env::temp_dir(), label)
    }

    /// A new, empty folder of `base`, which exists, named as [`TestFolder::new`] names it.
    pub fn new_in(base: &Path, label: &str) -> Self {
        let instant = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos() as u64);
        let start = instant ^ (u64::from(std::process::id()) << 32);
        for _ in 0..NAME_TRIES {
            // Each name drawn from the start and the count of this try alone, the count above the
            // low bit, which `| 1` sets. Two tries may still draw one token (the token is a part
            // of the draw): the folder already there is refused by `create_dir`, and the next
            // count draws another name, at most `NAME_TRIES` times.
            let count = FOLDERS.fetch_add(1, Ordering::Relaxed);
            let token = xorshift(&mut ((start ^ (count << 1)) | 1)) as u32;
            let path = base.join(format!("{label}-{token:08x}"));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("the folder of a test {} is made: {error}", path.display()),
            }
        }
        panic!(
            "no new folder of a test in {} after {NAME_TRIES} names",
            base.display()
        )
    }

    /// The folder.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A folder that cannot be removed is left to the cleaning of the temporary folder of the
        // system: the outcome of the test does not depend on it.
        let _removed = std::fs::remove_dir_all(&self.0);
    }
}

/// Checks a list of values kept by hand next to the `match` of their texts: `all` lists every
/// variant, in order, by the chain of `next` (`lists_every_variant`), and the form named by a
/// refused text quotes each value of `all`.
#[cfg(test)]
pub(crate) fn check_keyword_list<T: Copy + PartialEq + Debug>(
    first: T,
    all: &[T],
    next: fn(T) -> Option<T>,
    text_of: fn(T) -> &'static str,
    refusal: Result<T, crate::BaseError>,
) -> Outcome {
    lists_every_variant(first, all, next);
    let expected = match refused(refusal)? {
        crate::BaseError::TextInvalid { expected } => expected,
        other => return Err(format!("refused, but not as unreadable text: {other:?}").into()),
    };
    for value in all {
        let quoted = format!("`{}`", text_of(*value));
        assert!(
            expected.contains(&quoted),
            "{quoted} missing from: {expected}"
        );
    }
    Ok(())
}

/// The error of `result`, or a failure when it was accepted.
#[cfg(test)]
pub(crate) fn refused<T: Debug, E>(result: Result<T, E>) -> Outcome<E> {
    match result {
        Ok(value) => Err(format!("accepted, should be refused: {value:?}").into()),
        Err(error) => Ok(error),
    }
}

/// A generator of numbers for the tests, the same on every machine ([`xorshift`]): the cases a
/// test draws (lengths, shapes, mutations of a text).
pub struct Draws(u64);

impl Draws {
    /// The generator seeded by `seed` (made odd: [`xorshift`] stays at 0 from 0).
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// The next number.
    pub fn number(&mut self) -> u64 {
        xorshift(&mut self.0)
    }

    /// A number below `bound` (below 1 when `bound` is 0), to index a list.
    pub fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound.max(1)).unwrap_or(u64::MAX);
        usize::try_from(self.number() % bound).unwrap_or(0)
    }

    /// A number in `low..=high` (`low` when `high` is below it).
    pub fn within(&mut self, low: u64, high: u64) -> u64 {
        match high.saturating_sub(low).checked_add(1) {
            Some(span) => low + self.number() % span,
            None => self.number(),
        }
    }
}

/// The name of the module that owns the nodes and works of a test (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub const TEST_MODULE: crate::ModuleName = crate::ModuleName("test");

/// The handle of slot `index`, of its first generation: what a test names when it needs a handle
/// and no table gave it one (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub const fn handle_at(index: u32) -> crate::RawHandle {
    handle_at_generation(index, 1)
}

/// The handle of slot `index`, of generation `generation` (1 or more; 0 is read as 1): what a test
/// names when the generation it writes and reads back must be another than the first (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub const fn handle_at_generation(index: u32, generation: u32) -> crate::RawHandle {
    crate::RawHandle::new(
        index,
        core::num::NonZeroU32::MIN.saturating_add(generation.saturating_sub(1)),
    )
}

/// The allocations `work` makes on this thread, counted by `allocation-counter`: the one measure of
/// the allocations of the tests (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). A macro, not a function: the crate of the
/// counter replaces the global allocator of every program it is linked into, so this crate never
/// names it; the expansion names it in the test that measures, whose `[dev-dependencies]` declare
/// `allocation-counter` (a program of tests that installs its own allocator never links it).
/// Named by its place, `t3dd_base::test_support::allocations_of!`.
#[doc(hidden)]
#[macro_export]
macro_rules! allocations_of {
    ($work:expr) => {
        ::allocation_counter::measure($work).count_total
    };
}
pub use crate::allocations_of;

/// The blocks a measure of the allocations saw freed, whoever allocated them: the `count_total`
/// allocations it counted, less the `count_current` it still holds (a free is an allocation less
/// in the count held). The one writing of the frees of the tests, taken by
/// [`allocations_and_frees_of!`]: a test counts its frees through that macro.
#[must_use]
pub const fn frees_counted(count_total: u64, count_current: i64) -> u64 {
    count_total.saturating_add_signed(count_current.saturating_neg())
}

/// The allocations `work` makes on this thread and the blocks it frees there, whoever allocated
/// them, by one measure of `allocation-counter`, as [`allocations_of!`] counts, the frees by
/// [`frees_counted`]. For a test that must see nothing dropped on a thread either. A macro, for
/// the reason [`allocations_of!`] is one. Named by its place,
/// `t3dd_base::test_support::allocations_and_frees_of!`.
#[doc(hidden)]
#[macro_export]
macro_rules! allocations_and_frees_of {
    ($work:expr) => {{
        let counted = ::allocation_counter::measure($work);
        (
            counted.count_total,
            $crate::test_support::frees_counted(counted.count_total, counted.count_current),
        )
    }};
}
pub use crate::allocations_and_frees_of;

/// Fixed (structure): the bound of a wait made inside one other wait bound by
/// [`super::TEST_WAIT_LIMIT`] (a task held at a gate, a meeting of two elements, a thread held
/// until a fact the outer wait looks for): half of it, so that the inner wait ends first and the
/// message read is its own. Only for that: a wait made in a whole test takes
/// [`super::TEST_WAIT_LIMIT`], a hold across several waits of a test in a row [`TEST_RUN_LIMIT`].
/// Only a hang reaches it.
pub const TEST_INNER_WAIT_LIMIT: core::time::Duration = half_below(super::TEST_WAIT_LIMIT);

/// Half of `bound`, strictly below it: the one writing of a duration of the tests derived from a
/// bound and kept under it (the bound of an inner wait, a hold that ends before the wait that
/// sees it, the threshold that tells a thing done at once from one that waited to its bound).
///
/// # Panics
///
/// When `bound` is zero, the half would not be below it: in a constant, the build fails.
#[must_use]
pub const fn half_below(bound: core::time::Duration) -> core::time::Duration {
    let half = match bound.checked_div(2) {
        Some(half) => half,
        None => core::time::Duration::ZERO,
    };
    assert!(
        half.as_nanos() < bound.as_nanos(),
        "a bound of nothing has no half below it"
    );
    half
}

/// Fixed (structure): the pause of a test between two looks at a fact that comes from another
/// thread, or between two steps it paces: long enough to leave the core to that thread, short
/// enough that the test does not wait for nothing.
pub const TEST_PAUSE: core::time::Duration = core::time::Duration::from_millis(1);

/// Waits until `done` says true, `pause` between two looks, at most `limit`: whether it came. The
/// one wait for a fact of the tests of every crate: each gives its bound, past which a fault is
/// said (never a time the test measures), and its pause. Past the bound, `done` is looked at one
/// last time before the wait gives up: a fact that came during the last pause still counts. A
/// pause of nothing yields the thread between two looks: a sleep of nothing would not on every
/// system, and the look would hold a core the thread it waits for needs.
pub fn until_within(
    limit: core::time::Duration,
    pause: core::time::Duration,
    done: &mut dyn FnMut() -> bool,
) -> bool {
    let started = std::time::Instant::now();
    while !done() {
        if started.elapsed() > limit {
            // One last look: the fact may have come between the look above and the reading of
            // the clock, after a pause the system made longer.
            return done();
        }
        if pause.is_zero() {
            std::thread::yield_now();
        } else {
            std::thread::sleep(pause);
        }
    }
    true
}

/// A flag of a test set to a value when the guard falls: a hold, a gate or a block the test
/// placed is lifted at its place in the test, or as the test unwinds after a failure, a panic or
/// a `?`, so that it never holds a thread past the test. The one writing of that guard of the
/// tests of every crate (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 2): what a hold waits for at most is
/// [`TEST_RUN_LIMIT`], a bound of last resort, the guard letting it go.
#[must_use = "the flag is set when the guard falls"]
pub struct Lift<'a> {
    flag: &'a AtomicBool,
    value: bool,
}

impl<'a> Lift<'a> {
    /// Raises the hold `flag` now, and lowers it when the guard falls.
    pub fn holding(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::SeqCst);
        Self { flag, value: false }
    }

    /// Raises the release `flag` when the guard falls: what waits for it is let go.
    pub fn releasing(flag: &'a AtomicBool) -> Self {
        Self { flag, value: true }
    }
}

impl Drop for Lift<'_> {
    fn drop(&mut self) {
        self.flag.store(self.value, Ordering::SeqCst);
    }
}

/// Holds the calling thread while the hold `flag` is raised ([`Lift::holding`]). The one wait of
/// a hold of the tests of every crate, with [`held_until`] (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 2): the
/// pause between two looks is [`TEST_PAUSE`], the bound of last resort [`TEST_RUN_LIMIT`], above
/// every wait of the test, so that a hold never lets go by itself before the test saw what it
/// must.
pub fn held_while(flag: &AtomicBool) {
    held_as(flag, false);
}

/// Holds the calling thread until the release `flag` is raised ([`Lift::releasing`]), under the
/// same pause and bound as [`held_while`].
pub fn held_until(flag: &AtomicBool) {
    held_as(flag, true);
}

/// Holds until `flag` reads `free`, at most [`TEST_RUN_LIMIT`]: past it, the test failed already
/// by its own bound, and the hold lets go so that its thread ends.
fn held_as(flag: &AtomicBool, free: bool) {
    let _let_go = until_within(TEST_RUN_LIMIT, TEST_PAUSE, &mut || {
        flag.load(Ordering::Acquire) == free
    });
}

/// Every Rust file under `folder`, sub-folders included, sorted: the source a test reads to check
/// what the compiler does not (a name refused, a type kept out of a signature).
pub fn rust_files(folder: &std::path::Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    files_ending_in(folder, "rs")
}

/// Every file under `folder` whose extension is `extension`, sub-folders included, sorted.
pub fn files_ending_in(
    folder: &std::path::Path,
    extension: &str,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ending| ending == extension) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Checks a crate's list of error codes: each is in `domain` and none is declared twice; the
/// failure names the code.
pub fn codes_are_distinct_in(codes: &[&crate::ErrorCode], domain: &str) {
    for (at, code) in codes.iter().enumerate() {
        assert_eq!(code.domain(), domain, "{code}");
        assert!(
            codes[..at].iter().all(|earlier| earlier != code),
            "{code} declared twice"
        );
    }
}

/// What `program` run with `arguments` prints, trimmed; `None` when it cannot run or fails: a
/// trait of the machine a test reads from the system to compare with its own reading.
pub fn printed(program: &str, arguments: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(arguments)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Writes `text` at `path`, its folders made; a failure of the test, said, when it cannot.
pub fn write_file(path: &std::path::Path, text: &str) {
    if let Some(folder) = path.parent()
        && let Err(error) = std::fs::create_dir_all(folder)
    {
        panic!("the folder of {} is made: {error}", path.display());
    }
    if let Err(error) = std::fs::write(path, text) {
        panic!("{} is written: {error}", path.display());
    }
}

/// Fixed (structure): the bound of a whole test, and of a wait as long as one (a lot of many
/// steps, a journal loaded hard, a program of the tests that answers, a hold across several waits
/// of the test in a row): above any inner wait ([`super::TEST_WAIT_LIMIT`]), so that the message
/// of a wait that fails is the one read. Only a hang reaches it.
pub const TEST_RUN_LIMIT: core::time::Duration = core::time::Duration::from_secs(120);

// The bound of a whole test stays above the bound of a wait inside it.
const _: () = assert!(TEST_RUN_LIMIT.as_nanos() > super::TEST_WAIT_LIMIT.as_nanos());

/// Runs `body` on a thread of its own, and fails if it does not end within [`TEST_RUN_LIMIT`];
/// failed on that thread, it fails with the same message. The bound of a whole test, past which
/// a fault is said, never a time the test measures.
///
/// The calling thread waits parked, and allocates nothing once `body` may run: a channel allocates
/// as its reader first blocks, which a loaded machine may delay into a window that `body` opened on
/// the allocations of the process.
pub fn within_limit<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    /// Says that the body ended, by its return or its panic, and wakes who waits for it.
    struct Ended {
        flag: std::sync::Arc<AtomicBool>,
        waiter: std::thread::Thread,
    }

    impl Drop for Ended {
        fn drop(&mut self) {
            self.flag.store(true, Ordering::Release);
            self.waiter.unpark();
        }
    }

    let limit = TEST_RUN_LIMIT;
    let flag = std::sync::Arc::new(AtomicBool::new(false));
    let ended = Ended {
        flag: std::sync::Arc::clone(&flag),
        waiter: std::thread::current(),
    };
    let started = std::time::Instant::now();
    let thread = std::thread::spawn(move || {
        let _ended = ended;
        body()
    });
    while !flag.load(Ordering::Acquire) {
        let Some(left) = limit.checked_sub(started.elapsed()) else {
            panic!("the test did not end within {limit:?}")
        };
        std::thread::park_timeout(left);
    }
    match thread.join() {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

/// Checks that `all`, the `ALL` of an enumeration, lists every variant once, in order: the
/// chain from `first`, the first variant the test names, through `next` gives `all` back. `next`
/// is a `match` without a wildcard, written by the test, that gives each variant the one that
/// follows it and the last `None`: a variant added stops the compilation there until it is
/// given an arm. The guard of the `ALL` of a set of members (`define_flags!`,
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 1 (b)), the one writing of that chain for every
/// enumeration that has one.
///
/// What it does not hold: a variant added whose arm says `None` while the last before it still
/// says `None` too is out of the chain, so out of `all` without a failure. Stable Rust cannot
/// list the variants of a type by itself; only a macro that declares the type and its list
/// together would tie them, at the cost of declaring each enumeration through it.
pub fn lists_every_variant<T: Copy + PartialEq + Debug>(
    first: T,
    all: &[T],
    next: fn(T) -> Option<T>,
) {
    let mut chain = Vec::with_capacity(all.len());
    let mut at = Some(first);
    while let Some(variant) = at {
        assert!(
            chain.len() < all.len(),
            "the chain runs past the {} variants of ALL: {variant:?}",
            all.len()
        );
        chain.push(variant);
        at = next(variant);
    }
    assert_eq!(chain, all, "ALL does not follow the chain of the variants");
}

/// Fixed (standard): the mark of a comment to the end of the line, in Rust.
const LINE_COMMENT: &str = "//";

/// Whether `line`, of Rust, is a comment alone: it begins with `//`, its indent
/// aside. The one filter of the tests that read a crate's source without its comments.
pub fn is_comment_line(line: &str) -> bool {
    line.trim_start().starts_with(LINE_COMMENT)
}

/// `line`, of Rust, without the comment that ends it: cut at the first `//` outside
/// a string, never at one written inside a string (`"…"`, raw `r"…"` or `r#"…"#`) or a
/// character (`'"'`). A string still open at the end of the line keeps the whole line.
pub fn without_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => match string_end(bytes, at + 1) {
                Some(end) => at = end,
                None => return line,
            },
            b'\'' => at = character_end(line, at),
            b'r' if starts_token(bytes, at) => match raw_string_end(bytes, at) {
                Some(Some(end)) => at = end,
                Some(None) => return line,
                None => at += 1,
            },
            _ if bytes[at..].starts_with(LINE_COMMENT.as_bytes()) => {
                return line.get(..at).unwrap_or(line);
            }
            _ => at += 1,
        }
    }
    line
}

/// The position after the `"` that closes the string whose text starts at `from`, an
/// escaped `\"` aside; `None` when the line ends inside it.
fn string_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

/// The position after the character literal opened by the `'` at `quote` (`'x'`,
/// `'\''`, `'\u{…}'`); just after the `'` when it opens a lifetime or a label.
fn character_end(line: &str, quote: usize) -> usize {
    let body = quote + 1;
    let rest = line.get(body..).unwrap_or_default();
    let close = if let Some(escape) = rest.strip_prefix('\\') {
        escape
            .get(1..)
            .and_then(|tail| tail.find('\''))
            .map(|offset| 2 + offset)
    } else {
        rest.chars()
            .next()
            .map(char::len_utf8)
            .filter(|&width| rest.get(width..).is_some_and(|tail| tail.starts_with('\'')))
    };
    close.map_or(body, |close| body + close + 1)
}

/// Whether the `r` at `at` begins a token: no letter, digit or `_` before it, a `b`
/// (`br"…"`) or a `c` (`cr"…"`) that begins one aside.
fn starts_token(bytes: &[u8], at: usize) -> bool {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    match at.checked_sub(1).map(|before| bytes[before]) {
        None => true,
        Some(b'b' | b'c') => at < 2 || !word(bytes[at - 2]),
        Some(before) => !word(before),
    }
}

/// The end of the raw string opened by the `r` at `at`: `None` when no raw string
/// opens there, `Some(None)` when the line ends inside it, `Some(Some(position))` after
/// its closing `"` and hashes.
fn raw_string_end(bytes: &[u8], at: usize) -> Option<Option<usize>> {
    let hashes = bytes[at + 1..].iter().take_while(|&&b| b == b'#').count();
    let open = at + 1 + hashes;
    if bytes.get(open) != Some(&b'"') {
        return None;
    }
    let mut search = open + 1;
    Some(loop {
        let Some(offset) = bytes[search..].iter().position(|&b| b == b'"') else {
            break None;
        };
        let quote = search + offset;
        let end = quote + 1 + hashes;
        if bytes
            .get(quote + 1..end)
            .is_some_and(|tail| tail.iter().all(|&b| b == b'#'))
        {
            break Some(end);
        }
        search = quote + 1;
    })
}

/// Fixed (format, the language): what opens a module of tests, as the guards that read a source
/// look for it.
const TEST_MODULE_START: &str = "#[cfg(test)]\nmod ";

/// The code of the Rust source `source` as the guards that read sources compare it: without its
/// lines of comments ([`is_comment_line`]) and its modules of tests (wherever they lie, the code
/// after them read too), without spaces, so that a call cut over several lines reads whole. The
/// one writing of that reading, for the guards of the editor and of the tooling.
pub fn bare_code(source: &str) -> String {
    let mut body = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(TEST_MODULE_START) {
        body.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[module_end(rest)..];
    }
    body.push_str(rest);
    body.lines()
        .filter(|line| !is_comment_line(line))
        .flat_map(|line| line.chars().filter(|one| !one.is_whitespace()))
        .collect()
}

/// The byte just past the module that starts `module`: past its semicolon (a module in a file of
/// its own), or past the brace that closes its first (the braces of its comments, its texts, its
/// raw texts and its characters in quotes not counted); its end when it is never closed. What
/// [`bare_code`] passes over, and the guards that leave the modules of tests out of a source.
pub fn module_end(module: &str) -> usize {
    // Every sign looked for is ASCII, which no byte of another character is: read by bytes.
    let bytes = module.as_bytes();
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(&one) = bytes.get(at) {
        at += 1;
        match one {
            // A comment is not code: passed to the end of its line.
            b'/' if bytes.get(at) == Some(&b'/') => {
                at = bytes[at..]
                    .iter()
                    .position(|sign| *sign == b'\n')
                    .map_or(bytes.len(), |end| at + end);
            }
            // A raw text (`r"…"`, `r#"…"#`) is not code: passed to its quote and as many `#`;
            // nothing passed when none opens there or it is never closed.
            b'r' => {
                if let Some(Some(end)) = raw_string_end(bytes, at - 1) {
                    at = end;
                }
            }
            // A text is not code: passed to its closing quote, each sign escaped passed over.
            b'"' => {
                while let Some(&inner) = bytes.get(at) {
                    at += if inner == b'\\' { 2 } else { 1 };
                    if inner == b'"' {
                        break;
                    }
                }
            }
            // A character in quotes (`'{'`, `'"'`, `'\''`) is not code: passed whole. A quote
            // that opens none (a lifetime) is passed alone.
            b'\'' => {
                let after = &module[at..];
                at += match after.as_bytes() {
                    // Past the sign escaped, to the quote that closes it.
                    [b'\\', _, rest @ ..] => rest
                        .iter()
                        .position(|sign| *sign == b'\'')
                        .map_or(0, |end| end + 3),
                    _ => after
                        .chars()
                        .next()
                        .filter(|first| after[first.len_utf8()..].starts_with('\''))
                        .map_or(0, |first| first.len_utf8() + 1),
                };
            }
            b';' if depth == 0 => return at,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
    }
    module.len()
}

#[cfg(test)]
mod tests {
    use super::{bare_code, is_comment_line, without_line_comment};

    /// The code after a module of tests in the middle of a file is read; the module, its
    /// braces and quotes passed over, is not; nor is a comment; the spaces go.
    #[test]
    fn the_bare_code_leaves_out_the_comments_and_the_modules_of_tests() {
        let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    let open = '{';\n    \
                      let words = \"}}\";\n    let quote = '\\'';\n    // a brace } and a quote \"\n    \
                      let raw = r#\"}\" } \"#;\n    fn b() { hidden(); }\n}\n\
                      fn c() {\n    // a comment\n    seen(1, 2);\n}\n\
                      #[cfg(test)]\nmod more;\nfn d() { also(); }";
        assert_eq!(bare_code(source), "fna(){}fnc(){seen(1,2);}fnd(){also();}");
    }

    /// The counter sees an allocation: a count of zero in a test of allocations means something.
    #[test]
    fn the_counter_sees_an_allocation() {
        assert_eq!(
            allocations_of!(|| drop(std::hint::black_box(Box::new(1_u64)))),
            1
        );
    }

    /// The counter sees a block freed on the thread, allocated before the count: a count of no
    /// free means something.
    #[test]
    fn the_counter_sees_a_free() {
        let held = std::hint::black_box(Box::new(1_u64));
        assert_eq!(allocations_and_frees_of!(|| drop(held)), (0, 1));
    }

    #[test]
    fn a_comment_is_left_out_never_one_inside_a_string() {
        assert!(is_comment_line("    // a comment"));
        assert!(!is_comment_line("let a = 1; // a comment"));
        assert_eq!(
            without_line_comment("let a = 1; // a comment"),
            "let a = 1; "
        );
        assert_eq!(
            without_line_comment(r#"let url = "a//b"; // the link"#),
            r#"let url = "a//b"; "#
        );
        assert_eq!(
            without_line_comment(r#"let quote = "\"//"; x"#),
            r#"let quote = "\"//"; x"#
        );
        assert_eq!(without_line_comment("no comment"), "no comment");
    }

    #[test]
    fn a_quote_between_apostrophes_opens_no_string() {
        assert_eq!(
            without_line_comment(r#"if c == '"' { x } // a quote"#),
            r#"if c == '"' { x } "#
        );
        assert_eq!(
            without_line_comment(r"let q = '''; // an apostrophe"),
            r"let q = '''; "
        );
        assert_eq!(
            without_line_comment(r#"fn f<'a>(s: &'a str) -> &'a str { "x" } // a lifetime"#),
            r#"fn f<'a>(s: &'a str) -> &'a str { "x" } "#
        );
    }

    #[test]
    fn a_comment_inside_a_raw_string_is_kept() {
        assert_eq!(
            without_line_comment(r##"let a = r"C:\path//" ; // the path"##),
            r##"let a = r"C:\path//" ; "##
        );
        assert_eq!(
            without_line_comment(r###"let b = r#"say "a//b""#; // quoted"###),
            r###"let b = r#"say "a//b""#; "###
        );
        assert_eq!(
            without_line_comment(r###"let c = br#"a//b"#; // bytes"###),
            r###"let c = br#"a//b"#; "###
        );
        assert_eq!(
            without_line_comment(r###"let d = r#"still open // here"###),
            r###"let d = r#"still open // here"###
        );
        assert_eq!(
            without_line_comment("let rr = 1; // number"),
            "let rr = 1; "
        );
    }
}
