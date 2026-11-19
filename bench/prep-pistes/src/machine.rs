//! The traits of the machine, read at the start and written in the result, never assumed
//! (DEC-148; `docs/plan/P1-bancs-preparatoires/core.md`, « Contraintes communes de la seconde
//! passe »): the logical processors and the levels of the cores, the caches of each kind of core,
//! the cache line, the page of the memory. They serve to read the figures; nothing here refuses a
//! run. A trait not read is written as not read, with why. The same reading as
//! `prep-reglages-lecture` (`gdt-cpus`, the library `ordonnanceur.md` retains; the cache line on
//! macOS by `sysctl`, the page by `getconf`).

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

/// The caches `gdt-cpus` read, per kind of core present (its cores, and the size and line of its
/// L1 data, L1 instructions and L2 caches), the size of each L3 domain, and the widest line among
/// them (0, its word for a line not read, is left out); `Err` when no cache gave a line.
fn caches_of(info: &gdt_cpus::CpuInfo) -> (Result<u64, String>, Value) {
    use gdt_cpus::CoreKind;
    let kinds = [
        CoreKind::Performance,
        CoreKind::Efficiency,
        CoreKind::LpEfficiency,
        CoreKind::Unknown,
    ];
    let cache =
        |c: &gdt_cpus::CacheInfo| json!({ "size_bytes": c.size_bytes, "line_bytes": c.line_bytes });
    let mut widest = 0;
    let mut per_kind = Vec::new();
    for kind in kinds {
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
            "cores": info.kind_core_counts[k],
            "l1d": cache(read[0]),
            "l1i": cache(read[1]),
            "l2": cache(read[2]),
        }));
    }
    let l3: Vec<u64> = info.l3_domains.iter().map(|d| d.size_bytes).collect();
    let line = if widest == 0 {
        Err("gdt-cpus read no cache line (0 for every cache of every kind)".to_owned())
    } else {
        Ok(widest)
    };
    (line, json!({ "per_kind": per_kind, "l3_domain_bytes": l3 }))
}

/// The traits of this machine, as the result writes them.
pub fn traits() -> Value {
    let on_macos = cfg!(target_os = "macos");
    let parallelism = std::thread::available_parallelism().map(usize::from);
    let page = page_from_getconf(bench_runner::text("getconf", &["PAGESIZE"]));
    let detected = gdt_cpus::CpuInfo::detect();
    let (from_gdt, levels, caches, logical) = match &detected {
        Ok(info) => {
            let (line, caches) = caches_of(info);
            let levels = json!({
                "performance_logical_processors": info.performance_core_mask().count(),
                "read_with": "gdt-cpus CpuInfo::detect: the logical processors of the performance \
                              kind (every one on a machine of one kind), and the cores of each kind",
            });
            (
                line,
                Ok(levels),
                Ok(caches),
                Ok(json!(info.num_logical_cores())),
            )
        }
        Err(e) => {
            let why = format!("gdt-cpus could not read the machine: {e}");
            let logical = parallelism
                .as_ref()
                .map(|n| json!(n))
                .map_err(|p| format!("{why}; available_parallelism: {p}"));
            (Err(why.clone()), Err(why.clone()), Err(why), logical)
        }
    };
    let cache_line = if on_macos {
        line_from_sysctl(bench_runner::text("sysctl", &["-n", "hw.cachelinesize"]))
    } else {
        from_gdt
    };
    json!({
        "logical_processors": written(logical),
        "available_parallelism": written(parallelism.map(|n| json!(n)).map_err(|e| e.to_string())),
        "levels_of_cores": written(levels),
        "caches": written(caches),
        "cache_line_bytes": written(cache_line.map(|l| json!(l))),
        "cache_line_read_with": if on_macos { CACHE_LINE_ON_MACOS } else { CACHE_LINE_ELSEWHERE },
        "page_bytes": written(page.map(|p| json!(p))),
        "page_read_with": "getconf PAGESIZE",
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
