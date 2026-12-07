//! The cache line of the machine, read by a bench itself on macOS, and how it was read: written
//! once for every bench that writes the traits of its machine (DEC-148: read, never assumed).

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
    line_from_sysctl(text("sysctl", &["-n", "hw.cachelinesize"]))
}

/// The cache line from the text of `sysctl -n hw.cachelinesize`, or why none: a reading that
/// failed, a text that is no whole number, or zero.
pub fn line_from_sysctl(text: Result<String, String>) -> Result<u64, String> {
    let text = text.map_err(|e| format!("sysctl hw.cachelinesize: {e}"))?;
    match text.trim().parse::<u64>() {
        Ok(line) if line > 0 => Ok(line),
        _ => Err(format!(
            "sysctl hw.cachelinesize gave '{text}', not a line in bytes"
        )),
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
}
