//! The cache line of the machine, read by a bench itself on macOS, the page of its memory, and
//! how each was read: written once for every bench that writes the traits of its machine
//! (DEC-148: read, never assumed).

use crate::text;

/// How the cache line is read on macOS: by the bench itself, `gdt-cpus` writing 64 for every
/// cache when that reading fails (`platform/macos/cpu.rs`, `unwrap_or(64)`), a guess a bench
/// does not take.
pub const CACHE_LINE_ON_MACOS: &str = "sysctl -n hw.cachelinesize, read by the bench (gdt-cpus \
     writes 64 when that reading fails: not taken)";

/// How the cache line is read elsewhere: by `gdt-cpus`, the widest line of its caches. On Linux,
/// `coherency_line_size` of each cache in sysfs, 0 when it cannot be read, taken as no line
/// read; on Windows, the `LineSize` the system gives for each cache.
pub const CACHE_LINE_ELSEWHERE: &str = "gdt-cpus: the widest line of its caches (Linux: \
     coherency_line_size in sysfs, 0 when unreadable, taken as unread; Windows: LineSize of the \
     system)";

/// The cache line read by `sysctl -n hw.cachelinesize`, or why none.
pub fn cache_line_by_sysctl() -> Result<u64, String> {
    line_from_sysctl(text("sysctl", &["-n", crate::CACHE_LINE_KEY]))
}

/// The cache line from the text of `sysctl -n hw.cachelinesize`, or why none.
fn line_from_sysctl(text: Result<String, String>) -> Result<u64, String> {
    bytes_from(text, "sysctl hw.cachelinesize", "a line")
}

/// How the page of the memory is read, on every system the benches run on.
pub const PAGE_READ_WITH: &str = "getconf PAGESIZE";

/// The page of the memory, read by [`PAGE_READ_WITH`], or why none.
pub fn page_by_getconf() -> Result<u64, String> {
    bytes_from(text("getconf", &["PAGESIZE"]), PAGE_READ_WITH, "a page")
}

/// A size in bytes from the text of the reading `how`, or why none: a reading that failed, a text
/// that is no whole number, or zero; `what` names the size in the refusal.
pub fn bytes_from(text: Result<String, String>, how: &str, what: &str) -> Result<u64, String> {
    let text = text.map_err(|e| format!("{how}: {e}"))?;
    match text.trim().parse::<u64>() {
        Ok(bytes) if bytes > 0 => Ok(bytes),
        _ => Err(format!("{how} gave '{text}', not {what} in bytes")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_a_whole_number_of_bytes_above_zero() {
        assert_eq!(line_from_sysctl(Ok("128\n".to_owned())), Ok(128));
        assert!(line_from_sysctl(Ok("0".to_owned())).is_err());
        assert!(line_from_sysctl(Ok("lines".to_owned())).is_err());
        assert!(
            line_from_sysctl(Err("no such control".to_owned()))
                .err()
                .is_some_and(|why| why.contains("no such control"))
        );
    }

    #[test]
    fn a_size_is_a_whole_number_of_bytes_above_zero() {
        assert_eq!(
            bytes_from(Ok("34359738368\n".into()), "x", "a size"),
            Ok(34_359_738_368)
        );
        assert!(bytes_from(Ok("".into()), "x", "a page").is_err());
        assert!(bytes_from(Ok("0".into()), "x", "a size").is_err());
        assert!(bytes_from(Err("none".into()), "x", "a size").is_err());
    }
}
