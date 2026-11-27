//! The cache line of an x86-64 processor, from its identification instruction, through the
//! safe interface of `raw-cpuid`. Linux falls back to it; Windows reads only this.

/// Fixed (standard): the identification instruction counts the line in units of this many
/// bytes.
const LINE_UNIT_BYTES: u32 = 8;

/// The line the processor declares.
pub(super) fn cache_line_bytes() -> Result<u32, &'static str> {
    let units = raw_cpuid::CpuId::new()
        .get_feature_info()
        .map(|info| info.cflush_cache_line_size())
        .filter(|units| *units > 0)
        .ok_or("the processor does not declare its cache line")?;
    Ok(u32::from(units) * LINE_UNIT_BYTES)
}
