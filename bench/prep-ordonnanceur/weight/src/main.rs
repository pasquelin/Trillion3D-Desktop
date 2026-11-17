//! The witness of part F: through each library its build includes, it reads what the design
//! reads by it, so that each is linked and its weight shows in the executable: the cores
//! available by `sysctl`; the topology and a class posed by `gdt-cpus`; the low power mode, the
//! thermal state and the class read back by `objc2-foundation`.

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
        let (low_power, thermal, class) = objc2::rc::autoreleasepool(|_| {
            let process = objc2_foundation::NSProcessInfo::processInfo();
            (
                process.isLowPowerModeEnabled(),
                process.thermalState().0,
                objc2_foundation::NSThread::currentThread()
                    .qualityOfService()
                    .0,
            )
        });
        println!("objc2-foundation {low_power} {thermal} {class}");
    }
}
