//! The witness of part F: it reads what the design reads, through each library its build
//! includes, so that each is linked and its weight shows in the executable.

use sysctl::Sysctl;

fn main() {
    let available = sysctl::Ctl::new("hw.perflevel0.logicalcpu")
        .and_then(|ctl| ctl.value_string())
        .unwrap_or_default();
    println!("hw.perflevel0.logicalcpu {available}");
    #[cfg(feature = "with-gdt-cpus")]
    {
        let cores = gdt_cpus::CpuInfo::detect().map_or(0, |info| info.num_logical_cores());
        let posed = gdt_cpus::set_thread_priority(gdt_cpus::ThreadPriority::Normal).is_ok();
        println!("gdt-cpus {cores} {posed}");
    }
    #[cfg(feature = "with-objc2-foundation")]
    {
        let (low_power, class) = objc2::rc::autoreleasepool(|_| {
            (
                objc2_foundation::NSProcessInfo::processInfo().isLowPowerModeEnabled(),
                objc2_foundation::NSThread::currentThread()
                    .qualityOfService()
                    .0,
            )
        });
        println!("objc2-foundation {low_power} {class}");
    }
}
