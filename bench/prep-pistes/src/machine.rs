//! The traits of the machine, read at the start and written in the result, never assumed
//! (DEC-148; `docs/plan/P1-bancs-preparatoires/core.md`, « Contraintes communes de la seconde
//! passe »): the logical processors and the levels of the cores, the caches of each kind of core,
//! the cache line, the page and the physical memory. They serve to read the figures; nothing here
//! refuses a run. A trait not read is written as not read, with why. The same reading as
//! `prep-reglages-lecture` (`gdt-cpus`, the library `ordonnanceur.md` retains; the cache line on
//! macOS by `sysctl`, the page by `getconf`), and the memory by `sysctl hw.memsize` on macOS.

use serde_json::{Value, json};

/// How the cache line is read on macOS: by the bench itself, `gdt-cpus` writing 64 for every
/// cache when that reading fails (`platform/macos/cpu.rs`, `unwrap_or(64)`), a guess this bench
/// does not take.
const CACHE_LINE_ON_MACOS: &str = "sysctl -n hw.cachelinesize, read by the bench (gdt-cpus \
     writes 64 when that reading fails: not taken)";
/// How the cache line is read elsewhere: by `gdt-cpus`, the widest line of its caches. On Linux,
/// `coherency_line_size` of each cache in sysfs, 0 when it cannot be read, taken here as no line
/// read; on Windows, the `LineSize` the system gives for each cache.
const CACHE_LINE_ELSEWHERE: &str = "gdt-cpus: the widest line of its caches (Linux: \
     coherency_line_size in sysfs, 0 when unreadable, taken as unread; Windows: LineSize of the \
     system)";

/// A trait as the result writes it: its value, or why it was not read.
fn written(read: Result<Value, String>) -> Value {
    match read {
        Ok(value) => json!({ "read": true, "value": value }),
        Err(why) => json!({ "read": false, "why": why }),
    }
}

/// The cache line from the text of `sysctl -n hw.cachelinesize`, or why none: a reading that
/// failed, a text that is no whole number, or zero.
fn line_from_sysctl(text: Result<String, String>) -> Result<u64, String> {
    let text = text.map_err(|e| format!("sysctl hw.cachelinesize: {e}"))?;
    match text.trim().parse::<u64>() {
        Ok(line) if line > 0 => Ok(line),
        _ => Err(format!(
            "sysctl hw.cachelinesize gave '{text}', not a line in bytes"
        )),
    }
}

/// The page of the memory, from the text of `getconf PAGESIZE`, or why none.
fn page_from_getconf(text: Result<String, String>) -> Result<u64, String> {
    let text = text.map_err(|e| format!("getconf PAGESIZE: {e}"))?;
    match text.trim().parse::<u64>() {
        Ok(page) if page > 0 => Ok(page),
        _ => Err(format!(
            "getconf PAGESIZE gave '{text}', not a page in bytes"
        )),
    }
}

/// The physical memory, in bytes, from the text of a reading, or why none.
fn memory_from(text: Result<String, String>, how: &str) -> Result<u64, String> {
    let text = text.map_err(|e| format!("{how}: {e}"))?;
    match text.trim().parse::<u64>() {
        Ok(bytes) if bytes > 0 => Ok(bytes),
        _ => Err(format!("{how} gave '{text}', not a size in bytes")),
    }
}

/// The physical memory of this machine: `sysctl -n hw.memsize` on macOS; elsewhere the pages of
/// the memory times their size (`getconf _PHYS_PAGES`, `getconf PAGESIZE`). How it was read.
fn memory(page: &Result<u64, String>) -> (Result<u64, String>, &'static str) {
    if cfg!(target_os = "macos") {
        let how = "sysctl -n hw.memsize";
        let read = bench_runner::text("sysctl", &["-n", "hw.memsize"]);
        (memory_from(read, how), how)
    } else {
        let how = "getconf _PHYS_PAGES times getconf PAGESIZE";
        let pages = memory_from(bench_runner::text("getconf", &["_PHYS_PAGES"]), how);
        let bytes = match (pages, page) {
            (Ok(pages), Ok(page)) => pages
                .checked_mul(*page)
                .ok_or_else(|| format!("{how}: past a u64")),
            (Err(e), _) => Err(e),
            (_, Err(e)) => Err(format!("{how}: the page: {e}")),
        };
        (bytes, how)
    }
}

/// The kinds of core `gdt-cpus` tells apart.
const KINDS: [gdt_cpus::CoreKind; 4] = [
    gdt_cpus::CoreKind::Performance,
    gdt_cpus::CoreKind::Efficiency,
    gdt_cpus::CoreKind::LpEfficiency,
    gdt_cpus::CoreKind::Unknown,
];

/// The levels of the cores: how many kinds are present, the cores of each, and the logical
/// processors of the performance kind (every one on a machine of one kind).
fn levels_of(info: &gdt_cpus::CpuInfo) -> Value {
    let per_kind: Vec<Value> = KINDS
        .iter()
        .filter(|kind| info.kind_core_counts[kind.index()] > 0)
        .map(|kind| json!({ "kind": kind.to_string(), "cores": info.kind_core_counts[kind.index()] }))
        .collect();
    json!({
        "levels": per_kind.len(),
        "per_kind": per_kind,
        "performance_logical_processors": info.performance_core_mask().count(),
        "read_with": "gdt-cpus CpuInfo::detect: the kinds of core present and their cores; the \
                      logical processors of the performance kind",
    })
}

/// One cache as `gdt-cpus` read it, its line being `line` when the bench reads the line itself
/// (macOS): unread when its size or its line is 0, `gdt-cpus`'s word for a value it did not
/// read, or when the bench's line is unread.
fn cache_of(c: &gdt_cpus::CacheInfo, line: Option<&Result<u64, String>>) -> Value {
    let line = match line {
        Some(Ok(bench)) => Ok(*bench),
        Some(Err(why)) => Err(why.clone()),
        None => Ok(u64::from(c.line_bytes)),
    };
    written(match line {
        _ if c.size_bytes == 0 => Err("gdt-cpus read no size (0)".to_owned()),
        Ok(0) => Err("gdt-cpus read no line (0)".to_owned()),
        Ok(line) => Ok(json!({ "size_bytes": c.size_bytes, "line_bytes": line })),
        Err(why) => Err(format!("the line: {why}")),
    })
}

/// The caches `gdt-cpus` read, per kind of core present (L1 data, L1 instructions, L2), each
/// written read or unread, the size of each L3 domain, and the widest line `gdt-cpus` read (0 left
/// out); `Err` when no cache gave a line. `line`, the bench's own line where it reads it (macOS),
/// written in every cache in place of `gdt-cpus`'s.
fn caches_of(
    info: &gdt_cpus::CpuInfo,
    line: Option<&Result<u64, String>>,
) -> (Result<u64, String>, Value) {
    let mut widest = 0;
    let mut per_kind = Vec::new();
    for kind in KINDS {
        let k = kind.index();
        if info.kind_core_counts[k] == 0 {
            continue;
        }
        let read = [&info.l1d[k], &info.l1i[k], &info.l2[k]];
        widest = read
            .iter()
            .map(|c| u64::from(c.line_bytes))
            .fold(widest, u64::max);
        per_kind.push(json!({
            "kind": kind.to_string(),
            "l1d": cache_of(read[0], line),
            "l1i": cache_of(read[1], line),
            "l2": cache_of(read[2], line),
        }));
    }
    let l3: Vec<Value> = info
        .l3_domains
        .iter()
        .map(|d| {
            written(if d.size_bytes == 0 {
                Err("gdt-cpus read no size (0)".to_owned())
            } else {
                Ok(json!(d.size_bytes))
            })
        })
        .collect();
    let widest = if widest == 0 {
        Err("gdt-cpus read no cache line (0 for every cache of every kind)".to_owned())
    } else {
        Ok(widest)
    };
    (
        widest,
        json!({ "per_kind": per_kind, "l3_domain_bytes": l3 }),
    )
}

/// The traits of this machine, as the result writes them.
pub fn traits() -> Value {
    let on_macos = cfg!(target_os = "macos");
    let parallelism = std::thread::available_parallelism().map(usize::from);
    let page = page_from_getconf(bench_runner::text("getconf", &["PAGESIZE"]));
    let (memory, memory_read_with) = memory(&page);
    // On macOS, the bench reads the line itself, and writes it in every cache.
    let bench_line = on_macos
        .then(|| line_from_sysctl(bench_runner::text("sysctl", &["-n", "hw.cachelinesize"])));
    let detected = gdt_cpus::CpuInfo::detect();
    let (from_gdt, levels, caches, logical) = match &detected {
        Ok(info) => {
            let (line, caches) = caches_of(info, bench_line.as_ref());
            let logical = Ok(json!(info.num_logical_cores()));
            (line, Ok(levels_of(info)), Ok(caches), logical)
        }
        // Each unread, with why: the available parallelism is written on its own, never in
        // their place.
        Err(e) => {
            let why = format!("gdt-cpus could not read the machine: {e}");
            (
                Err(why.clone()),
                Err(why.clone()),
                Err(why.clone()),
                Err(why),
            )
        }
    };
    let cache_line = bench_line.unwrap_or(from_gdt);
    json!({
        "logical_processors": written(logical),
        "available_parallelism": written(parallelism.map(|n| json!(n)).map_err(|e| e.to_string())),
        "levels_of_cores": written(levels),
        "caches": written(caches),
        "cache_line_bytes": written(cache_line.map(|l| json!(l))),
        "cache_line_read_with": if on_macos { CACHE_LINE_ON_MACOS } else { CACHE_LINE_ELSEWHERE },
        "page_bytes": written(page.map(|p| json!(p))),
        "page_read_with": "getconf PAGESIZE",
        "memory_bytes": written(memory.map(|m| json!(m))),
        "memory_read_with": memory_read_with,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_or_a_page_is_read_or_said_unread() {
        assert_eq!(line_from_sysctl(Ok("128\n".into())), Ok(128));
        assert!(line_from_sysctl(Ok("0".into())).is_err());
        assert!(line_from_sysctl(Ok("lots".into())).is_err());
        assert!(line_from_sysctl(Err("no sysctl".into())).is_err());
        assert_eq!(page_from_getconf(Ok("16384\n".into())), Ok(16384));
        assert!(page_from_getconf(Ok("".into())).is_err());
        assert!(page_from_getconf(Err("no getconf".into())).is_err());
        assert_eq!(written(Err("why".into()))["read"], false);
        assert_eq!(written(Ok(json!(4)))["value"], 4);
        assert_eq!(
            memory_from(Ok("34359738368\n".into()), "x"),
            Ok(34_359_738_368)
        );
        assert!(memory_from(Ok("0".into()), "x").is_err());
        assert!(memory_from(Err("none".into()), "x").is_err());
    }

    /// A cache whose size or line `gdt-cpus` read as 0 is unread; the bench's line, where it reads
    /// one, replaces `gdt-cpus`'s.
    #[test]
    fn a_cache_is_unread_when_gdt_cpus_reads_zero_and_takes_the_bench_s_line() {
        let cache = |size_bytes: u64, line_bytes: u16| gdt_cpus::CacheInfo {
            size_bytes,
            line_bytes,
            ..Default::default()
        };
        assert_eq!(cache_of(&cache(0, 64), None)["read"], false);
        assert_eq!(cache_of(&cache(65_536, 0), None)["read"], false);
        let read = cache_of(&cache(65_536, 64), None);
        assert_eq!(read["value"]["line_bytes"], 64);
        let bench = cache_of(&cache(65_536, 64), Some(&Ok(128)));
        assert_eq!(bench["value"]["line_bytes"], 128);
        let unread = cache_of(&cache(65_536, 64), Some(&Err("no sysctl".into())));
        assert_eq!(unread["read"], false);
    }

    /// On the machine the test runs on, each trait is read or says why not.
    #[test]
    fn every_trait_is_read_or_says_why() {
        let t = traits();
        for key in [
            "logical_processors",
            "available_parallelism",
            "levels_of_cores",
            "caches",
            "cache_line_bytes",
            "page_bytes",
            "memory_bytes",
        ] {
            let trait_ = &t[key];
            assert!(
                trait_["read"] == true && !trait_["value"].is_null()
                    || trait_["read"] == false && trait_["why"].is_string(),
                "{key}: {trait_}"
            );
        }
    }
}
